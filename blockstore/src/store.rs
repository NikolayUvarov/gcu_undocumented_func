//! The block store's layout and logic (issues 300-STO-0002, 301-STO-0002, 302-STO-0001, 303-STO-0001; MC-4.2, 4.3,
//! 4.4, 4.5, 4.8): immutable blocks named by their CID, and names whose current version points at a root, as records on
//! a block device; what no name retains and no lease protects is collected; several names change at once in one
//! commit record (304-STO-0007). Nothing here depends on the kernel: the host tests build it too.
//!
//! Sector 0 holds the superblock and the volume key, or only the id a keeper keeps it under (308-STO-0022). Records follow from sector 1, each starting on a sector and sealed
//! (308-STO-0021): a plain frame (magic, layout, domain, the sectors it covers, nonce, tag), then the record and the
//! zeros up to the end of its last sector, encrypted and authenticated with ChaCha20-Poly1305 under the volume key, the
//! frame and the record's first sector as associated data. Nothing but the frame is in the clear, and it does not say
//! what kind of record it seals. A block record is a header (magic, layout version, length, the block's CID, a digest of the header) and
//! the block's bytes; a `dag-cbor` block must be a node of `dag`, a directory of `tree` (311-STO-0027) or an entry of
//! `journal` (312-STO-0034), whose chain a walk follows one entry after another. A name record is the name, its version
//! and root, and a digest. Records are written only into blank sectors, so nothing stored is overwritten; a collection
//! makes the sectors of what it frees blank again. Every block read is opened and checked against its CID, and one that
//! does not open or match is reported corrupt, never returned.
//!
//! Memory domains (308-STO-0023): a domain's records are sealed under a key of its own, random, kept in a key record
//! sealed under the volume key. Names, pins and blocks belong to a domain; the same bytes in two domains are two
//! records. Forgetting a domain writes a tombstone and erases its key record, so its records never open again, and the
//! next collection frees them.
//!
//! The recovery key (308-STO-0028): 16 random bytes the owner keeps for a volume key kept off the medium. A recovery
//! record seals the volume key under a key derived from it and the kept id, framed in a domain of its own that no mount
//! opens; a mount keeps it, never counts it corrupt, and remembers where it lies. A new key's record is written and
//! flushed, and the older ones are erased only once the owner types the new key back. On another machine `recover`
//! opens one and gives the volume key to that machine's keeper.
use crate::cid::{self, Cid, Codec};
use crate::dag;
use crate::journal;
use crate::sha256;
use crate::tree;

pub const SECTOR: usize = 512;
/// Largest block a put takes.
pub const BLOCK_MAX: usize = 16384;
/// Bytes of a record header.
pub const HEADER: usize = 84;
/// Bytes of a sealed record's frame: magic, layout, domain (u16), the sectors it covers (u32), nonce (12) and tag (16).
pub const FRAME: usize = 44;
/// Sectors of the largest record; the store's buffer holds one.
pub const RECORD_SECTORS: usize = sealed_sectors(HEADER + BLOCK_MAX);
pub const BUFFER: usize = RECORD_SECTORS * SECTOR;
/// The layout's version; another is refused, never read as this one (MC-4.13). Layout 5 added the kept index (310-STO-0064).
pub const LAYOUT: u16 = 5;
/// The first sector a record may start at: sector 0 holds the superblock, 1 and 2 the kept index's roots (310-STO-0064).
pub const FIRST: u64 = 3;
// The run `renew` reads and blanks: 16 KiB, at a multiple of it in the medium's own addresses.
const RENEW: u64 = 32;
const SUPER_MAGIC: &[u8; 8] = b"MIND-STO";
// The superblock: magic, layout, sector size (u16), the key's source, zero, the SHA-256 of these 16 bytes; the volume
// key; a check (32 zero bytes sealed under it, as nonce, ciphertext and tag); and the SHA-256 of the 140 bytes before.
const SUPER: usize = 172;
/// The key's sources: none yet (a superblock written by make_usb_image.py), kept in the superblock in the clear, or
/// kept by a keeper off the medium, the superblock holding only its id (308-STO-0022).
pub const KEY_NONE: u8 = 0;
pub const KEY_CLEAR: u8 = 1;
pub const KEY_KEPT: u8 = 2;
const FRAME_MAGIC: &[u8; 8] = b"MIND-SLD";
const RECORD_MAGIC: &[u8; 8] = b"MIND-BLK";
const NAME_MAGIC: &[u8; 8] = b"MIND-REF";
// A record being freed: magic, layout, zero, the sectors it covers (u32), and the SHA-256 of these 16 bytes.
const FREE_MAGIC: &[u8; 8] = b"MIND-DEL";
const FREE_RECORD: usize = 48;
/// How long a block no name retains is kept after its last put (or after a mount): the time a writer has to publish
/// the root of what it is putting (MC-4.5: operations in progress).
pub const LEASE_NS: u64 = 60_000_000_000;
/// Bytes of a name at most; a name is 1 to NAME_MAX of `A-Z a-z 0-9 . _ / -`.
pub const NAME_MAX: usize = 64;
// A name record: magic, layout, name length (u16), version (u64), root CID (zero for a removal), the previous
// version's root (zero for none), name (padded with zeros), kind (0: points at the root, 1: removes the name), zero,
// owner (u16), and the SHA-256 of these 160 bytes.
const NAME_RECORD: usize = 160 + 32;
// A pin record: magic, layout, zero, id (u32), owner (u16), zero, root CID, and the SHA-256 of these 56 bytes.
const PIN_MAGIC: &[u8; 8] = b"MIND-PIN";
const PIN_RECORD: usize = 56 + 32;
/// Versions of a name the store keeps and retains: the current one and the ones before it (MC-4.5).
pub const HISTORY: usize = 4;
// A commit record: a header sector (magic, layout, count (u16), zero, the SHA-256 of these 16 bytes and of every entry
// sector), then one sector per name: a name record's fields without its magic and digest, so no entry stands alone.
const TXN_MAGIC: &[u8; 8] = b"MIND-TXN";
/// Names one commit changes at most.
pub const COMMIT_MAX: usize = 8;
/// The volume's own domain: its records are sealed under keys from the volume key (308-STO-0023).
pub const VOLUME: u16 = 0;
// The frame's domain of the records that keep the domains' keys, sealed under the volume key.
const KEYS: u16 = 0xFFFF;
// The frame's domain of the recovery records, sealed under a key from a recovery key no mount holds (308-STO-0028).
const RECOVERY: u16 = 0xFFFE;
/// Domains a store keeps at most, live and forgotten together.
pub const DOMAINS: usize = 32;
// A domain's key record: magic, layout, the domain (u16), its state (u16), the owner (u16), its limit in KiB (u32, 0
// none: 312-STO-0046), the key (32 bytes, zeros once forgotten), and the SHA-256 of these 52 bytes.
const KEY_MAGIC: &[u8; 8] = b"MIND-KEY";
const KEY_RECORD: usize = 52 + 32;
const KEY_LIVE: u16 = 1;
const KEY_GONE: u16 = 2;
// A domain's term record (312-STO-0050), in the key records' frame and sealed as they are, without key material: magic,
// layout, the domain (u16), its mode (u16), zero (u16), a counter (u32: the latest of a domain's wins), its term (u64,
// seconds since 1970 UTC, 0 none), and the SHA-256 of these 28 bytes.
const TERM_MAGIC: &[u8; 8] = b"MIND-TRM";
const TERM_RECORD: usize = 28 + 32;
// Term records of a domain met twice by a mount (a change stopped between its two writes): erased after the scan.
const STALE_TERMS: usize = 8;
// A recovery record: magic, layout, zero (6), the volume key (32 bytes), and the SHA-256 of these 48 bytes.
const RECOVERY_MAGIC: &[u8; 8] = b"MIND-RCV";
const RECOVERY_RECORD: usize = 48 + 32;
/// Recovery records whose places a mount remembers; past them, a new recovery key or a forget finds the rest by a scan.
pub const RECOVERIES: usize = 4;
// The kept index (310-STO-0064). A root, sealed in the volume's domain in one sector, is written over ROOTS[generation %
// 2], so a cut leaves the one before: magic, layout, zero, its state (u32: 0 none, 1 an index), its generation (u64),
// the first part's sector (u32), sectors (u16) and domain (u16), the parts, blocks, names and pins it holds (u32 each),
// where the records end (u64), zero (16), and the SHA-256 of these 72 bytes.
const ROOTS: [u64; 2] = [1, 2];
const ROOT_MAGIC: &[u8; 8] = b"MIND-IXR";
const ROOT_RECORD: usize = 72 + 32;
// A part, sealed in the domain whose items it holds and written into blank runs like any record: magic, layout, its kind
// (u16), its items (u32), its root's generation (u64), its place in the chain (u32), the next part's sector (u32, 0
// none), sectors (u16) and domain (u16), zero to PART_HEAD, then its items. A forgotten domain's parts never open again.
const PART_MAGIC: &[u8; 8] = b"MIND-IDX";
const PART_HEAD: usize = 64;
const PART_MAX: usize = HEADER + BLOCK_MAX;
// The kinds of part, in the chain's order: the state (counts and the domains' key records), then by domain, the volume's
// first, its blocks, names and pins, and the blank runs last.
const PART_STATE: u16 = 1;
const PART_BLOCKS: u16 = 2;
const PART_NAMES: u16 = 3;
const PART_PINS: u16 = 4;
const PART_RUNS: u16 = 5;
// The state part's counts after its header: corrupt (u32), damaged (u64), the next pin (u32), the term floor (u16), the
// recovery records remembered (u16) and met (u32), and where the remembered lie (u32 each), the damaged places remembered
// (u16), zero to STATE_PLACES, and those places: where (u32), of how many sectors (u32), how many blank at its end (u32),
// and whether a record (u32, 1 or 0); then a domain each: its number (u16), zero, its records (u32), its key record's,
// tombstone's and term record's sectors (u32 each, 0 none).
const STATE_PLACES: usize = 64;
const PLACE_ITEM: usize = 16;
const STATE_FIXED: usize = STATE_PLACES + PLACES * PLACE_ITEM;
// Bytes of an item: a block (CID, sector u32, length u16), a name (length, versions kept, the name padded, and its
// versions: version u64, owner u16, root, whether it points u8, size u64), a pin (id u32, owner u16, root, sector u32,
// size u64), a run (start u32, sectors u32), a domain.
const fn item_size(kind: u16) -> usize {
    match kind { PART_BLOCKS => cid::BYTES + 6, PART_NAMES => 2 + NAME_MAX + HISTORY * VERSION_ITEM, PART_PINS => 18 + cid::BYTES, PART_RUNS => 8, _ => 20 }
}
const VERSION_ITEM: usize = 19 + cid::BYTES;
// Items a part holds at most.
const fn per_part(kind: u16) -> usize { (PART_MAX - PART_HEAD - if kind == PART_STATE { STATE_FIXED } else { 0 }) / item_size(kind) }
// Bytes of a part of `items` items.
const fn part_len(kind: u16, items: usize) -> usize { PART_HEAD + if kind == PART_STATE { STATE_FIXED } else { 0 } + items * item_size(kind) }

// A flush: done, or refused by a drive that refuses every flush, which is no error (the medium says the write is then
// only written, 307-STO-0055); false for one that failed.
fn flushed<D: Device>(dev: &mut D) -> bool { dev.flush() || dev.refuses_flush() }

/// The medium under the store: sectors of SECTOR bytes, read and written up to RECORD_SECTORS at a time.
pub trait Device {
    fn sectors(&self) -> u64;
    fn writable(&self) -> bool;
    /// Reads `out.len() / SECTOR` sectors from `lba`.
    fn read(&mut self, lba: u64, out: &mut [u8]) -> bool;
    /// Writes `data.len() / SECTOR` sectors at `lba`.
    fn write(&mut self, lba: u64, data: &[u8]) -> bool;
    fn flush(&mut self) -> bool;
    /// Whether the drive refuses every flush (307-STO-0055): a flush that failed there is no error, and what is written
    /// is only `written`, not known to be on the medium. A medium that cannot tell keeps the default.
    fn refuses_flush(&mut self) -> bool { false }
    /// Drops what the device read ahead, so the next read reaches the medium: called where a pass or a scrub starts,
    /// which look for damage made behind the store's back.
    fn forget(&mut self) {}
}

/// The cipher records are sealed with: ChaCha20-Poly1305 (RFC 8439) on the platform, a stand-in in the host tests.
pub trait Crypto {
    /// Encrypts `data` in place and returns the tag over `aad` and the ciphertext.
    fn seal(&self, key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &mut [u8]) -> [u8; 16];
    /// Decrypts `data` in place if `tag` matches `aad` and the ciphertext; false, `data` unchanged, if not.
    fn open(&self, key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &mut [u8], tag: &[u8; 16]) -> bool;
    /// Fills `out` with random bytes; false without a random source.
    fn random(&self, out: &mut [u8]) -> bool;
}

/// Where a volume key is kept off the medium (308-STO-0022): `keystore`'s secrets on the platform.
pub trait Keeper {
    /// Keeps `key` under `id`; false if it was not kept.
    fn put(&mut self, id: &[u8; 8], key: &[u8; 32]) -> bool;
    /// The key kept under `id`, if one is.
    fn get(&mut self, id: &[u8; 8]) -> Option<[u8; 32]>;
    /// Forgets the key kept under `id`; false when it kept none, or could not (310-STO-0068).
    fn forget(&mut self, id: &[u8; 8]) -> bool;
}

/// HMAC-SHA-256 (RFC 2104) of the concatenated `parts` under a key of 32 bytes.
pub fn hmac_sha256(key: &[u8; 32], parts: &[&[u8]]) -> [u8; 32] {
    let mut pad = [0x36u8; 64];
    for (p, k) in pad.iter_mut().zip(key) { *p ^= k; }
    let mut inner = sha256::Sha256::new();
    inner.update(&pad);
    for part in parts { inner.update(part); }
    let inner = inner.finish();
    for p in pad.iter_mut() { *p ^= 0x36 ^ 0x5c; }
    let mut outer = sha256::Sha256::new();
    outer.update(&pad);
    outer.update(&inner);
    outer.finish()
}

// The keys a volume or domain key gives: one seals records, one makes their nonces.
#[derive(Clone, Copy)]
struct Keys { seal: [u8; 32], nonce: [u8; 32] }
impl Keys {
    const NONE: Keys = Keys { seal: [0; 32], nonce: [0; 32] };
    fn new(volume: &[u8; 32]) -> Self { Keys { seal: hmac_sha256(volume, &[b"MIND-STO seal"]), nonce: hmac_sha256(volume, &[b"MIND-STO nonce"]) } }
    // Seals `data` in place; returns its nonce and tag. The nonce comes from the record and its associated data, so a
    // write needs no random source; it repeats only for the same record at the same place, which seals the same way.
    fn seal(&self, crypto: &dyn Crypto, aad: &[u8], data: &mut [u8]) -> ([u8; 12], [u8; 16]) {
        let nonce: [u8; 12] = hmac_sha256(&self.nonce, &[aad, data])[..12].try_into().unwrap();
        (nonce, crypto.seal(&self.seal, &nonce, aad, data))
    }
    // The keys of a recovery record: HKDF-SHA-256 (RFC 5869) of the recovery key, the kept id as salt.
    fn recovery(recovery: &[u8; 16], id: &[u8; 8]) -> Self {
        // HMAC pads its key with zeros, so the id padded to 32 bytes is the salt itself.
        let mut salt = [0u8; 32];
        salt[..8].copy_from_slice(id);
        let prk = hmac_sha256(&salt, &[recovery]);
        Keys::new(&hmac_sha256(&prk, &[b"MIND-STO recovery", &[1]]))
    }
}

/// Sectors of a sealed record of `len` bytes.
pub const fn sealed_sectors(len: usize) -> usize { (FRAME + len).div_ceil(SECTOR) }

// Seals the record of `len` bytes at b[FRAME..], and the zeros after it to the end of its last sector, under `keys` in
// `domain` for its first sector `lba`; returns its sectors, ready to write.
fn seal_frame(crypto: &dyn Crypto, keys: &Keys, b: &mut [u8], lba: u64, len: usize, domain: u16) -> usize {
    let n = sealed_sectors(len);
    let b = &mut b[..n * SECTOR];
    b[FRAME + len..].fill(0);
    b[..8].copy_from_slice(FRAME_MAGIC);
    b[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    b[10..12].copy_from_slice(&domain.to_le_bytes());
    b[12..16].copy_from_slice(&(n as u32).to_le_bytes());
    let aad = aad(b, lba);
    let (nonce, tag) = keys.seal(crypto, &aad, &mut b[FRAME..]);
    b[16..28].copy_from_slice(&nonce);
    b[28..FRAME].copy_from_slice(&tag);
    n
}

// Opens the record sealed in the `n` sectors `b` read from `lba`, under `keys` in `domain`: it then starts `b`, zeros
// after it. If the frame does not cover exactly them, is of another domain or does not open, `b` is zeros and false.
fn open_frame(crypto: &dyn Crypto, keys: Option<Keys>, b: &mut [u8], lba: u64, n: usize, domain: u16) -> bool {
    let b = &mut b[..n * SECTOR];
    let framed = parse_frame(b) == Some(n) && b[10..12] == domain.to_le_bytes();
    let (aad, nonce, tag) = (aad(b, lba), b[16..28].try_into().unwrap(), b[28..FRAME].try_into().unwrap());
    let opened = framed && keys.is_some_and(|k| crypto.open(&k.seal, &nonce, &aad, &mut b[FRAME..], &tag));
    if !opened { b.fill(0); return false; }
    b.copy_within(FRAME.., 0);
    b[n * SECTOR - FRAME..].fill(0);
    true
}

// The sectors a frame covers, if the sector starts a frame of this layout.
fn parse_frame(sector: &[u8]) -> Option<usize> {
    if &sector[..8] != FRAME_MAGIC || u16::from_le_bytes([sector[8], sector[9]]) != LAYOUT { return None; }
    let n = u32::from_le_bytes(sector[12..16].try_into().unwrap()) as usize;
    (1..=RECORD_SECTORS).contains(&n).then_some(n)
}

// The associated data of a sealed record: its frame's first 16 bytes and its first sector, so a copy elsewhere fails.
fn aad(frame: &[u8], lba: u64) -> [u8; 24] {
    let mut a = [0u8; 24];
    a[..16].copy_from_slice(&frame[..16]);
    a[16..].copy_from_slice(&lba.to_le_bytes());
    a
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// No block with this CID is stored.
    NotFound,
    /// The stored bytes do not match the CID; they are not returned.
    Corrupt,
    /// No room on the medium or in the index for the block.
    Full,
    /// The block is larger than BLOCK_MAX, or than the buffer it is to be read into.
    TooLarge,
    /// The medium is write-protected or the client may not write.
    ReadOnly,
    /// The device failed a read, write or flush.
    Device,
    /// The medium is neither wholly blank nor a store (sector 0 holds no valid superblock): it belongs to something
    /// else and is left alone. To `recover`, a blank one is no store either.
    Foreign,
    /// A store of another layout version, the one found: this build reads only its own and converts none.
    Layout(u16),
    /// The superblock's key does not open its check, or comes from a source this build does not know: nothing is read.
    /// To `recover` and `recovery_keep`, a recovery key that opens no recovery record.
    Key,
    /// The volume key is kept off the medium under this id, and no keeper gave it: none to ask, or another machine's
    /// medium. To `recover`, the keeper would not keep it.
    Kept([u8; 8]),
    /// A `dag-cbor` block that is neither a node of `dag`'s schema, a directory of `tree`'s, an entry of `journal`'s nor
    /// a peer's statement or its record (MC-4.2: the type is bound to the data); a name that is not 1 to NAME_MAX allowed bytes; a root whose tree or
    /// journal is out of shape; a recovery key for a store whose volume key is not kept off the medium (308-STO-0028).
    Invalid,
    /// The name's current version is not the one the publisher expected (MC-4.3): nothing was published.
    Conflict,
    /// A block of the root's object is not stored (MC-4.4): nothing was published; or a name's object lacks one, so
    /// nothing was collected.
    Incomplete,
    /// The owner would retain more than its quota (MC-4.11): nothing was published or pinned.
    Quota,
    /// A pin or a domain of another owner.
    Rights,
    /// No random source for a domain's key: one derived from anything kept could not be destroyed (308-STO-0023). Nor
    /// for a recovery key, which would be no secret (308-STO-0028).
    NoRandom,
}

/// What the store holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Intact blocks in the index and their bytes.
    pub blocks: u32,
    pub bytes: u64,
    /// Sectors from the superblock to the end of the log, and of the medium.
    pub used: u64,
    pub sectors: u64,
    /// Records whose bytes did not match their CID, found when mounting or reading.
    pub corrupt: u32,
    /// Non-blank sectors outside every valid record, found when mounting.
    pub damaged: u64,
    /// Blocks the index can hold.
    pub capacity: u32,
    /// Names published.
    pub names: u32,
    /// Blank sectors the store can write.
    pub free: u64,
    /// Pins held.
    pub pins: u32,
}

/// What one owner retains: the distinct roots of its names' kept versions and of its pins, their bytes, and its quota.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage { pub retained: u64, pub quota: u64, pub names: u32, pub pins: u32 }

/// What a collection freed: block records (unretained, duplicate or corrupt copies), superseded name records, their
/// sectors; and the blank sectors after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Collected { pub blocks: u32, pub names: u32, pub sectors: u64, pub free: u64 }

/// What a scrub found (309-STO-0025): records read and checked, those that did not open or are not whole, and
/// non-blank sectors outside every record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scrubbed { pub records: u32, pub corrupt: u32, pub damaged: u64 }

/// A damaged place (100005-STO-0066): a record not taken (`record`), of `sectors`, the last `blank` of them
/// blank, or `sectors` in a row that are neither blank nor any record's. A put writes a record into blank sectors, so
/// blank ones at its end are those its write did not reach.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Damage { pub lba: u64, pub sectors: u32, pub blank: u32, pub record: bool }
/// The places remembered: the first met.
pub const PLACES: usize = 16;

/// What retains an object: a pin, or a name's version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder { Pin { id: u32, domain: u16 }, Name { name: [u8; NAME_MAX], len: usize, version: u64, domain: u16 } }

/// A slot of the index, a hash table with open addressing (251-STO-0013): when the block's lease began, where its
/// record starts (a sector below 2^32), its length, whether the slot is used and whether the last collection found the
/// block retained, the CID's binary form and the block's domain. 56 bytes; all zeros is an empty slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry { lease: u64, lba: u32, len: u16, flags: u8, key: [u8; cid::BYTES], domain: u16 }
impl Entry {
    pub const EMPTY: Entry = Entry { lease: 0, lba: 0, len: 0, flags: 0, key: [0; cid::BYTES], domain: VOLUME };
    fn used(&self) -> bool { self.flags & USED != 0 }
    fn live(&self) -> bool { self.flags & LIVE != 0 }
}
const USED: u8 = 1;
const LIVE: u8 = 2;

/// Index slots for a medium of `sectors`: room for a block per 8 sectors (records of 4 KiB on average) and at least
/// 4096 blocks, at most 2^20 slots. The service gives the store as many as its memory allows, down to the least.
pub fn slots_for(sectors: u64) -> usize { ((sectors / 8).max(4096) * 8 / 7).min(1 << 20) as usize }

// The slot a key starts its search at: its digest's first bytes are uniform, the codec and the domain tell copies apart.
fn home(key: &[u8; cid::BYTES], domain: u16, slots: usize) -> usize {
    let h = u64::from_le_bytes(key[4..12].try_into().unwrap()) ^ (key[1] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (domain as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    (h % slots as u64) as usize
}

/// A run of blank sectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent { start: u64, len: u64 }
impl Extent { pub const EMPTY: Extent = Extent { start: 0, len: 0 }; }

/// A version of a name: its number, who published it (a badge), the root it points at (none: this version removed
/// the name), and the size of that object, charged to the owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version { pub version: u64, pub owner: u16, root: [u8; cid::BYTES], points: bool, pub size: u64 }
impl Version {
    pub const EMPTY: Version = Version { version: 0, owner: 0, root: [0; cid::BYTES], points: false, size: 0 };
    pub fn root(&self) -> Option<Cid> { self.points.then(|| Cid::from_bytes(&self.root).unwrap()) }
}

/// A name of a domain and the versions of it the store keeps, newest first: at most HISTORY, only the last once it is
/// removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head { name: [u8; NAME_MAX], len: u8, kept: [Version; HISTORY], count: u8, domain: u16 }
impl Head {
    pub const EMPTY: Head = Head { name: [0; NAME_MAX], len: 0, kept: [Version::EMPTY; HISTORY], count: 0, domain: VOLUME };
    fn new(domain: u16, name: &[u8], version: Version) -> Self {
        let mut h = Head { len: name.len() as u8, domain, ..Head::EMPTY };
        h.name[..name.len()].copy_from_slice(name);
        h.keep(version);
        h
    }
    pub fn name(&self) -> &[u8] { &self.name[..self.len as usize] }
    pub fn latest(&self) -> &Version { &self.kept[0] }
    pub fn versions(&self) -> &[Version] { &self.kept[..self.count as usize] }
    fn removed(&self) -> bool { !self.kept[0].points }
    // The roots the name retains: those of its kept versions, none once it is removed.
    fn retains(&self) -> impl Iterator<Item = &Version> { self.versions().iter().filter(move |v| v.points && !self.removed()) }
    // Keeps `v` among the newest HISTORY versions; a removal ends the versions before it, so none older than one is
    // kept, whatever order a mount meets them in (a commit record may lie after a removal on the medium).
    fn keep(&mut self, v: Version) {
        let n = self.count as usize;
        if self.kept[..n].iter().any(|k| k.version == v.version || !k.points && k.version > v.version) { return; }
        let at = self.kept[..n].iter().position(|k| k.version < v.version).unwrap_or(n);
        if at == HISTORY { return; }
        self.kept.copy_within(at..HISTORY - 1, at + 1);
        self.kept[at] = v;
        self.count = (n + 1).min(HISTORY) as u8;
        if !v.points { self.count = at as u8 + 1; }
    }
}

/// A pin: a retention obligation of an owner (a badge) on an object of a domain, until the owner unpins it (MC-4.11,
/// Appendix B.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin { pub id: u32, pub owner: u16, root: [u8; cid::BYTES], lba: u64, pub size: u64, domain: u16 }
impl Pin {
    pub const EMPTY: Pin = Pin { id: 0, owner: 0, root: [0; cid::BYTES], lba: 0, size: 0, domain: VOLUME };
    pub fn root(&self) -> Cid { Cid::from_bytes(&self.root).unwrap() }
}

/// One name's change in a commit: the version expected and the new root; none removes the name.
#[derive(Clone, Copy, Debug)]
pub struct Update<'n> { pub name: &'n [u8], pub expected: u64, pub root: Option<Cid> }

/// Whether `name` is 1 to NAME_MAX bytes of `A-Z a-z 0-9 . _ / -`.
pub fn valid_name(name: &[u8]) -> bool {
    (1..=NAME_MAX).contains(&name.len()) && name.iter().all(|&c| c.is_ascii_alphanumeric() || b"._/-".contains(&c))
}

fn name_record(name: &[u8], v: &Version, previous: Option<Cid>) -> [u8; SECTOR] {
    let mut r = [0u8; SECTOR];
    r[..8].copy_from_slice(NAME_MAGIC);
    r[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    r[10..12].copy_from_slice(&(name.len() as u16).to_le_bytes());
    r[12..20].copy_from_slice(&v.version.to_le_bytes());
    if v.points { r[20..56].copy_from_slice(&v.root); }
    if let Some(p) = previous { r[56..92].copy_from_slice(&p.to_bytes()); }
    r[92..92 + name.len()].copy_from_slice(name);
    r[156] = !v.points as u8;
    r[158..160].copy_from_slice(&v.owner.to_le_bytes());
    let check = sha256::digest(&r[..160]);
    r[160..NAME_RECORD].copy_from_slice(&check);
    r
}

/// The name and version a sector records, if it is a whole, valid name record of this layout.
fn parse_name(sector: &[u8]) -> Option<([u8; NAME_MAX], usize, Version)> {
    if &sector[..8] != NAME_MAGIC || sector[160..NAME_RECORD] != sha256::digest(&sector[..160]) { return None; }
    name_fields(sector)
}

// A commit's entry: a name record's fields with zeros where its magic and digest would be.
fn parse_entry(sector: &[u8]) -> Option<([u8; NAME_MAX], usize, Version)> {
    if sector[..8].iter().any(|&b| b != 0) || sector[160..NAME_RECORD].iter().any(|&b| b != 0) { return None; }
    name_fields(sector)
}

// The fields of a name record or commit entry, checked.
fn name_fields(sector: &[u8]) -> Option<([u8; NAME_MAX], usize, Version)> {
    if u16::from_le_bytes([sector[8], sector[9]]) != LAYOUT || sector[NAME_RECORD..].iter().any(|&b| b != 0) { return None; }
    let len = u16::from_le_bytes([sector[10], sector[11]]) as usize;
    let version = u64::from_le_bytes(sector[12..20].try_into().unwrap());
    if !valid_name(sector.get(92..92 + len)?) || sector[92 + len..156].iter().any(|&b| b != 0) || version == 0 || sector[157] != 0 { return None; }
    let points = match sector[156] { 0 => true, 1 => false, _ => return None };
    // A version points at a supported CID or removes the name; its link to the one before is one or zero.
    if points { Cid::from_bytes(&sector[20..56]).ok()?; } else if sector[20..56].iter().any(|&b| b != 0) { return None; }
    if sector[56..92].iter().any(|&b| b != 0) { Cid::from_bytes(&sector[56..92]).ok()?; }
    let owner = u16::from_le_bytes([sector[158], sector[159]]);
    let v = Version { version, owner, root: sector[20..56].try_into().unwrap(), points, size: 0 };
    Some((sector[92..156].try_into().unwrap(), len, v))
}

// The count of entries a commit header announces, if the sector is one of this layout.
fn parse_txn(sector: &[u8]) -> Option<usize> {
    if &sector[..8] != TXN_MAGIC || u16::from_le_bytes([sector[8], sector[9]]) != LAYOUT || sector[12..16] != [0; 4] { return None; }
    if sector[48..].iter().any(|&b| b != 0) { return None; }
    let count = u16::from_le_bytes([sector[10], sector[11]]) as usize;
    (1..=COMMIT_MAX).contains(&count).then_some(count)
}

// The digest a commit header carries: of its first 16 bytes and every entry sector.
fn txn_digest(record: &[u8]) -> [u8; 32] {
    let mut h = sha256::Sha256::new();
    h.update(&record[..16]);
    h.update(&record[SECTOR..]);
    h.finish()
}

fn pin_record(pin: &Pin) -> [u8; SECTOR] {
    let mut r = [0u8; SECTOR];
    r[..8].copy_from_slice(PIN_MAGIC);
    r[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    r[12..16].copy_from_slice(&pin.id.to_le_bytes());
    r[16..18].copy_from_slice(&pin.owner.to_le_bytes());
    r[20..56].copy_from_slice(&pin.root);
    let check = sha256::digest(&r[..56]);
    r[56..PIN_RECORD].copy_from_slice(&check);
    r
}

/// The pin a sector records, if it is a whole, valid pin record of this layout.
fn parse_pin(sector: &[u8]) -> Option<Pin> {
    if &sector[..8] != PIN_MAGIC || sector[56..PIN_RECORD] != sha256::digest(&sector[..56]) { return None; }
    if u16::from_le_bytes([sector[8], sector[9]]) != LAYOUT || sector[10..12] != [0, 0] || sector[18..20] != [0, 0] { return None; }
    if sector[PIN_RECORD..].iter().any(|&b| b != 0) { return None; }
    Cid::from_bytes(&sector[20..56]).ok()?;
    let id = u32::from_le_bytes(sector[12..16].try_into().unwrap());
    Some(Pin { id, owner: u16::from_le_bytes([sector[16], sector[17]]), root: sector[20..56].try_into().unwrap(), lba: 0, size: 0, domain: VOLUME })
}

fn key_record(domain: u16, state: u16, owner: u16, limit_kib: u32, key: &[u8; 32]) -> [u8; KEY_RECORD] {
    let mut r = [0u8; KEY_RECORD];
    r[..8].copy_from_slice(KEY_MAGIC);
    r[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    r[10..12].copy_from_slice(&domain.to_le_bytes());
    r[12..14].copy_from_slice(&state.to_le_bytes());
    r[14..16].copy_from_slice(&owner.to_le_bytes());
    r[16..20].copy_from_slice(&limit_kib.to_le_bytes());
    r[20..52].copy_from_slice(key);
    let check = sha256::digest(&r[..52]);
    r[52..KEY_RECORD].copy_from_slice(&check);
    r
}

// A domain's number, state, owner, limit in KiB and key, if the sector is a whole key record of this layout.
fn parse_key(sector: &[u8]) -> Option<KeyRecord> {
    if &sector[..8] != KEY_MAGIC || sector[52..KEY_RECORD] != sha256::digest(&sector[..52]) || sector[KEY_RECORD..].iter().any(|&b| b != 0) { return None; }
    let field = |at: usize| u16::from_le_bytes([sector[at], sector[at + 1]]);
    let (domain, state, owner) = (field(10), field(12), field(14));
    let limit_kib = u32::from_le_bytes(sector[16..20].try_into().unwrap());
    let key: [u8; 32] = sector[20..52].try_into().unwrap();
    let valid = field(8) == LAYOUT && domain != VOLUME && domain < RECOVERY
        && (state == KEY_LIVE || (state == KEY_GONE && key == [0; 32]));
    valid.then_some(KeyRecord { domain, state, owner, limit_kib, key })
}

// What a key record holds.
struct KeyRecord { domain: u16, state: u16, owner: u16, limit_kib: u32, key: [u8; 32] }

/// What the store does with a domain past its term (312-STO-0050), by the maintainer's numbers: forget it (its key
/// destroyed), release it (its names and pins retain nothing, writes refused, its key kept), or only report it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TermMode { Forget = 1, Release = 2, Report = 3 }
impl TermMode {
    pub fn from_number(n: u16) -> Option<TermMode> { match n { 1 => Some(TermMode::Forget), 2 => Some(TermMode::Release), 3 => Some(TermMode::Report), _ => None } }
}

/// A domain's term as its owner reads it: the term (seconds since 1970 UTC, 0 none), the mode, whether the store knows
/// the calendar time, and whether the term has passed by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Term { pub until: u64, pub mode: TermMode, pub clock: bool, pub passed: bool }

fn term_record(domain: u16, mode: TermMode, n: u32, until: u64) -> [u8; TERM_RECORD] {
    let mut r = [0u8; TERM_RECORD];
    r[..8].copy_from_slice(TERM_MAGIC);
    r[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    r[10..12].copy_from_slice(&domain.to_le_bytes());
    r[12..14].copy_from_slice(&(mode as u16).to_le_bytes());
    r[16..20].copy_from_slice(&n.to_le_bytes());
    r[20..28].copy_from_slice(&until.to_le_bytes());
    let check = sha256::digest(&r[..28]);
    r[28..TERM_RECORD].copy_from_slice(&check);
    r
}

// A term record's domain, mode, counter and term, if the sector is a whole term record of this layout.
fn parse_term(sector: &[u8]) -> Option<(u16, TermMode, u32, u64)> {
    if &sector[..8] != TERM_MAGIC || sector[28..TERM_RECORD] != sha256::digest(&sector[..28]) || sector[TERM_RECORD..].iter().any(|&b| b != 0) { return None; }
    let field = |at: usize| u16::from_le_bytes([sector[at], sector[at + 1]]);
    let (domain, mode) = (field(10), TermMode::from_number(field(12))?);
    let valid = field(8) == LAYOUT && domain != VOLUME && domain < RECOVERY && field(14) == 0;
    valid.then(|| (domain, mode, u32::from_le_bytes(sector[16..20].try_into().unwrap()), u64::from_le_bytes(sector[20..28].try_into().unwrap())))
}

fn recovery_record(volume: &[u8; 32]) -> [u8; RECOVERY_RECORD] {
    let mut r = [0u8; RECOVERY_RECORD];
    r[..8].copy_from_slice(RECOVERY_MAGIC);
    r[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    r[16..48].copy_from_slice(volume);
    let check = sha256::digest(&r[..48]);
    r[48..RECOVERY_RECORD].copy_from_slice(&check);
    r
}

// The volume key a sector keeps, if it is a whole recovery record of this layout.
fn parse_recovery(sector: &[u8]) -> Option<[u8; 32]> {
    if &sector[..8] != RECOVERY_MAGIC || sector[48..RECOVERY_RECORD] != sha256::digest(&sector[..48]) || sector[RECOVERY_RECORD..].iter().any(|&b| b != 0) { return None; }
    (u16::from_le_bytes([sector[8], sector[9]]) == LAYOUT && sector[10..16] == [0; 6]).then(|| sector[16..48].try_into().unwrap())
}

// The first recovery record's sector from `lba` on, found by its frame alone (it opens only under its recovery key).
fn find_recovery<D: Device>(dev: &mut D, buffer: &mut [u8; BUFFER], mut lba: u64) -> Result<Option<u64>, Error> {
    let sectors = dev.sectors();
    while lba < sectors {
        let window = (sectors - lba).min(RECORD_SECTORS as u64) as usize;
        if !dev.read(lba, &mut buffer[..window * SECTOR]) { return Err(Error::Device); }
        let mut next = lba + window as u64;
        for at in 0..window {
            let here = lba + at as u64;
            let sector = &buffer[at * SECTOR..(at + 1) * SECTOR];
            let Some(n) = parse_frame(sector).filter(|&n| here + n as u64 <= sectors) else { continue };
            if n == 1 && sector[10..12] == RECOVERY.to_le_bytes() { return Ok(Some(here)); }
            next = here + n as u64;
            break;
        }
        lba = next;
    }
    Ok(None)
}

/// A memory domain (308-STO-0023): its number, its owner (a badge), whether its key is forgotten, and how many of its
/// records the last pass met; its keys and where its key record and tombstone lie; its term and mode, the counter of
/// its term record and where it lies (312-STO-0050).
#[derive(Clone, Copy)]
pub struct Domain { pub id: u16, pub owner: u16, pub forgotten: bool, pub records: u32, pub limit: u64, keys: Keys, key_at: u64, tomb_at: u64,
    pub until: u64, pub mode: TermMode, term_n: u32, term_at: u64 }
impl Domain {
    fn new(id: u16, owner: u16, limit: u64, keys: Keys, key_at: u64) -> Self {
        Domain { id, owner, forgotten: false, records: 0, limit, keys, key_at, tomb_at: 0, until: 0, mode: TermMode::Report, term_n: 0, term_at: 0 }
    }
}

pub struct Store<'a, D: Device> {
    dev: D,
    index: &'a mut [Entry],
    count: usize,
    heads: &'a mut [Head],
    names: usize,
    pins: &'a mut [Pin],
    pinned: usize,
    next_pin: u32,
    // What each owner may retain: three quarters of the medium, until whoever grants the clients sets quotas.
    quota: u64,
    // The owner a reserve is kept for (351-STO-0043): every other owner together retains at most `quota`, so a quarter
    // of the medium stays for it. None: no reserve (a RAM disk, where nothing is kept for later).
    reserve: Option<fn(u16) -> bool>,
    // Blank runs, sorted; runs past its length are not used until the next scan.
    holes: &'a mut [Extent],
    runs: usize,
    buffer: &'a mut [u8; BUFFER],
    // For walks of objects (publish, collect); taken while one runs, since the walk reads through the store itself.
    scratch: Option<&'a mut [u8; dag::CHUNK]>,
    now: u64,
    end: u64,
    bytes: u64,
    corrupt: u32,
    damaged: u64,
    // Where the last mount's scan found them, the first PLACES, and how many of those.
    places: [Damage; PLACES],
    placed: usize,
    crypto: &'a dyn Crypto,
    keys: Keys,
    // Whether this mount made the volume key, and from random bytes; and, for a key kept off the medium, its id and the
    // key, which a recovery record keeps (308-STO-0028).
    made: Option<bool>,
    kept: Option<([u8; 8], [u8; 32])>,
    // Where the first RECOVERIES recovery records lie, how many of them, and how many there are.
    recoveries: [u64; RECOVERIES],
    remembered: usize,
    recovered: usize,
    // The domain requests work in, and the domains the store keeps.
    domain: u16,
    domains: [Option<Domain>; DOMAINS],
    // Records a mount met before their domain's key record (sector, sectors, domain), and how many; more than fit make
    // the mount scan once more, every key known.
    deferred: [(u64, u64, u16); DEFERRED],
    waiting: usize,
    // The calendar time the store last heard (seconds since 1970 UTC; none: no clock), terms act on (312-STO-0050); term
    // records a mount met superseded, and the highest domain a term record named, which a new domain stays above.
    calendar: Option<u64>,
    stale_terms: [u64; STALE_TERMS],
    stale: usize,
    term_floor: u16,
    // Where the scrub goes on from (0: no pass under way), and what this pass found so far.
    scrub_at: u64,
    scrubbing: Scrubbed,
    // The block the last walk could not read, lacking or damaged (309-STO-0041).
    unread: Option<Cid>,
    // The kept index (310-STO-0064): the newest root's generation; whether it names an index; whether it must say none
    // before anything more is written (a write failed while it named one); the sectors its parts took and those taken
    // since; how the mount found the state.
    generation: u64,
    indexed: bool,
    unkeep_first: bool,
    kept_sectors: u64,
    since: u64,
    mounted: Mounted,
    // While a mount reads the records written after a kept index: how many it read, and whether one says it is stale.
    tailing: bool,
    tail: u32,
    stale_tail: bool,
    // Whether a blank run was left out of the list since the last pass (310-STO-0048): its sectors are found again only by one.
    dropped: bool,
}

// Records of domains not yet met a mount keeps for later.
const DEFERRED: usize = 64;

/// How a mount found the store's state (310-STO-0064).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mounted {
    /// Every record read and checked: the medium names no kept index.
    Pass,
    /// From the kept index of this generation and its parts, and the records written after it, read and checked.
    Index { generation: u64, parts: u32, tail: u32 },
    /// A kept index named but not used, for this reason: every record read and checked.
    Refused(&'static str),
}

/// A kept index written: its generation, its parts and their sectors, and the blocks, names and pins it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept { pub generation: u64, pub parts: u32, pub sectors: u64, pub blocks: u32, pub names: u32, pub pins: u32 }

// What a root names: the first part (sector, sectors, domain), the parts and items, and where the records end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IndexRoot { first: (u64, u64, u16), parts: u32, blocks: u32, names: u32, pins: u32, end: u64 }

fn root_record(generation: u64, index: Option<&IndexRoot>) -> [u8; ROOT_RECORD] {
    let mut r = [0u8; ROOT_RECORD];
    r[..8].copy_from_slice(ROOT_MAGIC);
    r[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    r[16..24].copy_from_slice(&generation.to_le_bytes());
    if let Some(i) = index {
        r[12..16].copy_from_slice(&1u32.to_le_bytes());
        r[24..28].copy_from_slice(&(i.first.0 as u32).to_le_bytes());
        r[28..30].copy_from_slice(&(i.first.1 as u16).to_le_bytes());
        r[30..32].copy_from_slice(&i.first.2.to_le_bytes());
        for (k, n) in [i.parts, i.blocks, i.names, i.pins].iter().enumerate() { r[32 + 4 * k..36 + 4 * k].copy_from_slice(&n.to_le_bytes()); }
        r[48..56].copy_from_slice(&i.end.to_le_bytes());
    }
    let check = sha256::digest(&r[..72]);
    r[72..].copy_from_slice(&check);
    r
}

// The generation an opened root sector holds, and the index it names (none: it says none).
fn parse_root(sector: &[u8]) -> Option<(u64, Option<IndexRoot>)> {
    if &sector[..8] != ROOT_MAGIC || u16::from_le_bytes([sector[8], sector[9]]) != LAYOUT || sector[10..12] != [0, 0] { return None; }
    if sector[56..72].iter().any(|&b| b != 0) || sector[72..ROOT_RECORD] != sha256::digest(&sector[..72]) || sector[ROOT_RECORD..].iter().any(|&b| b != 0) { return None; }
    let word = |at: usize| u32::from_le_bytes(sector[at..at + 4].try_into().unwrap());
    let generation = u64::from_le_bytes(sector[16..24].try_into().unwrap());
    match word(12) {
        0 if sector[24..56].iter().all(|&b| b == 0) => Some((generation, None)),
        1 => Some((generation, Some(IndexRoot {
            first: (word(24) as u64, u16::from_le_bytes([sector[28], sector[29]]) as u64, u16::from_le_bytes([sector[30], sector[31]])),
            parts: word(32), blocks: word(36), names: word(40), pins: word(44), end: u64::from_le_bytes(sector[48..56].try_into().unwrap()),
        }))),
        _ => None,
    }
}

// The parts of a kept index in the chain's order: the state, each domain's blocks, names and pins, the runs; the items of
// the state and of the runs are the caller's to count.
struct Chain<'c> { ids: &'c [u16], counts: &'c [[usize; 3]], group: usize, done: usize }
impl Chain<'_> {
    // The next part's kind, domain and items.
    fn next(&mut self) -> Option<(u16, u16, usize)> {
        let last = 1 + 3 * self.ids.len();
        loop {
            let (kind, domain, total) = match self.group {
                0 => (PART_STATE, VOLUME, None),
                g if g == last => (PART_RUNS, VOLUME, None),
                g if g > last => return None,
                g => { let (k, c) = ((g - 1) / 3, (g - 1) % 3); (PART_BLOCKS + c as u16, self.ids[k], Some(self.counts[k][c])) }
            };
            let Some(total) = total else { self.group += 1; return Some((kind, domain, 0)) };
            if self.done < total {
                let items = (total - self.done).min(per_part(kind));
                self.done += items;
                return Some((kind, domain, items));
            }
            (self.group, self.done) = (self.group + 1, 0);
        }
    }
}

// Whether an opened record is a part of a kept index, of any generation.
fn is_part(sector: &[u8]) -> bool { &sector[..8] == PART_MAGIC && u16::from_le_bytes([sector[8], sector[9]]) == LAYOUT }

fn put_u32(b: &mut [u8], at: usize, v: u32) { b[at..at + 4].copy_from_slice(&v.to_le_bytes()); }
fn get_u32(b: &[u8], at: usize) -> u32 { u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) }
fn get_u64(b: &[u8], at: usize) -> u64 { u64::from_le_bytes(b[at..at + 8].try_into().unwrap()) }
fn get_u16(b: &[u8], at: usize) -> u16 { u16::from_le_bytes([b[at], b[at + 1]]) }

// A version as a name's item holds it, and back.
fn version_item(v: &Version, out: &mut [u8]) {
    out[..8].copy_from_slice(&v.version.to_le_bytes());
    out[8..10].copy_from_slice(&v.owner.to_le_bytes());
    out[10..10 + cid::BYTES].copy_from_slice(&v.root);
    out[10 + cid::BYTES] = v.points as u8;
    out[11 + cid::BYTES..VERSION_ITEM].copy_from_slice(&v.size.to_le_bytes());
}
fn parse_version_item(b: &[u8]) -> Option<Version> {
    let points = match b[10 + cid::BYTES] { 0 => false, 1 => true, _ => return None };
    let root: [u8; cid::BYTES] = b[10..10 + cid::BYTES].try_into().unwrap();
    if points && Cid::from_bytes(&root).is_err() { return None; }
    Some(Version { version: get_u64(b, 0), owner: get_u16(b, 8), root, points, size: get_u64(b, 11 + cid::BYTES) })
}

fn free_marker(sectors: u64) -> [u8; FREE_RECORD] {
    let mut r = [0u8; FREE_RECORD];
    r[..8].copy_from_slice(FREE_MAGIC);
    r[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    r[12..16].copy_from_slice(&(sectors as u32).to_le_bytes());
    let check = sha256::digest(&r[..16]);
    r[16..48].copy_from_slice(&check);
    r
}

/// The sectors a free marker covers, if the sector is one.
fn parse_free(sector: &[u8]) -> Option<u64> {
    if &sector[..8] != FREE_MAGIC || sector[16..48] != sha256::digest(&sector[..16]) || sector[48..].iter().any(|&b| b != 0) { return None; }
    if u16::from_le_bytes([sector[8], sector[9]]) != LAYOUT || sector[10..12] != [0, 0] { return None; }
    let n = u32::from_le_bytes(sector[12..16].try_into().unwrap()) as u64;
    (n >= 1).then_some(n)
}

// Whether `data` is what its type says: any bytes are raw, a node must decode as a file's, a directory, a journal's
// entry, or a peer's statement or its record (315-STO-0061).
fn typed(codec: Codec, data: &[u8]) -> bool {
    codec == Codec::Raw || dag::decode(data).is_ok() || tree::decode(data).is_ok() || journal::decode(data).is_ok()
        || journal::decode_statement(data).is_ok() || journal::decode_record(data).is_ok()
}

/// Sectors of the record of a block of `len` bytes.
pub const fn record_sectors(len: usize) -> usize { sealed_sectors(HEADER + len) }

fn header(cid: &Cid, len: usize) -> [u8; HEADER] {
    let mut h = [0u8; HEADER];
    h[..8].copy_from_slice(RECORD_MAGIC);
    h[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    h[12..16].copy_from_slice(&(len as u32).to_le_bytes());
    h[16..52].copy_from_slice(&cid.to_bytes());
    let check = sha256::digest(&h[..52]);
    h[52..84].copy_from_slice(&check);
    h
}

/// The CID and length a sector's header names, if it is a whole, valid record header of this layout.
fn parse_header(sector: &[u8]) -> Option<(Cid, usize)> {
    if &sector[..8] != RECORD_MAGIC || sector[52..84] != sha256::digest(&sector[..52]) { return None; }
    if u16::from_le_bytes([sector[8], sector[9]]) != LAYOUT || sector[10..12] != [0, 0] { return None; }
    let len = u32::from_le_bytes(sector[12..16].try_into().unwrap()) as usize;
    if len > BLOCK_MAX { return None; }
    Some((Cid::from_bytes(&sector[16..52]).ok()?, len))
}

/// Whether every byte is zero, read eight at a time with no early exit, as a pass checks every blank sector (310-STO-0056).
pub fn zeros(bytes: &[u8]) -> bool {
    let words = bytes.chunks_exact(8);
    let rest = words.remainder().iter().fold(0, |a, &b| a | b);
    words.fold(0u64, |a, w| a | u64::from_ne_bytes(w.try_into().unwrap())) == 0 && rest == 0
}

// Whether every sector of the medium is zero.
fn blank<D: Device>(dev: &mut D, buffer: &mut [u8; BUFFER]) -> Result<bool, Error> {
    let sectors = dev.sectors();
    let mut lba = 0;
    while lba < sectors {
        let window = (sectors - lba).min(RECORD_SECTORS as u64) as usize;
        if !dev.read(lba, &mut buffer[..window * SECTOR]) { return Err(Error::Device); }
        if !zeros(&buffer[..window * SECTOR]) { return Ok(false); }
        lba += window as u64;
    }
    Ok(true)
}

/// The superblock of this layout: with the volume key's check, and the key in the clear or (`kept`) only the id it is
/// kept under; or (none) with no key yet.
pub fn superblock(key: Option<(&[u8; 32], &dyn Crypto)>, kept: Option<&[u8; 8]>) -> [u8; SECTOR] {
    let mut s = [0u8; SECTOR];
    s[..8].copy_from_slice(SUPER_MAGIC);
    s[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    s[10..12].copy_from_slice(&(SECTOR as u16).to_le_bytes());
    s[12] = match (key, kept) { (None, _) => KEY_NONE, (Some(_), None) => KEY_CLEAR, (Some(_), Some(_)) => KEY_KEPT };
    let check = sha256::digest(&s[..16]);
    s[16..48].copy_from_slice(&check);
    if let Some((key, crypto)) = key {
        match kept { Some(id) => s[48..56].copy_from_slice(id), None => s[48..80].copy_from_slice(key) }
        let aad = aad(&s, 0);
        let (nonce, tag) = Keys::new(key).seal(crypto, &aad, &mut s[92..124]);
        s[80..92].copy_from_slice(&nonce);
        s[124..140].copy_from_slice(&tag);
    }
    let check = sha256::digest(&s[..140]);
    s[140..SUPER].copy_from_slice(&check);
    s
}

// The volume key of a superblock of this layout, in it or from its keeper, once it opens the check; none if it has no
// key yet.
fn key_of(s: &[u8], crypto: &dyn Crypto, keeper: &mut Option<&mut dyn Keeper>) -> Result<Option<[u8; 32]>, Error> {
    let key: [u8; 32] = match s[12] {
        KEY_NONE if s[48..140].iter().all(|&b| b == 0) => return Ok(None),
        KEY_CLEAR => s[48..80].try_into().unwrap(),
        KEY_KEPT if s[56..80].iter().all(|&b| b == 0) => {
            let id: [u8; 8] = s[48..56].try_into().unwrap();
            keeper.as_mut().and_then(|k| k.get(&id)).ok_or(Error::Kept(id))?
        }
        _ => return Err(Error::Key),
    };
    if opens(s, crypto, &key) { Ok(Some(key)) } else { Err(Error::Key) }
}

// Whether `key` opens a superblock's check.
fn opens(s: &[u8], crypto: &dyn Crypto, key: &[u8; 32]) -> bool {
    let mut check: [u8; 32] = s[92..124].try_into().unwrap();
    crypto.open(&Keys::new(key).seal, s[80..92].try_into().unwrap(), &aad(s, 0), &mut check, s[124..140].try_into().unwrap()) && check == [0; 32]
}

// Whether `s` is a superblock of this layout: `Foreign` if it is no store's, `Layout` if it is another layout's.
fn check_superblock(s: &[u8]) -> Result<(), Error> {
    if &s[..8] != SUPER_MAGIC || s[16..48] != sha256::digest(&s[..16]) { return Err(Error::Foreign); }
    let layout = u16::from_le_bytes([s[8], s[9]]);
    if layout != LAYOUT { return Err(Error::Layout(layout)); }
    if s[10..12] != (SECTOR as u16).to_le_bytes() || s[13..16] != [0; 3] || s[140..SUPER] != sha256::digest(&s[..140])
        || s[SUPER..].iter().any(|&b| b != 0) { return Err(Error::Foreign); }
    Ok(())
}

/// The id a superblock's key is kept under by its keeper, if it is kept so.
pub fn kept_id(s: &[u8]) -> Option<[u8; 8]> {
    (s[..8] == *SUPER_MAGIC && s[12] == KEY_KEPT && s[140..SUPER] == sha256::digest(&s[..140])).then(|| s[48..56].try_into().unwrap())
}

/// What `renew` did: how many sectors it blanked, and the id the old store's volume key is kept under, if it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Renewed { pub blanked: u64, pub key: Option<[u8; 8]> }

/// Empties a store of the other layout `layout` on `dev` for this build, all it holds destroyed (310-STO-0068): what is not
/// blank after its superblock is blanked and flushed, then this layout's superblock without a key takes its place, and a
/// mount makes the key. Stopped before that, the medium is still a store of `layout`, refused by it, and this may be asked
/// again. `told` hears how far it is, a sector number. Nothing is written for a store of this layout (`Invalid`), of
/// another one than `layout` (`Layout`), or for what is no store (`Foreign`).
pub fn renew<D: Device>(dev: &mut D, layout: u16, buffer: &mut [u8; BUFFER], told: &mut dyn FnMut(u64)) -> Result<Renewed, Error> {
    if dev.sectors() <= FIRST { return Err(Error::Foreign); }
    if !dev.read(0, &mut buffer[..SECTOR]) { return Err(Error::Device); }
    match check_superblock(&buffer[..SECTOR]) {
        Err(Error::Layout(found)) if found == layout => {}
        Ok(()) => return Err(Error::Invalid),
        Err(e) => return Err(e),
    }
    if !dev.writable() { return Err(Error::ReadOnly); }
    let (key, sectors) = (kept_id(&buffer[..SECTOR]), dev.sectors());
    let (mut lba, mut blanked) = (1, 0);
    while lba < sectors {
        // Four runs are read, then those not blank written: a write ends what a device holds of a read ahead.
        let (mut used, mut count) = ([(0, 0); 4], 0);
        let end = (lba / (4 * RENEW) + 1).saturating_mul(4 * RENEW).min(sectors);
        while lba < end {
            let n = (RENEW - lba % RENEW).min(end - lba);
            let run = &mut buffer[..n as usize * SECTOR];
            if !dev.read(lba, run) { return Err(Error::Device); }
            if !zeros(run) { used[count] = (lba, n); count += 1; }
            lba += n;
        }
        if count > 0 { buffer.fill(0); }
        for &(at, n) in &used[..count] {
            if !dev.write(at, &buffer[..n as usize * SECTOR]) { return Err(Error::Device); }
            blanked += n;
        }
        told(lba);
    }
    if !flushed(dev) || !dev.write(0, &superblock(None, None)) || !flushed(dev) { return Err(Error::Device); }
    Ok(Renewed { blanked, key })
}

/// Gives `keeper` the volume key of the store on `dev` under its superblock's id, from the first recovery record that
/// `recovery` opens (308-STO-0028), so a medium whose keeper lacks it mounts. Nothing is written to the medium. A key
/// in the clear or none is `Invalid`; a recovery key that opens none, or a record whose key does not open the
/// superblock's check, `Key`; a keeper that does not keep it, `Kept`, and nothing is kept.
pub fn recover<D: Device>(dev: &mut D, crypto: &dyn Crypto, keeper: &mut dyn Keeper, recovery: &[u8; 16], buffer: &mut [u8; BUFFER]) -> Result<(), Error> {
    if dev.sectors() <= FIRST { return Err(Error::Foreign); }
    if !dev.read(0, &mut buffer[..SECTOR]) { return Err(Error::Device); }
    let s: [u8; SECTOR] = buffer[..SECTOR].try_into().unwrap();
    check_superblock(&s)?;
    let id: [u8; 8] = match s[12] {
        KEY_KEPT if s[56..80].iter().all(|&b| b == 0) => s[48..56].try_into().unwrap(),
        KEY_NONE | KEY_CLEAR => return Err(Error::Invalid),
        _ => return Err(Error::Key),
    };
    let keys = Keys::recovery(recovery, &id);
    let mut lba = FIRST;
    while let Some(at) = find_recovery(dev, buffer, lba)? {
        lba = at + 1;
        if !dev.read(at, &mut buffer[..SECTOR]) { return Err(Error::Device); }
        if !open_frame(crypto, Some(keys), &mut buffer[..SECTOR], at, 1, RECOVERY) { continue; }
        let volume = parse_recovery(&buffer[..SECTOR]).filter(|v| opens(&s, crypto, v));
        // The volume key does not stay in the caller's buffer.
        buffer[..SECTOR].fill(0);
        let volume = volume.ok_or(Error::Key)?;
        return if keeper.put(&id, &volume) { Ok(()) } else { Err(Error::Kept(id)) };
    }
    Err(Error::Key)
}

impl<'a, D: Device> Store<'a, D> {
    /// Mounts the store on `dev` at time `now` (ns), its records sealed with `crypto`: a blank medium is formatted (if
    /// writable), a store is scanned and its blocks opened and verified; anything else is refused. A medium without a
    /// volume key yet gets one, kept by `keeper` when there is one and the key is random, else in the superblock. `index`
    /// bounds how many blocks it can hold, `heads` how many names, `pins` how many pins, `holes` how many runs of blank
    /// sectors it uses. Every block starts a lease at `now`.
    #[allow(clippy::too_many_arguments)]
    pub fn mount(mut dev: D, crypto: &'a dyn Crypto, mut keeper: Option<&mut dyn Keeper>, index: &'a mut [Entry], heads: &'a mut [Head],
                 pins: &'a mut [Pin], holes: &'a mut [Extent], buffer: &'a mut [u8; BUFFER], scratch: &'a mut [u8; dag::CHUNK], now: u64) -> Result<Self, Error> {
        if dev.sectors() <= FIRST { return Err(Error::Full); }
        // An index entry names a record by a sector below 2^32 (2 TiB of 512-byte sectors).
        if dev.sectors() > 1 << 32 { return Err(Error::TooLarge); }
        if !dev.read(0, &mut buffer[..SECTOR]) { return Err(Error::Device); }
        let s: [u8; SECTOR] = buffer[..SECTOR].try_into().unwrap();
        let key = if s.iter().all(|&b| b == 0) {
            // Only a wholly blank medium is formatted: some file systems leave their first sectors zero.
            if !blank(&mut dev, buffer)? { return Err(Error::Foreign); }
            None
        } else {
            check_superblock(&s)?;
            key_of(&s, crypto, &mut keeper)?
        };
        let (key, made, kept) = match key {
            Some(key) => (key, None, (s[12] == KEY_KEPT).then(|| (s[48..56].try_into().unwrap(), key))),
            None => {
                if !dev.writable() { return Err(Error::ReadOnly); }
                let mut key = [0u8; 32];
                let random = crypto.random(&mut key);
                // Without a random source the key comes from the medium's size and the time: no weaker while it is kept
                // in the clear (308-STO-0021).
                if !random { key = hmac_sha256(&[0; 32], &[b"MIND-STO volume key", &dev.sectors().to_le_bytes(), &now.to_le_bytes()]); }
                // Only a random key is kept off the medium: a derived one could be found again without its keeper.
                let mut id = [0u8; 8];
                let kept = (random && crypto.random(&mut id) && keeper.as_mut().is_some_and(|k| k.put(&id, &key))).then_some(id);
                if !dev.write(0, &superblock(Some((&key, crypto)), kept.as_ref())) || !flushed(&mut dev) { return Err(Error::Device); }
                (key, Some(random), kept.map(|id| (id, key)))
            }
        };
        let quota = dev.sectors() * SECTOR as u64 / 4 * 3;
        // Every slot starts empty: what a slice held before is not this medium's.
        index.fill(Entry::EMPTY);
        let mut store = Store {
            dev, index, count: 0, heads, names: 0, pins, pinned: 0, next_pin: 1, quota, reserve: None, holes, runs: 0, buffer,
            scratch: Some(scratch), now, end: FIRST, bytes: 0, corrupt: 0, damaged: 0, places: [Damage::default(); PLACES], placed: 0, crypto, keys: Keys::new(&key), made, kept,
            recoveries: [0; RECOVERIES], remembered: 0, recovered: 0, domain: VOLUME, domains: [None; DOMAINS],
            deferred: [(0, 0, 0); DEFERRED], waiting: 0, calendar: None, stale_terms: [0; STALE_TERMS], stale: 0, term_floor: VOLUME,
            scrub_at: 0, scrubbing: Scrubbed::default(), unread: None, generation: 0, indexed: false, unkeep_first: false,
            kept_sectors: 0, since: 0, mounted: Mounted::Pass, tailing: false, tail: 0, stale_tail: false, dropped: false,
        };
        // A medium that had no key had no root sealed under it.
        if store.made.is_some() || !store.mount_kept()? { store.mount_pass()?; }
        store.size_retained();
        Ok(store)
    }

    /// Whether this mount made the volume key (it found none), and from random bytes.
    pub fn made(&self) -> Option<bool> { self.made }

    /// Where the volume key is kept: in the superblock in the clear (KEY_CLEAR) or by the keeper (KEY_KEPT).
    pub fn key_source(&self) -> u8 { if self.kept.is_some() { KEY_KEPT } else { KEY_CLEAR } }

    /// The time (ns, monotonic) the next requests happen at: leases are measured with it.
    pub fn set_time(&mut self, now: u64) { self.now = now; }

    /// Starts every block's lease at `now`: called when a mount is done, since verifying a whole medium can take longer
    /// than a lease, and a restart must not shorten the time a writer has.
    pub fn renew(&mut self, now: u64) {
        self.now = now;
        for e in self.index.iter_mut().filter(|e| e.used()) { e.lease = now; }
    }

    // Reads the medium in windows of RECORD_SECTORS and finds the runs of blank sectors. Mounting (`sweep` false)
    // opens every record, verifies it and builds the index and the names. A sweep frees the block records the index
    // does not retain at that place, the name records that are not current and the records that do not open; nothing
    // else is written.
    fn pass(&mut self, sweep: bool) -> Result<Collected, Error> {
        self.dev.forget();
        let sectors = self.dev.sectors();
        let mut freed = Collected::default();
        let (mut lba, mut run) = (FIRST, None::<u64>);
        (self.runs, self.end, self.damaged, self.placed, self.dropped) = (0, FIRST, 0, 0, false);
        if sweep { self.corrupt = 0; }
        for d in self.domains.iter_mut().flatten() { d.records = 0; }
        while lba < sectors {
            let window = (sectors - lba).min(RECORD_SECTORS as u64) as usize;
            if !self.dev.read(lba, &mut self.buffer[..window * SECTOR]) { return Err(Error::Device); }
            let mut at = 0;
            let mut next = lba + window as u64;
            while at < window {
                let here = lba + at as u64;
                let sector = &self.buffer[at * SECTOR..(at + 1) * SECTOR];
                if let Some(n) = parse_frame(sector).filter(|&n| here + n as u64 <= sectors) {
                    // The record is read again whole to be opened, so the next window starts after it.
                    let domain = u16::from_le_bytes([sector[10], sector[11]]);
                    let before = self.corrupt;
                    next = here + self.record(here, n as u64, domain, sweep, &mut run, &mut freed)?;
                    if self.corrupt != before { self.place_record(here, n)?; }
                    break;
                }
                if !zeros(sector) {
                    self.damaged += 1;
                    self.place_sector(here);
                    self.occupied(&mut run, here, 1);
                } else {
                    run.get_or_insert(here);
                }
                at += 1;
            }
            lba = next;
        }
        if let Some(start) = run { self.hole(start, sectors - start); }
        if sweep {
            // An entry the sweep did not meet and does not retain leaves the index too (its record was not found). A
            // removal shifts later entries back, so the same slot is looked at again.
            let mut i = 0;
            while i < self.index.len() {
                if self.index[i].used() && !self.retained(i) { self.remove(i); } else { i += 1; }
            }
            // A forgotten domain's records are all freed now: its tombstone goes, and its number may be given again.
            for k in 0..DOMAINS {
                let Some(d) = self.domains[k].filter(|d| d.forgotten) else { continue };
                if d.term_at != 0 { self.erase(d.term_at, 1)?; self.release(d.term_at, 1); }
                if d.tomb_at != 0 { self.erase(d.tomb_at, 1)?; self.release(d.tomb_at, 1); }
                self.domains[k] = None;
            }
        }
        freed.free = self.holes[..self.runs].iter().map(|h| h.len).sum();
        Ok(freed)
    }

    // The mount's scan. A domain's key record may lie after its records: those met before it wait, and are opened once
    // the scan is done; if more wait than fit, the store is scanned once more, every key known by then. A domain
    // forgotten whose key record is still there (a forget that stopped in the middle) has that record erased.
    fn mount_pass(&mut self) -> Result<(), Error> {
        self.waiting = 0;
        self.pass(false)?;
        if self.waiting > DEFERRED {
            (self.count, self.bytes, self.names, self.pinned, self.next_pin, self.corrupt) = (0, 0, 0, 0, 1, 0);
            (self.remembered, self.recovered) = (0, 0);
            self.index.fill(Entry::EMPTY);
            self.waiting = usize::MAX;
            self.pass(false)?;
        } else {
            self.open_deferred()?;
        }
        self.waiting = 0;
        self.settle_domains()
    }

    // Opens the records a mount met before their domain's key record, now that every key is known: one whose domain
    // still has none is corrupt.
    fn open_deferred(&mut self) -> Result<(), Error> {
        let waiting = core::mem::replace(&mut self.waiting, usize::MAX);
        for k in 0..waiting.min(DEFERRED) {
            let (lba, n, domain) = self.deferred[k];
            let before = self.corrupt;
            self.record(lba, n, domain, false, &mut None, &mut Collected::default())?;
            if self.corrupt != before { self.place_record(lba, n as usize)?; }
        }
        Ok(())
    }

    // After a mount's reading: a forgotten domain's key and term records left by a forget that stopped are erased, a
    // domain without a key record is not kept, and a term record a change superseded is erased.
    fn settle_domains(&mut self) -> Result<(), Error> {
        for k in 0..DOMAINS {
            let Some(d) = self.domains[k].as_mut().filter(|d| d.forgotten && d.key_at != 0) else { continue };
            let key_at = core::mem::take(&mut d.key_at);
            if self.dev.writable() { self.erase(key_at, 1)?; self.release(key_at, 1); }
        }
        // A forgotten domain's term record goes with its key (a forget stopped in the middle); a term record whose
        // domain has no key record and no tombstone (that record damaged) opens nothing: its domain is not kept.
        for k in 0..DOMAINS {
            let Some(d) = self.domains[k] else { continue };
            if d.forgotten && d.term_at != 0 {
                self.domains[k].as_mut().unwrap().term_at = 0;
                if self.dev.writable() { self.erase(d.term_at, 1)?; self.release(d.term_at, 1); }
            } else if !d.forgotten && d.key_at == 0 {
                self.domains[k] = None;
            }
        }
        // A change of term stopped between its two writes: the older record goes.
        for k in 0..core::mem::take(&mut self.stale) {
            if self.dev.writable() { self.erase(self.stale_terms[k], 1)?; self.release(self.stale_terms[k], 1); }
        }
        Ok(())
    }

    // Remembers a record counted corrupt, read again as it lies: how many of its last sectors are blank.
    fn place_record(&mut self, lba: u64, n: usize) -> Result<(), Error> {
        if self.placed == PLACES { return Ok(()); }
        if !self.dev.read(lba, &mut self.buffer[..n * SECTOR]) { return Err(Error::Device); }
        let blank = self.buffer[..n * SECTOR].chunks(SECTOR).rev().take_while(|s| zeros(s)).count() as u32;
        self.places[self.placed] = Damage { lba, sectors: n as u32, blank, record: true };
        self.placed += 1;
        Ok(())
    }

    // Remembers a sector neither blank nor a record's, with the one before it if that was one too.
    fn place_sector(&mut self, lba: u64) {
        if let Some(last) = self.places[..self.placed].last_mut().filter(|d| !d.record && d.lba + d.sectors as u64 == lba) { last.sectors += 1; return; }
        if self.placed == PLACES { return; }
        self.places[self.placed] = Damage { lba, sectors: 1, blank: 0, record: false };
        self.placed += 1;
    }

    /// Where damage lies: the first PLACES of the records and sectors that `stats` counts, met by the last pass, among the
    /// records after a kept index, or by a read since. A kept index holds them too, so a mount from it names them.
    pub fn places(&self) -> &[Damage] { &self.places[..self.placed] }

    /// Walks every object a pin or a name's kept version retains and tells `found` of each that is not whole, with the
    /// first block its walk lacks or cannot read, for the log of a mount that found damage (100005-STO-0066): until that
    /// block is put again no collection frees anything. Reads the objects' nodes, not their contents; returns how many.
    pub fn incomplete(&mut self, found: &mut dyn FnMut(&Holder, Option<Cid>)) -> Result<usize, Error> {
        let (current, mut count) = (self.domain, 0);
        let mut told = |s: &mut Self, holder: Holder, root: Cid, domain: u16| -> Result<(), Error> {
            s.domain = domain;
            let mut lacks = None;
            let walked = s.walk(&root, |s, cid| if s.contains(cid) { Ok(()) } else { lacks = Some(*cid); Err(dag::Error::NotFound) });
            s.domain = current;
            match walked {
                Ok(_) => Ok(()),
                Err(Error::Device) => Err(Error::Device),
                Err(_) => { count += 1; found(&holder, lacks.or(s.unread)); Ok(()) }
            }
        };
        for i in 0..self.pinned {
            let pin = self.pins[i];
            told(self, Holder::Pin { id: pin.id, domain: pin.domain }, pin.root(), pin.domain)?;
        }
        for i in 0..self.names {
            let head = self.heads[i];
            for v in head.retains() {
                let holder = Holder::Name { name: head.name, len: head.len as usize, version: v.version, domain: head.domain };
                told(self, holder, v.root().unwrap(), head.domain)?;
            }
        }
        Ok(count)
    }

    // A key record or tombstone found at `lba`.
    fn key_found(&mut self, lba: u64, record: KeyRecord) -> Result<(), Error> {
        let KeyRecord { domain: id, state, owner, limit_kib, key } = record;
        let k = match self.slot_of(id) {
            Some(k) => k,
            None => {
                let k = self.domains.iter().position(Option::is_none).ok_or(Error::Full)?;
                self.domains[k] = Some(Domain::new(id, owner, 0, Keys::NONE, 0));
                k
            }
        };
        let d = self.domains[k].as_mut().unwrap();
        if state == KEY_GONE {
            let was_live = !d.forgotten;
            (d.forgotten, d.tomb_at, d.keys) = (true, lba, Keys::NONE);
            // What the scan opened of it before the tombstone leaves the tables again.
            if was_live { self.drop_domain(id); }
        } else if d.key_at == 0 {
            (d.key_at, d.owner, d.limit) = (lba, owner, limit_kib as u64 * 1024);
            if !d.forgotten { d.keys = Keys::new(&key); }
        }
        Ok(())
    }

    // A term record found at `lba`: the latest of its domain's is kept, the other left for erasing after the scan. Its
    // domain's key record may lie further on.
    fn term_found(&mut self, lba: u64, (id, mode, n, until): (u16, TermMode, u32, u64)) -> Result<(), Error> {
        self.term_floor = self.term_floor.max(id);
        let k = match self.slot_of(id) {
            Some(k) => k,
            None => {
                let k = self.domains.iter().position(Option::is_none).ok_or(Error::Full)?;
                self.domains[k] = Some(Domain::new(id, 0, 0, Keys::NONE, 0));
                k
            }
        };
        let d = self.domains[k].as_mut().unwrap();
        if d.term_at == lba { return Ok(()); }
        let older = if d.term_at == 0 || n > d.term_n {
            let before = d.term_at;
            (d.until, d.mode, d.term_n, d.term_at) = (until, mode, n, lba);
            before
        } else { lba };
        if older != 0 && self.stale < STALE_TERMS { self.stale_terms[self.stale] = older; self.stale += 1; }
        Ok(())
    }

    fn slot_of(&self, id: u16) -> Option<usize> { self.domains.iter().position(|d| d.is_some_and(|d| d.id == id)) }

    // The keys the records of `domain` are sealed under: the volume's for its own and for the key records, a live
    // domain's own; none for a forgotten or unknown one, nor for the recovery records.
    fn keys_for(&self, domain: u16) -> Option<Keys> {
        match domain {
            VOLUME | KEYS => Some(self.keys),
            RECOVERY => None,
            _ => self.slot_of(domain).and_then(|k| self.domains[k]).filter(|d| !d.forgotten).map(|d| d.keys),
        }
    }

    // Opens the sealed record of `n` sectors at `here`: a mount indexes what it holds, a sweep keeps or frees it.
    // Returns the sectors it covers (a free marker covers more than its own).
    fn record(&mut self, here: u64, n: u64, domain: u16, sweep: bool, run: &mut Option<u64>, freed: &mut Collected) -> Result<u64, Error> {
        if domain == KEYS {
            // A mount learns the domains from their key records; a sweep keeps them, and drops a forgotten domain's
            // tombstone after it.
            if !sweep {
                match self.open(here, n as usize, KEYS)? {
                    true if n == 1 => match (parse_key(&self.buffer[..SECTOR]), parse_term(&self.buffer[..SECTOR])) {
                        (Some(key), _) => self.key_found(here, key)?,
                        (None, Some(term)) => self.term_found(here, term)?,
                        (None, None) => self.corrupt += 1,
                    },
                    _ => self.corrupt += 1,
                }
            }
            return self.settle(true, here, n, run, freed);
        }
        if domain == RECOVERY && n == 1 {
            // It opens only under its recovery key: kept as it is, and a mount remembers where, so it can be erased.
            if !sweep {
                if self.remembered < RECOVERIES { self.recoveries[self.remembered] = here; self.remembered += 1; }
                self.recovered += 1;
            }
            return self.settle(true, here, n, run, freed);
        }
        if domain != VOLUME {
            // A domain a term record named before its key record was met has no key yet either (312-STO-0065).
            let Some(k) = self.slot_of(domain).filter(|&k| self.domains[k].is_some_and(|d| d.forgotten || d.key_at != 0)) else {
                // Its key record may lie further on: the mount opens it then (mount_pass).
                if !sweep && self.waiting != usize::MAX {
                    if self.waiting < DEFERRED { self.deferred[self.waiting] = (here, n, domain); }
                    self.waiting += 1;
                    return self.settle(true, here, n, run, freed);
                }
                // No key and no tombstone: its key record may only be damaged, so the record is kept, counted corrupt.
                self.corrupt += 1;
                return self.settle(true, here, n, run, freed);
            };
            let d = self.domains[k].as_mut().unwrap();
            d.records += 1;
            if d.forgotten {
                // Its key is destroyed, so it never opens again: a sweep frees it.
                if sweep { freed.blocks += 1; }
                return self.settle(!sweep, here, n, run, freed);
            }
        }
        // What does not open is read as zeros, which no record is.
        let opened = self.open(here, n as usize, domain)?;
        let sector = &self.buffer[..SECTOR];
        let one = opened && n == 1;
        if let Some((cid, size)) = parse_header(sector).filter(|&(_, size)| opened && record_sectors(size) as u64 == n) {
            let keep = if sweep {
                match self.position(&cid.to_bytes(), domain) {
                    Ok(i) if self.index[i].lba as u64 == here && self.retained(i) => true,
                    // The indexed copy leaves the index before its sectors are erased, so a failure later in the sweep
                    // never leaves an erased block acknowledged (audit A05, 175-STO-0012).
                    Ok(i) if self.index[i].lba as u64 == here => { self.remove(i); false }
                    _ => false,
                }
            } else {
                let whole = self.intact(&cid, size);
                if !whole { self.corrupt += 1; }
                match self.position(&cid.to_bytes(), domain) {
                    Err(_) if whole => {
                        if self.count == self.limit() { return Err(Error::Full); }
                        self.insert(cid.to_bytes(), domain, here, size);
                    }
                    // A copy written after the kept index is the one to read: the indexed one may have been found corrupt.
                    Ok(i) if whole && self.tailing => self.index[i].lba = here as u32,
                    _ => {}
                }
                true
            };
            if !keep { freed.blocks += 1; }
            return self.settle(keep, here, n, run, freed);
        }
        if let Some(count) = parse_txn(sector).filter(|&c| opened && sealed_sectors((1 + c) * SECTOR) as u64 == n) {
            // A commit applies whole or not at all: its seal and its digest cover every entry (MC-4.10).
            if let Some(entries) = self.commit_entries(count) {
                let entries = &entries[..count];
                let keep = if sweep {
                    entries.iter().any(|(name, len, v)| self.find_in(domain, &name[..*len]).is_ok_and(|i| self.heads[i].versions().iter().any(|k| k.version == v.version)))
                } else {
                    for (name, len, v) in entries { self.keep_version(domain, &name[..*len], *v)?; }
                    true
                };
                if !keep { freed.names += count as u32; }
                return self.settle(keep, here, n, run, freed);
            }
        }
        if let Some((name, size, v)) = parse_name(sector).filter(|_| one) {
            let name = &name[..size];
            // A sweep frees a version the name no longer keeps.
            let keep = if sweep { self.find_in(domain, name).is_ok_and(|i| self.heads[i].versions().iter().any(|k| k.version == v.version)) } else { self.keep_version(domain, name, v)?; true };
            if !keep { freed.names += 1; }
            return self.settle(keep, here, n, run, freed);
        }
        if let Some(mut pin) = parse_pin(sector).filter(|_| one) {
            pin.domain = domain;
            let held = self.pins[..self.pinned].iter().position(|p| p.id == pin.id);
            let keep = if sweep { held.is_some_and(|k| self.pins[k].lba == here) } else {
                if held.is_none() {
                    if self.pinned == self.pins.len() { return Err(Error::Full); }
                    pin.lba = here;
                    self.pins[self.pinned] = pin;
                    self.pinned += 1;
                    self.next_pin = self.next_pin.max(pin.id.wrapping_add(1));
                }
                true
            };
            return self.settle(keep, here, n, run, freed);
        }
        if let Some(m) = parse_free(sector).filter(|&m| one && domain == VOLUME && here + m <= self.dev.sectors()) {
            // After a kept index nothing is freed until its root says none: one here means the index is stale.
            if self.tailing { self.stale_tail = true; return Ok(m); }
            // A collection stopped in the middle of freeing this: finish it.
            if self.dev.writable() { self.erase(here, m)?; run.get_or_insert(here); } else { self.occupied(run, here, m); }
            return Ok(m);
        }
        if opened && is_part(sector) {
            // A kept index's part: a mount keeps it; a sweep frees it, its root made to say none first (`erase`).
            if sweep { return self.settle(false, here, n, run, freed); }
            return self.settle(true, here, n, run, freed);
        }
        // A frame whose seal does not open, or whose record is none of this layout: corrupt. A sweep frees it unless the
        // index names its place, so a get still reports that block corrupt.
        if !sweep || self.index.iter().any(|e| e.used() && e.lba as u64 == here) {
            self.corrupt += 1;
            return self.settle(true, here, n, run, freed);
        }
        freed.blocks += 1;
        self.settle(false, here, n, run, freed)
    }

    // Keeps the `n` sectors of a record at `here` occupied, or frees them.
    fn settle(&mut self, keep: bool, here: u64, n: u64, run: &mut Option<u64>, freed: &mut Collected) -> Result<u64, Error> {
        if keep { self.occupied(run, here, n); } else { self.erase(here, n)?; run.get_or_insert(here); freed.sectors += n; }
        Ok(n)
    }

    // A version found on the medium: the name keeps it among its newest.
    fn keep_version(&mut self, domain: u16, name: &[u8], v: Version) -> Result<(), Error> {
        match self.find_in(domain, name) {
            Ok(i) => self.heads[i].keep(v),
            Err(i) => { if self.names == self.heads.len() { return Err(Error::Full); } self.add(i, Head::new(domain, name, v)); }
        }
        Ok(())
    }

    // The entries of the commit read into the buffer, if its digest and every entry check.
    fn commit_entries(&self, count: usize) -> Option<[([u8; NAME_MAX], usize, Version); COMMIT_MAX]> {
        let record = &self.buffer[..(1 + count) * SECTOR];
        if record[16..48] != txn_digest(record) { return None; }
        let mut entries = [([0u8; NAME_MAX], 0, Version::EMPTY); COMMIT_MAX];
        for (k, entry) in entries.iter_mut().take(count).enumerate() {
            *entry = parse_entry(&record[(1 + k) * SECTOR..(2 + k) * SECTOR])?;
            let name = &entry.0[..entry.1];
            // One entry per name.
            if record[SECTOR..(1 + k) * SECTOR].chunks(SECTOR).any(|s| parse_entry(s).is_some_and(|(n, l, _)| &n[..l] == name)) { return None; }
        }
        Some(entries)
    }

    // A record or damaged sector at `here`: the blank run before it ends.
    fn occupied(&mut self, run: &mut Option<u64>, here: u64, n: u64) {
        if let Some(start) = run.take() { self.hole(start, here - start); }
        self.end = self.end.max(here + n);
    }

    // A blank run a scan met, after every run it met before.
    fn hole(&mut self, start: u64, len: u64) {
        if len == 0 || !self.make_way(len) { return; }
        self.holes[self.runs] = Extent { start, len };
        self.runs += 1;
    }

    // Room in the list of runs for one of `len` sectors: if the list is full, its shortest run (the first of them) gives
    // way to a longer one, so the list keeps the longest met (310-STO-0048); false if each kept is as long.
    fn make_way(&mut self, len: u64) -> bool {
        if self.runs < self.holes.len() { return true; }
        self.dropped = true;
        let Some(i) = (0..self.runs).min_by_key(|&i| self.holes[i].len) else { return false };
        if self.holes[i].len >= len { return false; }
        self.holes.copy_within(i + 1..self.runs, i);
        self.runs -= 1;
        true
    }

    // Sectors made blank outside a scan: back among the runs, in order, as a scan's are kept.
    fn release(&mut self, start: u64, len: u64) {
        if !self.make_way(len) { return; }
        let at = self.holes[..self.runs].iter().position(|h| h.start > start).unwrap_or(self.runs);
        self.holes.copy_within(at..self.runs, at + 1);
        self.holes[at] = Extent { start, len };
        self.runs += 1;
    }

    // Frees `n` sectors at `lba`: a marker first, so a scan after a stop in the middle finishes it, then zeros. A kept
    // index's root says none before (310-STO-0064): sectors freed may be written again where its mount would not look.
    fn erase(&mut self, lba: u64, n: u64) -> Result<(), Error> {
        self.unkeep()?;
        self.write_record(lba, &free_marker(n), VOLUME)?;
        self.buffer.fill(0);
        let mut at = lba + 1;
        while at < lba + n {
            let k = (lba + n - at).min(RECORD_SECTORS as u64) as usize;
            if !self.dev.write(at, &self.buffer[..k * SECTOR]) { return Err(Error::Device); }
            at += k as u64;
        }
        if !flushed(&mut self.dev) || !self.dev.write(lba, &self.buffer[..SECTOR]) || !flushed(&mut self.dev) { return Err(Error::Device); }
        Ok(())
    }

    // The first run of blank sectors that holds `n`.
    fn find_room(&self, n: u64) -> Option<u64> { self.holes[..self.runs].iter().find(|h| h.len >= n).map(|h| h.start) }

    // Takes `n` sectors at `lba`, the start of a run.
    fn claim(&mut self, lba: u64, n: u64) {
        if let Some(i) = self.holes[..self.runs].iter().position(|h| h.start == lba) {
            self.holes[i].start += n;
            self.holes[i].len -= n;
            if self.holes[i].len == 0 { self.holes.copy_within(i + 1..self.runs, i); self.runs -= 1; }
        }
        self.end = self.end.max(lba + n);
        self.since += n;
    }

    // Room for `n` sectors, after a collection if there is none.
    fn room(&mut self, n: u64) -> Result<u64, Error> {
        if let Some(lba) = self.find_room(n) { return Ok(lba); }
        self.collect()?;
        self.find_room(n).ok_or(Error::Full)
    }

    // Seals the record of `len` bytes at buffer[FRAME..] in `domain` for `lba`, writes and flushes it. `NotFound` for a
    // domain without a key.
    fn write_sealed(&mut self, lba: u64, len: usize, domain: u16) -> Result<(), Error> {
        let keys = self.keys_for(domain).ok_or(Error::NotFound)?;
        self.write_under(lba, len, domain, &keys)
    }

    // The same under `keys`. Nothing is written while a kept index's root must first say none.
    fn write_under(&mut self, lba: u64, len: usize, domain: u16, keys: &Keys) -> Result<(), Error> {
        if self.unkeep_first { self.unkeep()?; }
        if !self.seal_write(lba, len, domain, keys) || !self.flush_after() { self.write_failed(); return Err(Error::Device); }
        Ok(())
    }

    // Seals the record of `len` bytes at buffer[FRAME..] and writes it at `lba`, unflushed.
    fn seal_write(&mut self, lba: u64, len: usize, domain: u16, keys: &Keys) -> bool {
        let n = seal_frame(self.crypto, keys, &mut self.buffer[..], lba, len, domain);
        // A scrub inside the blank run written now would read the record's middle as damaged: it goes on after it.
        if (lba + 1..lba + n as u64).contains(&self.scrub_at) { self.scrub_at = lba + n as u64; }
        self.dev.write(lba, &self.buffer[..n * SECTOR])
    }

    // A flush after writes (`flushed`); a drive found to refuse every flush keeps writes in no order a mount from a kept
    // index could trust, so its root must say none.
    fn flush_after(&mut self) -> bool {
        if self.dev.flush() { return true; }
        let refused = self.dev.refuses_flush();
        if refused && self.indexed { self.unkeep_first = true; }
        refused
    }

    // A write failed: it may have left its sectors blank or torn where a mount from the kept index reads, which would
    // stop there and miss what follows, so the root must say none before anything more is written.
    fn write_failed(&mut self) {
        if !self.indexed { return; }
        self.unkeep_first = true;
        let _ = self.unkeep();
    }

    // Makes the root say none (310-STO-0064), before anything is freed or after a write failed: a mount then reads the
    // whole medium. Until it is written, nothing else is.
    fn unkeep(&mut self) -> Result<(), Error> {
        if !self.indexed { self.unkeep_first = false; return Ok(()); }
        self.unkeep_first = true;
        self.write_root(None)?;
        (self.indexed, self.unkeep_first) = (false, false);
        Ok(())
    }

    // Writes and flushes the root of the next generation, naming `index` or none, over the older of the two.
    fn write_root(&mut self, index: Option<&IndexRoot>) -> Result<(), Error> {
        let generation = self.generation + 1;
        let lba = ROOTS[(generation % 2) as usize];
        self.buffer[FRAME..FRAME + ROOT_RECORD].copy_from_slice(&root_record(generation, index));
        let n = seal_frame(self.crypto, &self.keys, &mut self.buffer[..], lba, ROOT_RECORD, VOLUME);
        if !self.dev.write(lba, &self.buffer[..n * SECTOR]) { return Err(Error::Device); }
        // One that says none goes on a drive that refuses flushes too (a medium moved there): it is only written then.
        if !(if index.is_some() { self.dev.flush() } else { flushed(&mut self.dev) }) { return Err(Error::Device); }
        self.generation = generation;
        Ok(())
    }

    // Mounts from the kept index the newest root names, if it names one (310-STO-0064): its parts read, then the records
    // written after it. The roots alternate and the first one written says none, so a root that names an index has the
    // one before it beside it; if that one is lost or damaged, the newer may have been too, and the index is not used.
    // False if there is none, or (`mounted` says why) it is not used: the state is then empty for a full pass, and on a
    // writable medium the root says none.
    fn mount_kept(&mut self) -> Result<bool, Error> {
        if !self.dev.read(ROOTS[0], &mut self.buffer[..2 * SECTOR]) { return Err(Error::Device); }
        let mut sectors: [[u8; SECTOR]; 2] = [self.buffer[..SECTOR].try_into().unwrap(), self.buffer[SECTOR..2 * SECTOR].try_into().unwrap()];
        // Each slot's root, none while it is blank; an error if it does not open or is not of its slot.
        let mut roots: [Result<Option<(u64, Option<IndexRoot>)>, ()>; 2] = [Ok(None), Ok(None)];
        for (slot, s) in sectors.iter_mut().enumerate() {
            if zeros(s) { continue; }
            let opened = open_frame(self.crypto, Some(self.keys), s, ROOTS[slot], 1, VOLUME);
            roots[slot] = opened.then(|| parse_root(s)).flatten().filter(|&(g, _)| g % 2 == slot as u64).map(Some).ok_or(());
        }
        let newest = roots.iter().filter_map(|r| r.ok().flatten()).max_by_key(|&(g, _)| g);
        // The next root goes over the other slot: a damaged one, when the newest is whole or none is.
        self.generation = newest.map_or(roots[0].is_err() as u64, |(g, _)| g);
        let Some((generation, index)) = newest else {
            return if roots.iter().any(Result::is_err) { self.refuse_index("A ROOT IS DAMAGED") } else { Ok(false) };
        };
        let Some(root) = index else { return Ok(false) };
        let before = roots[(generation as usize + 1) % 2].ok().flatten().map(|(g, _)| g);
        if before.is_none() || before != generation.checked_sub(1) { return self.refuse_index("THE ROOT BEFORE IT IS LOST OR DAMAGED"); }
        self.indexed = true;
        if self.dev.refuses_flush() { return self.refuse_index("ITS DRIVE REFUSES FLUSHES"); }
        let why = self.read_index(&root);
        self.tailing = false;
        match why? {
            Some(why) => self.refuse_index(why),
            None => { self.mounted = Mounted::Index { generation, parts: root.parts, tail: self.tail }; Ok(true) }
        }
    }

    // The kept index is not used: whatever was read of it is dropped, and the root made to say none.
    fn refuse_index(&mut self, why: &'static str) -> Result<bool, Error> {
        self.forget_state();
        self.mounted = Mounted::Refused(why);
        self.indexed = true;
        if self.dev.writable() { let _ = self.unkeep(); } else { self.indexed = false; }
        Ok(false)
    }

    // Empties what a mount builds, for a full pass after a kept index was refused.
    fn forget_state(&mut self) {
        self.index.fill(Entry::EMPTY);
        (self.count, self.bytes, self.names, self.pinned, self.next_pin, self.corrupt, self.damaged, self.placed) = (0, 0, 0, 0, 1, 0, 0, 0);
        (self.remembered, self.recovered, self.waiting, self.stale, self.term_floor) = (0, 0, 0, 0, VOLUME);
        (self.runs, self.end, self.kept_sectors, self.since) = (0, FIRST, 0, 0);
        self.domains = [None; DOMAINS];
        (self.tailing, self.tail, self.stale_tail) = (false, 0, false);
    }

    // Reads the kept index `root` names and the records written after it; none if it holds, else why not.
    fn read_index(&mut self, root: &IndexRoot) -> Result<Option<&'static str>, Error> {
        let (sectors, generation) = (self.dev.sectors(), self.generation);
        let (mut at, mut seq, mut order, mut kept) = (Some(root.first), 0u32, (0u16, 0u16), 0u64);
        while let Some((lba, n, domain)) = at {
            if seq == root.parts { return Ok(Some("ITS CHAIN IS LONGER THAN ITS ROOT SAYS")); }
            if lba < FIRST || n == 0 || n > RECORD_SECTORS as u64 || lba + n > sectors { return Ok(Some("A PART LIES OUTSIDE THE MEDIUM")); }
            if !self.open(lba, n as usize, domain)? { return Ok(Some("A PART DOES NOT OPEN")); }
            let b = &self.buffer[..];
            let (kind, items) = (get_u16(b, 10), get_u32(b, 12) as usize);
            if !is_part(b) || get_u64(b, 16) != generation || get_u32(b, 24) != seq || !zeros(&b[36..PART_HEAD]) {
                return Ok(Some("A PART IS NOT OF ITS ROOT'S INDEX"));
            }
            // The state first, each domain's parts in order of domain and kind, the runs last.
            let follows = match kind {
                PART_STATE => seq == 0,
                PART_BLOCKS | PART_NAMES | PART_PINS => seq > 0 && order <= (domain, kind),
                PART_RUNS => seq > 0 && domain == VOLUME,
                _ => false,
            };
            if !follows || (kind == PART_STATE) != (domain == VOLUME && seq == 0) || items > per_part(kind) || sealed_sectors(part_len(kind, items)) as u64 > n {
                return Ok(Some("A PART IS OUT OF ITS PLACE"));
            }
            order = (domain, kind);
            let next = get_u32(b, 28) as u64;
            at = (next != 0).then(|| (next, get_u16(b, 32) as u64, get_u16(b, 34)));
            if kind == PART_RUNS && at.is_some() { return Ok(Some("A PART IS OUT OF ITS PLACE")); }
            let why = match kind {
                PART_STATE => self.read_state(items)?,
                PART_BLOCKS => self.read_blocks(domain, items)?,
                PART_NAMES => self.read_names(domain, items),
                PART_PINS => self.read_pins(domain, items),
                _ => self.read_runs(items),
            };
            if why.is_some() { return Ok(why); }
            (seq, kept) = (seq + 1, kept + n);
        }
        if seq != root.parts || order != (VOLUME, PART_RUNS) || (self.count, self.names, self.pinned) != (root.blocks as usize, root.names as usize, root.pins as usize) {
            return Ok(Some("ITS PARTS DO NOT MATCH ITS ROOT"));
        }
        if root.end < FIRST || root.end > sectors { return Ok(Some("A PART IS OUT OF ITS PLACE")); }
        (self.end, self.kept_sectors) = (root.end, kept);
        if !self.read_tail()? { return Ok(Some("A RECORD AFTER IT SAYS IT IS STALE")); }
        if self.waiting > DEFERRED { return Ok(Some("TOO MANY RECORDS AFTER IT LIE BEFORE THEIR DOMAIN'S KEY")); }
        self.open_deferred()?;
        self.waiting = 0;
        self.settle_domains()?;
        Ok(None)
    }

    // The state part in the buffer: the counts, and each domain's key, tombstone and term records, read again from the
    // medium as a pass reads them, so no key is copied into the index.
    fn read_state(&mut self, items: usize) -> Result<Option<&'static str>, Error> {
        let b = &self.buffer[PART_HEAD..];
        let (corrupt, damaged, next_pin, floor) = (get_u32(b, 0), get_u64(b, 4), get_u32(b, 12), get_u16(b, 16));
        let (remembered, recovered) = (get_u16(b, 18) as usize, get_u32(b, 20) as usize);
        let placed = get_u16(b, 40) as usize;
        if remembered > RECOVERIES || remembered > recovered || placed > PLACES || !zeros(&b[42..STATE_PLACES]) || items > DOMAINS
            || !zeros(&b[STATE_PLACES + placed * PLACE_ITEM..STATE_FIXED]) {
            return Ok(Some("ITS STATE DOES NOT HOLD"));
        }
        let mut places = [Damage::default(); PLACES];
        for (k, d) in places.iter_mut().take(placed).enumerate() {
            let e = &b[STATE_PLACES + k * PLACE_ITEM..];
            *d = Damage { lba: get_u32(e, 0) as u64, sectors: get_u32(e, 4), blank: get_u32(e, 8), record: get_u32(e, 12) == 1 };
            let fits = d.lba >= FIRST && d.sectors > 0 && d.lba + d.sectors as u64 <= self.dev.sectors() && d.blank <= d.sectors;
            if !fits || get_u32(e, 12) > 1 || (!d.record && d.blank != 0) { return Ok(Some("ITS STATE DOES NOT HOLD")); }
        }
        for k in 0..remembered { self.recoveries[k] = get_u32(b, 24 + 4 * k) as u64; }
        let mut domains = [(0u16, 0u32, [0u64; 3]); DOMAINS];
        for (k, d) in domains.iter_mut().take(items).enumerate() {
            let e = &b[STATE_FIXED + k * item_size(PART_STATE)..];
            *d = (get_u16(e, 0), get_u32(e, 4), [get_u32(e, 8) as u64, get_u32(e, 12) as u64, get_u32(e, 16) as u64]);
        }
        let before = self.corrupt;
        for &(_, _, places) in &domains[..items] {
            for lba in places.into_iter().filter(|&lba| lba != 0) {
                if lba < FIRST || lba >= self.dev.sectors() { return Ok(Some("ITS STATE DOES NOT HOLD")); }
                self.record(lba, 1, KEYS, false, &mut None, &mut Collected::default())?;
            }
        }
        // Each domain as its records say, and no other.
        let held = self.domains().count() == items && domains[..items].iter().all(|&(id, _, [key_at, tomb_at, term_at])| {
            self.slot_of(id).and_then(|k| self.domains[k]).is_some_and(|d| d.key_at == key_at && d.tomb_at == tomb_at && d.term_at == term_at
                && d.forgotten == (tomb_at != 0) && (d.forgotten || key_at != 0))
        });
        if self.corrupt != before || self.stale != 0 || !held { return Ok(Some("A DOMAIN'S RECORDS DO NOT MATCH IT")); }
        for &(id, records, _) in &domains[..items] { let k = self.slot_of(id).unwrap(); self.domains[k].as_mut().unwrap().records = records; }
        (self.corrupt, self.damaged, self.next_pin, self.remembered, self.recovered) = (corrupt, damaged, next_pin.max(1), remembered, recovered);
        (self.places, self.placed) = (places, placed);
        self.term_floor = self.term_floor.max(floor);
        Ok(None)
    }

    // A blocks part in the buffer: each entry into the index, unread.
    fn read_blocks(&mut self, domain: u16, items: usize) -> Result<Option<&'static str>, Error> {
        if self.slot_of(domain).is_none() && domain != VOLUME { return Ok(Some("A PART IS OUT OF ITS PLACE")); }
        let size = item_size(PART_BLOCKS);
        for k in 0..items {
            let e = &self.buffer[PART_HEAD + k * size..PART_HEAD + (k + 1) * size];
            let key: [u8; cid::BYTES] = e[..cid::BYTES].try_into().unwrap();
            let (lba, len) = (get_u32(e, cid::BYTES) as u64, get_u16(e, cid::BYTES + 4) as usize);
            let fits = len <= BLOCK_MAX && lba >= FIRST && lba + record_sectors(len) as u64 <= self.dev.sectors();
            if Cid::from_bytes(&key).is_err() || !fits || self.position(&key, domain).is_ok() { return Ok(Some("A BLOCK'S ENTRY DOES NOT HOLD")); }
            if self.count == self.limit() { return Err(Error::Full); }
            self.insert(key, domain, lba, len);
        }
        Ok(None)
    }

    // A names part in the buffer: each name with its versions, after every name before it.
    fn read_names(&mut self, domain: u16, items: usize) -> Option<&'static str> {
        let size = item_size(PART_NAMES);
        for k in 0..items {
            let e = &self.buffer[PART_HEAD + k * size..PART_HEAD + (k + 1) * size];
            let (len, count) = (e[0] as usize, e[1] as usize);
            if !(1..=NAME_MAX).contains(&len) || !(1..=HISTORY).contains(&count) || !zeros(&e[2 + len..2 + NAME_MAX]) { return Some("A NAME'S ENTRY DOES NOT HOLD"); }
            let mut head = Head { len: len as u8, count: count as u8, domain, ..Head::EMPTY };
            head.name[..len].copy_from_slice(&e[2..2 + len]);
            for v in 0..HISTORY {
                let item = &e[2 + NAME_MAX + v * VERSION_ITEM..2 + NAME_MAX + (v + 1) * VERSION_ITEM];
                match parse_version_item(item) {
                    Some(version) if v < count => head.kept[v] = version,
                    _ if v >= count && zeros(item) => {}
                    _ => return Some("A NAME'S ENTRY DOES NOT HOLD"),
                }
            }
            let sorted = self.names == 0 || (self.heads[self.names - 1].domain, self.heads[self.names - 1].name()) < (domain, head.name());
            if !valid_name(head.name()) || !sorted { return Some("A NAME'S ENTRY DOES NOT HOLD"); }
            if self.names == self.heads.len() { return Some("ITS NAMES DO NOT FIT"); }
            self.heads[self.names] = head;
            self.names += 1;
        }
        None
    }

    // A pins part in the buffer: each pin.
    fn read_pins(&mut self, domain: u16, items: usize) -> Option<&'static str> {
        let size = item_size(PART_PINS);
        for k in 0..items {
            let e = &self.buffer[PART_HEAD + k * size..PART_HEAD + (k + 1) * size];
            let root: [u8; cid::BYTES] = e[6..6 + cid::BYTES].try_into().unwrap();
            let pin = Pin { id: get_u32(e, 0), owner: get_u16(e, 4), root, lba: get_u32(e, 6 + cid::BYTES) as u64, size: get_u64(e, 10 + cid::BYTES), domain };
            let held = self.pins[..self.pinned].iter().any(|p| p.id == pin.id);
            if pin.id == 0 || held || Cid::from_bytes(&root).is_err() || pin.lba < FIRST || pin.lba >= self.dev.sectors() { return Some("A PIN'S ENTRY DOES NOT HOLD"); }
            if self.pinned == self.pins.len() { return Some("ITS PINS DO NOT FIT"); }
            self.pins[self.pinned] = pin;
            self.pinned += 1;
        }
        None
    }

    // The runs part in the buffer: the blank runs, in order, apart, on the medium.
    fn read_runs(&mut self, items: usize) -> Option<&'static str> {
        if items > self.holes.len() { return Some("ITS RUNS DO NOT FIT"); }
        let mut after = FIRST;
        for k in 0..items {
            let (start, len) = (get_u32(&self.buffer[..], PART_HEAD + 8 * k) as u64, get_u32(&self.buffer[..], PART_HEAD + 8 * k + 4) as u64);
            if start < after || len == 0 || start + len > self.dev.sectors() { return Some("ITS RUNS DO NOT HOLD"); }
            self.holes[k] = Extent { start, len };
            after = start + len;
        }
        self.runs = items;
        None
    }

    // Reads the records written after the kept index, as a pass reads them: from the start of each kept run (writes
    // take room only there, `claim`) up to its first blank sector, then RECORD_SECTORS more, which must be blank (a write
    // a power cut tore may have left its first sector blank). The runs then start after them. False if a record or a
    // sector there says the index is stale.
    fn read_tail(&mut self) -> Result<bool, Error> {
        (self.tailing, self.tail, self.stale_tail, self.waiting) = (true, 0, false, 0);
        self.dev.forget();
        let mut i = 0;
        while i < self.runs {
            let Extent { start, len } = self.holes[i];
            let (end, mut lba) = (start + len, start);
            while lba < end {
                let window = (end - lba).min(RECORD_SECTORS as u64) as usize;
                if !self.dev.read(lba, &mut self.buffer[..window * SECTOR]) { return Err(Error::Device); }
                let Some(n) = parse_frame(&self.buffer[..SECTOR]) else {
                    if !zeros(&self.buffer[..window * SECTOR]) { return Ok(false); }
                    break;
                };
                if lba + n as u64 > end { return Ok(false); }
                let (domain, before) = (get_u16(&self.buffer[..], 10), self.corrupt);
                let covers = self.record(lba, n as u64, domain, false, &mut None, &mut Collected::default())?;
                if self.stale_tail { return Ok(false); }
                if self.corrupt != before { self.place_record(lba, n)?; }
                lba += covers;
                self.tail += 1;
            }
            self.since += lba - start;
            if lba == end { self.holes.copy_within(i + 1..self.runs, i); self.runs -= 1; } else { self.holes[i] = Extent { start: lba, len: end - lba }; i += 1; }
        }
        Ok(true)
    }

    /// Writes the kept index (310-STO-0064): the state, each domain's blocks, names and pins sealed under its key, and the
    /// blank runs, as a chain of parts into blank runs, flushed, then a root that names it. The next mount reads it and
    /// the records written after it, not the whole medium. The root says none from the start, so a cut in the middle
    /// leaves a full pass; the parts of an index the root no longer names are freed by the next collection. `ReadOnly`
    /// for a medium that cannot be written; `Invalid` for one whose drive refuses flushes, which keeps writes in no order
    /// such a mount could trust; `Full` without room, nothing named.
    pub fn keep_index(&mut self) -> Result<Kept, Error> {
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        if self.dev.refuses_flush() { return Err(Error::Invalid); }
        self.unkeep()?;
        // The first root says none, so one that names an index always has another beside it (`mount_kept`).
        if self.generation == 0 { self.write_root(None)?; }
        // One runs part: past it, the shortest runs are dropped from the list, so no write goes where the mount would not look.
        while self.runs > per_part(PART_RUNS) {
            let i = (0..self.runs).min_by_key(|&i| self.holes[i].len).unwrap();
            self.holes.copy_within(i + 1..self.runs, i);
            self.runs -= 1;
        }
        let mut ids = [VOLUME; DOMAINS + 1];
        let mut n_ids = 1;
        for d in self.domains.iter().flatten().filter(|d| !d.forgotten) { ids[n_ids] = d.id; n_ids += 1; }
        ids[1..n_ids].sort_unstable();
        let ids = &ids[..n_ids];
        let mut counts = [[0usize; 3]; DOMAINS + 1];
        let of = |domain: u16| ids.iter().position(|&id| id == domain).ok_or(Error::Invalid);
        for e in self.index.iter().filter(|e| e.used()) { counts[of(e.domain)?][0] += 1; }
        for h in &self.heads[..self.names] { counts[of(h.domain)?][1] += 1; }
        for p in &self.pins[..self.pinned] { counts[of(p.domain)?][2] += 1; }
        let mut chain = Chain { ids, counts: &counts, group: 0, done: 0 };
        let (mut parts, mut sectors, mut cursor, mut group) = (0u32, 0u64, 0usize, (0u16, 0u16));
        let mut part = chain.next();
        let mut place = self.claim_part(part.unwrap())?;
        let first = place;
        while let Some(current) = part {
            part = chain.next();
            let next = match part.map(|p| self.claim_part(p)).transpose() {
                Ok(next) => next,
                Err(e) => { self.unclaim(place.0, place.1); return Err(e); }
            };
            let (kind, domain, _) = current;
            if (domain, kind) != group { (group, cursor) = ((domain, kind), if kind == PART_NAMES { self.heads[..self.names].partition_point(|h| h.domain < domain) } else { 0 }); }
            let len = self.fill_part(current, &mut cursor, parts, next, place.1);
            let keys = if domain == VOLUME { self.keys } else { self.keys_for(domain).ok_or(Error::Invalid)? };
            if !self.seal_write(place.0, len, domain, &keys) {
                if let Some((lba, n, _)) = next { self.unclaim(lba, n); }
                return Err(Error::Device);
            }
            (parts, sectors) = (parts + 1, sectors + place.1);
            if let Some(at) = next { place = at; }
        }
        let root = IndexRoot { first, parts, blocks: self.count as u32, names: self.names as u32, pins: self.pinned as u32, end: self.end };
        if !self.dev.flush() { return Err(Error::Device); }
        if let Err(e) = self.write_root(Some(&root)) {
            // It may have been written: the root must say none before anything more is.
            (self.indexed, self.unkeep_first) = (true, true);
            let _ = self.unkeep();
            return Err(e);
        }
        (self.indexed, self.kept_sectors, self.since) = (true, sectors, 0);
        Ok(Kept { generation: self.generation, parts, sectors, blocks: root.blocks, names: root.names, pins: root.pins })
    }

    // Takes room for a part of the kept index (the runs counted now, no fewer than they will be after); `Full` without.
    fn claim_part(&mut self, (kind, domain, items): (u16, u16, usize)) -> Result<(u64, u64, u16), Error> {
        let items = match kind { PART_STATE => self.domains().count(), PART_RUNS => self.runs, _ => items };
        let n = sealed_sectors(part_len(kind, items)) as u64;
        let lba = self.find_room(n).ok_or(Error::Full)?;
        self.claim(lba, n);
        Ok((lba, n, domain))
    }

    // Gives back sectors taken and not written: the run they were taken from starts at them again.
    fn unclaim(&mut self, lba: u64, n: u64) {
        match self.holes[..self.runs].iter().position(|h| h.start == lba + n) {
            Some(i) => self.holes[i] = Extent { start: lba, len: self.holes[i].len + n },
            None => self.release(lba, n),
        }
    }

    // Fills the buffer with a part of the kept index: its head, then its items from `cursor` on; returns its length,
    // that of its `sectors` for the runs (counted before their own room was taken).
    fn fill_part(&mut self, (kind, domain, items): (u16, u16, usize), cursor: &mut usize, seq: u32, next: Option<(u64, u64, u16)>, sectors: u64) -> usize {
        let items = match kind { PART_STATE => self.domains().count(), PART_RUNS => self.runs, _ => items };
        let len = if kind == PART_RUNS { sectors as usize * SECTOR - FRAME } else { part_len(kind, items) };
        let b = &mut self.buffer[FRAME..FRAME + len];
        b.fill(0);
        b[..8].copy_from_slice(PART_MAGIC);
        b[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
        b[10..12].copy_from_slice(&kind.to_le_bytes());
        put_u32(b, 12, items as u32);
        b[16..24].copy_from_slice(&(self.generation + 1).to_le_bytes());
        put_u32(b, 24, seq);
        if let Some((lba, n, d)) = next {
            put_u32(b, 28, lba as u32);
            b[32..34].copy_from_slice(&(n as u16).to_le_bytes());
            b[34..36].copy_from_slice(&d.to_le_bytes());
        }
        let b = &mut b[PART_HEAD..];
        match kind {
            PART_STATE => {
                put_u32(b, 0, self.corrupt);
                b[4..12].copy_from_slice(&self.damaged.to_le_bytes());
                put_u32(b, 12, self.next_pin);
                b[16..18].copy_from_slice(&self.term_floor.to_le_bytes());
                b[18..20].copy_from_slice(&(self.remembered as u16).to_le_bytes());
                put_u32(b, 20, self.recovered as u32);
                for k in 0..self.remembered { put_u32(b, 24 + 4 * k, self.recoveries[k] as u32); }
                b[40..42].copy_from_slice(&(self.placed as u16).to_le_bytes());
                for (k, d) in self.places[..self.placed].iter().enumerate() {
                    for (at, v) in [d.lba as u32, d.sectors, d.blank, d.record as u32].into_iter().enumerate() { put_u32(b, STATE_PLACES + k * PLACE_ITEM + 4 * at, v); }
                }
                for (k, d) in self.domains.iter().flatten().enumerate() {
                    let e = &mut b[STATE_FIXED + k * item_size(PART_STATE)..];
                    e[..2].copy_from_slice(&d.id.to_le_bytes());
                    put_u32(e, 4, d.records);
                    for (at, lba) in [d.key_at, d.tomb_at, d.term_at].into_iter().enumerate() { put_u32(e, 8 + 4 * at, lba as u32); }
                }
            }
            PART_BLOCKS => {
                let size = item_size(kind);
                for k in 0..items {
                    while !(self.index[*cursor].used() && self.index[*cursor].domain == domain) { *cursor += 1; }
                    let e = &self.index[*cursor];
                    let item = &mut b[k * size..(k + 1) * size];
                    item[..cid::BYTES].copy_from_slice(&e.key);
                    put_u32(item, cid::BYTES, e.lba);
                    item[cid::BYTES + 4..].copy_from_slice(&e.len.to_le_bytes());
                    *cursor += 1;
                }
            }
            PART_NAMES => {
                let size = item_size(kind);
                for k in 0..items {
                    let h = &self.heads[*cursor];
                    let item = &mut b[k * size..(k + 1) * size];
                    (item[0], item[1]) = (h.len, h.count);
                    item[2..2 + h.len as usize].copy_from_slice(h.name());
                    for (v, version) in h.versions().iter().enumerate() { version_item(version, &mut item[2 + NAME_MAX + v * VERSION_ITEM..]); }
                    *cursor += 1;
                }
            }
            PART_PINS => {
                let size = item_size(kind);
                for k in 0..items {
                    while self.pins[*cursor].domain != domain { *cursor += 1; }
                    let p = &self.pins[*cursor];
                    let item = &mut b[k * size..(k + 1) * size];
                    put_u32(item, 0, p.id);
                    item[4..6].copy_from_slice(&p.owner.to_le_bytes());
                    item[6..6 + cid::BYTES].copy_from_slice(&p.root);
                    put_u32(item, 6 + cid::BYTES, p.lba as u32);
                    item[10 + cid::BYTES..18 + cid::BYTES].copy_from_slice(&p.size.to_le_bytes());
                    *cursor += 1;
                }
            }
            _ => for k in 0..items {
                put_u32(b, 8 * k, self.holes[k].start as u32);
                put_u32(b, 8 * k + 4, self.holes[k].len as u32);
            },
        }
        len
    }

    /// How this mount found the store's state (310-STO-0064).
    pub fn mounted(&self) -> Mounted { self.mounted }

    /// Whether the medium names a kept index now: none after a mount by a full pass, an erase or a failed write, until
    /// `keep_index` writes one.
    pub fn index_kept(&self) -> bool { self.indexed }

    /// Sectors the last kept index took, and sectors written since it (or since the mount).
    pub fn index_sectors(&self) -> (u64, u64) { (self.kept_sectors, self.since) }

    /// Whether the list of blank runs holds every run: none was left out since the last pass (310-STO-0048). An index
    /// kept without one would hide its sectors from every mount after; a mount by a full pass finds them again.
    pub fn runs_whole(&self) -> bool { !self.dropped }

    fn write_record(&mut self, lba: u64, record: &[u8], domain: u16) -> Result<(), Error> {
        self.buffer[FRAME..FRAME + record.len()].copy_from_slice(record);
        self.write_sealed(lba, record.len(), domain)
    }

    // Reads the `n` sectors at `lba` and opens the record they seal in `domain`: it then starts the buffer, zeros after
    // it. If the frame does not cover exactly them, is of another domain or does not open, the buffer is zeros and false
    // returned.
    fn open(&mut self, lba: u64, n: usize, domain: u16) -> Result<bool, Error> {
        let keys = self.keys_for(domain);
        let b = &mut self.buffer[..n * SECTOR];
        if !self.dev.read(lba, b) { return Err(Error::Device); }
        Ok(open_frame(self.crypto, keys, b, lba, n, domain))
    }

    // Opens the record at `lba`; whether it is the block `cid` of `len` bytes, whole. Its bytes then follow the header.
    fn verify(&mut self, lba: u64, cid: &Cid, len: usize) -> Result<bool, Error> {
        let whole = self.open(lba, record_sectors(len), self.domain)? && self.intact(cid, len);
        if !whole { self.corrupt += 1; let _ = self.place_record(lba, record_sectors(len)); }
        Ok(whole)
    }

    // Whether the opened record in the buffer is the block `cid` of `len` bytes: its header names it, its bytes match.
    fn intact(&self, cid: &Cid, len: usize) -> bool {
        let data = &self.buffer[HEADER..HEADER + len];
        parse_header(&self.buffer[..SECTOR]) == Some((*cid, len)) && cid.matches(data) && typed(cid.codec(), data)
    }

    // The slot holding `key` of `domain`, or the empty slot where it would go (the number of slots when none is empty).
    fn position(&self, key: &[u8; cid::BYTES], domain: u16) -> Result<usize, usize> {
        let n = self.index.len();
        if n == 0 { return Err(0); }
        let mut at = home(key, domain, n);
        for _ in 0..n {
            let e = &self.index[at];
            if !e.used() { return Err(at); }
            if e.key == *key && e.domain == domain { return Ok(at); }
            at = if at + 1 == n { 0 } else { at + 1 };
        }
        Err(n)
    }
    // The most blocks the index takes: every slot of a small one, seven eighths of a large one, so a search for a block
    // that is not there ends soon.
    fn limit(&self) -> usize { let n = self.index.len(); if n > 64 { n - n / 8 } else { n } }
    fn contains(&self, cid: &Cid) -> bool { self.position(&cid.to_bytes(), self.domain).is_ok() }
    // Whether a collection keeps the block: a name retains it, or its lease runs.
    fn retained(&self, i: usize) -> bool { self.index[i].live() || self.now < self.index[i].lease.saturating_add(LEASE_NS) }

    // Callers check first that the key is not there and that the index has room (`limit`).
    fn insert(&mut self, key: [u8; cid::BYTES], domain: u16, lba: u64, len: usize) {
        let at = self.position(&key, domain).unwrap_err();
        self.index[at] = Entry { lease: self.now, lba: lba as u32, len: len as u16, flags: USED, key, domain };
        self.count += 1;
        self.bytes += len as u64;
    }

    // Empties a slot and moves back the entries after it that would no longer be found (deletion without tombstones).
    fn remove(&mut self, at: usize) {
        self.bytes -= self.index[at].len as u64;
        self.count -= 1;
        let n = self.index.len();
        let (mut hole, mut next) = (at, (at + 1) % n);
        while next != at && self.index[next].used() {
            let home = home(&self.index[next].key, self.index[next].domain, n);
            // The entry stays if its home lies cyclically after the hole, up to where it is.
            let stays = if hole < next { hole < home && home <= next } else { hole < home || home <= next };
            if !stays { self.index[hole] = self.index[next]; hole = next; }
            next = (next + 1) % n;
        }
        self.index[hole] = Entry::EMPTY;
    }

    pub fn has(&self, cid: &Cid) -> bool { self.contains(cid) }

    // A name of the domain requests work in, as find_in.
    fn find(&self, name: &[u8]) -> Result<usize, usize> { self.find_in(self.domain, name) }

    // The head of `name` in `domain`, or where it would go: heads are sorted by domain, then name.
    fn find_in(&self, domain: u16, name: &[u8]) -> Result<usize, usize> {
        self.heads[..self.names].binary_search_by(|h| (h.domain, h.name()).cmp(&(domain, name)))
    }

    fn add(&mut self, at: usize, head: Head) {
        self.heads.copy_within(at..self.names, at + 1);
        self.heads[at] = head;
        self.names += 1;
    }

    /// The current version and root of `name`; not found once it is removed.
    pub fn resolve(&self, name: &[u8]) -> Result<(u64, Cid), Error> {
        if !valid_name(name) { return Err(Error::Invalid); }
        let head = &self.heads[self.find(name).map_err(|_| Error::NotFound)?];
        head.latest().root().map(|root| (head.latest().version, root)).ok_or(Error::NotFound)
    }

    /// The current names that start with `prefix` and sort after `after` (empty: from the first), in byte order, with
    /// their versions and roots; a removed name is skipped (300-STO-0018).
    pub fn names<'s>(&'s self, prefix: &[u8], after: &[u8]) -> Result<impl Iterator<Item = (&'s [u8], u64, Cid)> + 's, Error> {
        let part = |s: &[u8]| s.len() <= NAME_MAX && (s.is_empty() || valid_name(s));
        if !part(prefix) || !part(after) { return Err(Error::Invalid); }
        // A domain's names are one run of the heads, sorted by name.
        let all = &self.heads[..self.names];
        let heads = &all[all.partition_point(|h| h.domain < self.domain)..all.partition_point(|h| h.domain <= self.domain)];
        // Names are kept sorted, so those with the prefix are one run.
        let start = heads.partition_point(|h| h.name() < prefix).max(if after.is_empty() { 0 } else { heads.partition_point(|h| h.name() <= after) });
        let prefix_len = prefix.len();
        let mut first = [0u8; NAME_MAX];
        first[..prefix_len].copy_from_slice(prefix);
        Ok(heads[start..].iter().take_while(move |h| h.name().starts_with(&first[..prefix_len]))
            .filter_map(|h| h.latest().root().map(|root| (h.name(), h.latest().version, root))))
    }

    /// The versions of `name` the store keeps, newest first (a version without a root removed the name).
    pub fn history(&self, name: &[u8]) -> Result<&[Version], Error> {
        if !valid_name(name) { return Err(Error::Invalid); }
        Ok(self.heads[self.find(name).map_err(|_| Error::NotFound)?].versions())
    }

    /// Walks the object, directory tree or journal `root` through the store, within the steps it gives its own walks;
    /// `visit` sees the store and each block's CID before the walk reads it (a copy's blocks follow it, 309-STO-0040).
    pub fn walk(&mut self, root: &Cid, visit: impl FnMut(&mut Self, &Cid) -> Result<(), dag::Error>) -> Result<u64, Error> {
        let scratch = self.scratch.take().ok_or(Error::Device)?;
        let steps = self.steps();
        self.unread = None;
        let walked = journal::walk(self, root, scratch, steps, visit);
        self.scratch = Some(scratch);
        walked.map_err(|e| match e {
            dag::Error::NotFound => Error::Incomplete,
            dag::Error::Corrupt => Error::Corrupt,
            dag::Error::Store => Error::Device,
            _ => Error::Invalid,
        })
    }

    /// The block the last walk stopped at, one the store lacks or holds damaged, read by the walk itself: where a rebuild
    /// from the copy says it stopped (309-STO-0041). A block `visit` reads is its own to tell.
    pub fn unread(&self) -> Option<Cid> { self.unread }

    // Steps a walk may take: four for each block the index can hold. A tree that needs more is refused as out of shape,
    // so no root keeps the store at it longer than its medium's worth.
    fn steps(&self) -> u64 { 4 * self.limit() as u64 + 64 }

    // The size of every retained object, for the owners' accounts: read from each root (a directory's from its nodes, a
    // journal's from its entries and its contents' roots), in its domain, once a mount is done.
    fn size_retained(&mut self) {
        let Some(scratch) = self.scratch.take() else { return };
        let (current, steps) = (self.domain, self.steps());
        // A kept index holds the sizes it knew (310-STO-0064): an object's size never changes.
        for i in 0..self.names {
            self.domain = self.heads[i].domain;
            for k in 0..self.heads[i].count as usize {
                if self.heads[i].kept[k].size != 0 { continue; }
                if let Some(root) = self.heads[i].kept[k].root() { self.heads[i].kept[k].size = journal::size(self, &root, scratch, steps).unwrap_or(0); }
            }
        }
        for i in 0..self.pinned {
            if self.pins[i].size != 0 { continue; }
            self.domain = self.pins[i].domain;
            let root = self.pins[i].root();
            self.pins[i].size = journal::size(self, &root, scratch, steps).unwrap_or(0);
        }
        self.domain = current;
        self.scratch = Some(scratch);
    }

    // The roots `owner` retains through its names' kept versions and its pins, each with its domain, with their
    // objects' sizes.
    // The roots the owners `of` takes retain, through their names' kept versions and their pins.
    fn owned_where(&self, of: impl Fn(u16) -> bool + Copy + 'static) -> impl Iterator<Item = (Root, u64)> + '_ {
        self.heads[..self.names].iter().flat_map(|h| { let d = h.domain; h.retains().map(move |v| (d, v)) })
            .filter(move |(_, v)| of(v.owner)).map(|(d, v)| ((v.root, d), v.size))
            .chain(self.pins[..self.pinned].iter().filter(move |p| of(p.owner)).map(|p| ((p.root, p.domain), p.size)))
    }

    // The bytes `owner` retains, each root counted once however many names and pins retain it; with the roots of
    // `extra` added unless it holds them already.
    fn retained_by(&self, owner: u16, extra: &[(Root, u64)]) -> u64 { self.retained_where(move |o| o == owner, extra) }

    // The bytes the owners `of` takes retain together, each root counted once across them all, with `extra`'s roots.
    fn retained_where(&self, of: impl Fn(u16) -> bool + Copy + 'static, extra: &[(Root, u64)]) -> u64 {
        let mut total = 0;
        for (k, (root, size)) in self.owned_where(of).enumerate() {
            if !self.owned_where(of).take(k).any(|(r, _)| r == root) { total += size; }
        }
        for (k, (root, size)) in extra.iter().enumerate() {
            if !self.owned_where(of).any(|(r, _)| r == *root) && !extra[..k].iter().any(|(r, _)| r == root) { total += size; }
        }
        total
    }

    /// Keeps a quarter of the medium for the owners `kept_for` takes (351-STO-0043): every other owner together then
    /// retains at most three quarters, each root counted once across them; None keeps nothing aside.
    pub fn reserve_for(&mut self, kept_for: Option<fn(u16) -> bool>) { self.reserve = kept_for; }

    // Whether `owner` may retain `extra` too: within its own quota, and, when a reserve is kept for another, with every
    // owner the reserve is not for, together, within the same quota.
    fn within_quota(&self, owner: u16, extra: &[(Root, u64)]) -> bool {
        if self.retained_by(owner, extra) > self.quota { return false; }
        // A domain with a limit of its own: its names and pins together within it too (312-STO-0046).
        if let Some(limit) = self.domain_limit(self.domain) {
            if self.retained_in(self.domain, extra) > limit { return false; }
        }
        match self.reserve {
            Some(kept_for) if !kept_for(owner) => self.retained_where(move |o| !kept_for(o), extra) <= self.quota,
            _ => true,
        }
    }

    // Domain `id`'s own limit in bytes; none for the volume, a forgotten or unknown domain, or a limit of 0.
    fn domain_limit(&self, id: u16) -> Option<u64> {
        if id == VOLUME { return None; }
        self.domains().find(|d| d.id == id && !d.forgotten).map(|d| d.limit).filter(|&limit| limit > 0)
    }

    // The bytes domain `id`'s names and pins retain, whoever owns them, each root counted once; with `extra`'s roots
    // in that domain added unless it holds them already.
    fn retained_in(&self, id: u16, extra: &[(Root, u64)]) -> u64 {
        let held = || self.owned_where(|_| true).filter(move |(root, _)| root.1 == id);
        let mut total = 0;
        for (k, (root, size)) in held().enumerate() {
            if !held().take(k).any(|(r, _)| r == root) { total += size; }
        }
        for (k, (root, size)) in extra.iter().enumerate() {
            if root.1 == id && !held().any(|(r, _)| r == *root) && !extra[..k].iter().any(|(r, _)| r == root) { total += size; }
        }
        total
    }

    /// What domain `id` of `owner` retains, its own limit (`quota`, 0 for none), and its names and pins (312-STO-0046).
    /// `NotFound` for a domain not live, `Rights` for another owner's.
    pub fn domain_usage(&self, id: u16, owner: u16) -> Result<Usage, Error> {
        let d = self.domains().find(|d| d.id == id && !d.forgotten).ok_or(Error::NotFound)?;
        if d.owner != owner { return Err(Error::Rights); }
        Ok(Usage {
            retained: self.retained_in(id, &[]),
            quota: d.limit,
            names: self.heads[..self.names].iter().filter(|h| h.domain == id && !h.removed()).count() as u32,
            pins: self.pins[..self.pinned].iter().filter(|p| p.domain == id).count() as u32,
        })
    }

    /// What `owner` retains and may retain.
    pub fn usage(&self, owner: u16) -> Usage {
        Usage {
            retained: self.retained_by(owner, &[]),
            // Under a reserve another owner's quota is what the others together leave it.
            quota: match self.reserve {
                Some(kept_for) if !kept_for(owner) => {
                    let (own, together) = (self.retained_by(owner, &[]), self.retained_where(move |o| !kept_for(o), &[]));
                    self.quota.saturating_sub(together.saturating_sub(own))
                }
                _ => self.quota,
            },
            names: self.heads[..self.names].iter().filter(|h| !h.removed() && h.latest().owner == owner).count() as u32,
            pins: self.pins[..self.pinned].iter().filter(|p| p.owner == owner).count() as u32,
        }
    }

    /// Publishes `root` as the next version of `name` for `owner` if `expected` is its current version (0: a new
    /// name; after a removal, the removal's version), once every block of the object `root` names is stored (MC-4.3,
    /// 4.4) and within the owner's quota (MC-4.11); returns the new version after the device has flushed it. The
    /// record links the version before; the name keeps its last HISTORY versions.
    pub fn publish(&mut self, name: &[u8], expected: u64, root: &Cid, owner: u16) -> Result<u64, Error> {
        if !valid_name(name) { return Err(Error::Invalid); }
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        self.retaining()?;
        let current = self.find(name).map_or(0, |i| self.heads[i].latest().version);
        if expected != current { return Err(Error::Conflict); }
        if self.find(name).is_err() && self.names == self.heads.len() { return Err(Error::Full); }
        // Room first: a collection it starts may free blocks of `root` whose lease ended, and the check below sees it.
        let lba = self.room(1)?;
        let size = self.walk(root, |s, cid| if s.contains(cid) { Ok(()) } else { Err(dag::Error::NotFound) })?;
        if !self.within_quota(owner, &[((root.to_bytes(), self.domain), size)]) { return Err(Error::Quota); }
        let previous = self.find(name).ok().and_then(|i| self.heads[i].latest().root());
        let v = Version { version: current + 1, owner, root: root.to_bytes(), points: true, size };
        self.claim(lba, 1);
        self.write_record(lba, &name_record(name, &v, previous)[..NAME_RECORD], self.domain)?;
        match self.find(name) { Ok(i) => self.heads[i].keep(v), Err(i) => self.add(i, Head::new(self.domain, name, v)) }
        Ok(v.version)
    }

    /// Removes `name` for `owner` if `expected` is its current version: a version without a root, which ends what the
    /// name retains (deleting a reference, not data: the objects go when a collection finds nothing else retains
    /// them, MC-4.8). Returns the removal's version; publishing from it creates the name again.
    pub fn unpublish(&mut self, name: &[u8], expected: u64, owner: u16) -> Result<u64, Error> {
        if !valid_name(name) { return Err(Error::Invalid); }
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        let i = self.find(name).map_err(|_| Error::NotFound)?;
        if self.heads[i].removed() { return Err(Error::NotFound); }
        if expected != self.heads[i].latest().version { return Err(Error::Conflict); }
        let lba = self.room(1)?;
        let i = self.find(name).map_err(|_| Error::NotFound)?;
        let previous = self.heads[i].latest().root();
        let v = Version { version: expected + 1, owner, ..Version::EMPTY };
        self.claim(lba, 1);
        self.write_record(lba, &name_record(name, &v, previous)[..NAME_RECORD], self.domain)?;
        self.heads[i].keep(v);
        Ok(v.version)
    }

    /// Changes up to COMMIT_MAX names for `owner` at once, all or none (MC-4.10): each from the version it expects, to
    /// a complete root or to a removal, within the owner's quota. One record holds every change and one digest covers
    /// it, so a mount finds all of them or none; returns the new versions after the device has flushed it.
    pub fn commit(&mut self, updates: &[Update], owner: u16) -> Result<[u64; COMMIT_MAX], Error> {
        let n = updates.len();
        if n == 0 || n > COMMIT_MAX { return Err(Error::Invalid); }
        self.retaining()?;
        for (k, u) in updates.iter().enumerate() {
            if !valid_name(u.name) || updates[..k].iter().any(|w| w.name == u.name) { return Err(Error::Invalid); }
        }
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        let mut new = 0;
        for u in updates {
            let current = match self.find(u.name) {
                Ok(i) if u.root.is_none() && self.heads[i].removed() => return Err(Error::NotFound),
                Ok(i) => self.heads[i].latest().version,
                Err(_) if u.root.is_none() => return Err(Error::NotFound),
                Err(_) => { new += 1; 0 }
            };
            if u.expected != current { return Err(Error::Conflict); }
        }
        if self.names + new > self.heads.len() { return Err(Error::Full); }
        // Room first: a collection it starts may free blocks whose lease ended, and the checks below see it.
        let size = (1 + n) * SECTOR;
        let lba = self.room(sealed_sectors(size) as u64)?;
        let mut extra = [(([0u8; cid::BYTES], self.domain), 0u64); COMMIT_MAX];
        for (k, u) in updates.iter().enumerate() {
            if let Some(root) = u.root {
                let size = self.walk(&root, |s, cid| if s.contains(cid) { Ok(()) } else { Err(dag::Error::NotFound) })?;
                extra[k] = ((root.to_bytes(), self.domain), size);
            }
        }
        // A removal adds a zero root of no size: it changes nothing.
        if !self.within_quota(owner, &extra[..n]) { return Err(Error::Quota); }
        let mut versions = [0u64; COMMIT_MAX];
        let domain = self.domain;
        let record = &mut self.buffer[FRAME..FRAME + size];
        record.fill(0);
        record[..8].copy_from_slice(TXN_MAGIC);
        record[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
        record[10..12].copy_from_slice(&(n as u16).to_le_bytes());
        for (k, u) in updates.iter().enumerate() {
            let head = self.heads[..self.names].binary_search_by(|h| (h.domain, h.name()).cmp(&(domain, u.name))).ok().map(|i| &self.heads[i]);
            let previous = head.and_then(|h| h.latest().root());
            versions[k] = head.map_or(0, |h| h.latest().version) + 1;
            let v = Version { version: versions[k], owner, root: u.root.map_or([0; cid::BYTES], |r| r.to_bytes()), points: u.root.is_some(), size: extra[k].1 };
            let mut entry = name_record(u.name, &v, previous);
            entry[..8].fill(0);
            entry[160..NAME_RECORD].fill(0);
            record[(1 + k) * SECTOR..(2 + k) * SECTOR].copy_from_slice(&entry);
        }
        let check = txn_digest(record);
        record[16..48].copy_from_slice(&check);
        self.claim(lba, sealed_sectors(size) as u64);
        self.write_sealed(lba, size, domain)?;
        for (k, u) in updates.iter().enumerate() {
            let v = Version { version: versions[k], owner, root: u.root.map_or([0; cid::BYTES], |r| r.to_bytes()), points: u.root.is_some(), size: extra[k].1 };
            self.keep_version(domain, u.name, v)?;
        }
        Ok(versions)
    }

    /// The current version and root of each name, read between two requests (no root: removed; version 0: none).
    pub fn snapshot(&self, name: &[u8]) -> Result<(u64, Option<Cid>), Error> {
        if !valid_name(name) { return Err(Error::Invalid); }
        Ok(self.find(name).map_or((0, None), |i| (self.heads[i].latest().version, self.heads[i].latest().root())))
    }

    /// Pins the object `root` for `owner` until it unpins it, once every block of it is stored and within the owner's
    /// quota; returns the pin's id after the device has flushed it.
    pub fn pin(&mut self, root: &Cid, owner: u16) -> Result<u32, Error> {
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        self.retaining()?;
        if self.pinned == self.pins.len() { return Err(Error::Full); }
        let lba = self.room(1)?;
        let size = self.walk(root, |s, cid| if s.contains(cid) { Ok(()) } else { Err(dag::Error::NotFound) })?;
        if !self.within_quota(owner, &[((root.to_bytes(), self.domain), size)]) { return Err(Error::Quota); }
        let pin = Pin { id: self.next_pin, owner, root: root.to_bytes(), lba, size, domain: self.domain };
        self.claim(lba, 1);
        self.write_record(lba, &pin_record(&pin)[..PIN_RECORD], self.domain)?;
        self.next_pin = self.next_pin.wrapping_add(1).max(1);
        self.pins[self.pinned] = pin;
        self.pinned += 1;
        Ok(pin.id)
    }

    /// Ends `owner`'s pin `id`: its record is freed at once; the object goes when nothing else retains it.
    pub fn unpin(&mut self, id: u32, owner: u16) -> Result<(), Error> {
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        let k = self.pins[..self.pinned].iter().position(|p| p.id == id && p.domain == self.domain).ok_or(Error::NotFound)?;
        if self.pins[k].owner != owner { return Err(Error::Rights); }
        let lba = self.pins[k].lba;
        self.erase(lba, 1)?;
        self.pins.copy_within(k + 1..self.pinned, k);
        self.pinned -= 1;
        self.release(lba, 1);
        Ok(())
    }

    /// The pins of `owner` in the domain requests work in.
    pub fn pins(&self, owner: u16) -> impl Iterator<Item = &Pin> { self.pins[..self.pinned].iter().filter(move |p| p.owner == owner && p.domain == self.domain) }

    /// Frees what no name retains, no pin holds and no lease protects: unretained blocks, other copies of a block
    /// (corrupt ones too), name versions a name no longer keeps (MC-4.5). Every retained object is walked first, every
    /// node read and checked; if one lacks a block or holds a corrupt node, nothing is freed.
    pub fn collect(&mut self) -> Result<Collected, Error> {
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        // Its sweep finds the runs again, some not in the kept index's list, where writes may then go.
        self.unkeep()?;
        for e in self.index.iter_mut() { e.flags &= !LIVE; }
        // A released domain's names and pins retain nothing (312-STO-0050): out of the tables, their records freed below.
        for k in 0..DOMAINS {
            if let Some(id) = self.domains[k].map(|d| d.id).filter(|&id| self.released(id)) { self.release_names(id); }
        }
        let current = self.domain;
        let marked = self.mark();
        self.domain = current;
        marked?;
        self.pass(true)
    }

    // Marks every block a name's kept version or a pin retains, each object walked in its own domain.
    fn mark(&mut self) -> Result<(), Error> {
        let mark = |s: &mut Self, cid: &Cid| match s.position(&cid.to_bytes(), s.domain) {
            Ok(k) => { s.index[k].flags |= LIVE; Ok(()) }
            Err(_) => Err(dag::Error::NotFound),
        };
        for i in 0..self.names {
            self.domain = self.heads[i].domain;
            for k in 0..self.heads[i].count as usize {
                let head = &self.heads[i];
                if head.removed() { break; }
                if let Some(root) = head.kept[k].root() { self.walk(&root, mark)?; }
            }
        }
        for i in 0..self.pinned {
            self.domain = self.pins[i].domain;
            let root = self.pins[i].root();
            self.walk(&root, mark)?;
        }
        Ok(())
    }

    /// Stores `data` as a block of type `codec` and returns its CID, once the device has flushed it. A node must decode
    /// first; a block already held is not written again, and its lease starts again. Without room a collection runs.
    pub fn put(&mut self, codec: Codec, data: &[u8]) -> Result<Cid, Error> {
        if data.len() > BLOCK_MAX { return Err(Error::TooLarge); }
        if !typed(codec, data) { return Err(Error::Invalid); }
        self.retaining()?;
        let cid = Cid::of(codec, data);
        if let Ok(i) = self.position(&cid.to_bytes(), self.domain) { self.index[i].lease = self.now; return Ok(cid); }
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        let n = record_sectors(data.len()) as u64;
        if self.count == self.limit() { self.collect()?; }
        if self.count == self.limit() { return Err(Error::Full); }
        let lba = self.room(n)?;
        let record = &mut self.buffer[FRAME..FRAME + HEADER + data.len()];
        record[..HEADER].copy_from_slice(&header(&cid, data.len()));
        record[HEADER..].copy_from_slice(data);
        // The sectors are taken even if the write fails: they may hold part of it now, and are not written again.
        self.claim(lba, n);
        self.write_sealed(lba, HEADER + data.len(), self.domain)?;
        self.insert(cid.to_bytes(), self.domain, lba, data.len());
        Ok(cid)
    }

    /// Copies the block named by `cid` into `out` and returns its length, only if its bytes match the CID. A corrupt
    /// block leaves the index, so a put of the same bytes stores them again.
    pub fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, Error> {
        let at = self.position(&cid.to_bytes(), self.domain).map_err(|_| Error::NotFound)?;
        let Entry { lba, len, .. } = self.index[at];
        let (lba, len) = (lba as u64, len as usize);
        if out.len() < len { return Err(Error::TooLarge); }
        if !self.verify(lba, cid, len)? { self.remove(at); return Err(Error::Corrupt); }
        out[..len].copy_from_slice(&self.buffer[HEADER..HEADER + len]);
        Ok(len)
    }

    /// Whether the block `cid` names reads back whole, checked as `get` checks it and copied nowhere; one that does not
    /// leaves the index as with `get`, so a put of the same bytes stores it again (309-STO-0040: a repair).
    pub fn check_block(&mut self, cid: &Cid) -> Result<bool, Error> {
        let at = self.position(&cid.to_bytes(), self.domain).map_err(|_| Error::NotFound)?;
        let Entry { lba, len, .. } = self.index[at];
        if self.verify(lba as u64, cid, len as usize)? { return Ok(true); }
        self.remove(at);
        Ok(false)
    }

    pub fn stats(&self) -> Stats {
        Stats {
            blocks: self.count as u32, bytes: self.bytes, used: self.end, sectors: self.dev.sectors(),
            corrupt: self.corrupt, damaged: self.damaged, capacity: self.limit() as u32, names: self.names as u32,
            free: self.holes[..self.runs].iter().map(|h| h.len).sum(), pins: self.pinned as u32,
        }
    }

    /// Makes a domain for `owner` (a badge), its key random and kept in a record sealed under the volume key; returns
    /// its number. Without a random source none is made: a key derived from anything kept could not be destroyed.
    pub fn domain_create(&mut self, owner: u16) -> Result<u16, Error> { self.domain_create_limited(owner, 0) }

    /// Makes a domain as `domain_create` does, whose names and pins retain at most `limit_kib` KiB together, each root
    /// counted once, beside the owner's quota (312-STO-0046, MC-4.11); 0 sets no limit of its own. The limit is kept in
    /// the domain's key record and does not change while the domain lives.
    pub fn domain_create_limited(&mut self, owner: u16, limit_kib: u32) -> Result<u16, Error> {
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        let slot = self.domains.iter().position(Option::is_none).ok_or(Error::Full)?;
        // Above any domain a term record named, so a term left on the medium never meets a new domain (312-STO-0050).
        let id = self.domains().map(|d| d.id).max().unwrap_or(VOLUME).max(self.term_floor) + 1;
        if id >= RECOVERY { return Err(Error::Full); }
        let mut key = [0u8; 32];
        if !self.crypto.random(&mut key) { return Err(Error::NoRandom); }
        let lba = self.room(1)?;
        self.claim(lba, 1);
        let written = self.write_record(lba, &key_record(id, KEY_LIVE, owner, limit_kib, &key), KEYS);
        let keys = Keys::new(&key);
        key.fill(0);
        written?;
        self.domains[slot] = Some(Domain::new(id, owner, limit_kib as u64 * 1024, keys, lba));
        Ok(id)
    }

    /// Forgets `owner`'s domain `id` (MC-4.8): a tombstone first, then its key record erased and its key wiped. Its
    /// names, pins and blocks leave the store at once; its records never open again, and the next collection frees
    /// them. Copies a client already read are outside this.
    pub fn domain_forget(&mut self, id: u16, owner: u16) -> Result<(), Error> {
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        let k = self.slot_of(id).filter(|&k| self.domains[k].is_some_and(|d| !d.forgotten)).ok_or(Error::NotFound)?;
        if self.domains[k].is_some_and(|d| d.owner != owner) { return Err(Error::Rights); }
        let lba = self.room(1)?;
        self.claim(lba, 1);
        self.write_record(lba, &key_record(id, KEY_GONE, owner, 0, &[0; 32]), KEYS)?;
        // Forgotten from here whatever follows: a mount that finds the tombstone erases the key record too.
        let d = self.domains[k].as_mut().unwrap();
        (d.forgotten, d.tomb_at, d.keys) = (true, lba, Keys::NONE);
        let key_at = core::mem::take(&mut d.key_at);
        let term_at = core::mem::take(&mut d.term_at);
        self.drop_domain(id);
        if self.domain == id { self.domain = VOLUME; }
        if key_at != 0 { self.erase(key_at, 1)?; self.release(key_at, 1); }
        if term_at != 0 { self.erase(term_at, 1)?; self.release(term_at, 1); }
        Ok(())
    }

    /// Sets `owner`'s domain `id`'s term (seconds since 1970 UTC, 0 none) and mode (312-STO-0050): a term record with the
    /// next counter written first, then the one before erased, so a cut leaves one of the two and a mount takes the
    /// latest. Either way at any time: a mode or a term set again applies from the next calendar time heard.
    pub fn domain_set_term(&mut self, id: u16, owner: u16, until: u64, mode: TermMode) -> Result<(), Error> {
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        let k = self.slot_of(id).filter(|&k| self.domains[k].is_some_and(|d| !d.forgotten)).ok_or(Error::NotFound)?;
        let d = self.domains[k].unwrap();
        if d.owner != owner { return Err(Error::Rights); }
        let n = d.term_n.wrapping_add(1);
        let lba = self.room(1)?;
        self.claim(lba, 1);
        self.write_record(lba, &term_record(id, mode, n, until), KEYS)?;
        let d = self.domains[k].as_mut().unwrap();
        let before = core::mem::replace(&mut d.term_at, lba);
        (d.until, d.mode, d.term_n) = (until, mode, n);
        if before != 0 { self.erase(before, 1)?; self.release(before, 1); }
        Ok(())
    }

    /// `owner`'s domain `id`'s term, mode, and whether it has passed by the calendar time last heard (312-STO-0050).
    pub fn domain_term(&self, id: u16, owner: u16) -> Result<Term, Error> {
        let d = self.domains().find(|d| d.id == id && !d.forgotten).ok_or(Error::NotFound)?;
        if d.owner != owner { return Err(Error::Rights); }
        Ok(Term { until: d.until, mode: d.mode, clock: self.calendar.is_some(), passed: self.passed(d) })
    }

    /// The calendar time heard from the clock (seconds since 1970 UTC), or none: without it no term acts (312-STO-0050).
    pub fn set_calendar(&mut self, now: Option<u64>) { self.calendar = now; }

    // Whether a live domain's term has passed by the calendar time last heard; never without one.
    fn passed(&self, d: &Domain) -> bool { !d.forgotten && d.until != 0 && self.calendar.is_some_and(|now| now >= d.until) }

    // Whether domain `id` is released: past its term in mode release. Its names and pins retain nothing, and writes
    // through it are refused; reading goes on until a collection frees its records.
    fn released(&self, id: u16) -> bool {
        id != VOLUME && self.slot_of(id).and_then(|k| self.domains[k]).is_some_and(|d| d.mode == TermMode::Release && self.passed(&d))
    }

    // Refused in a released domain: what would retain more (312-STO-0050).
    fn retaining(&self) -> Result<(), Error> { if self.released(self.domain) { Err(Error::ReadOnly) } else { Ok(()) } }

    /// Forgets the next domain past its term in mode forget, as `domain_forget` does (312-STO-0050); its number, or none.
    /// The caller revokes its clients, and calls again until none is left.
    pub fn expire(&mut self) -> Result<Option<u16>, Error> {
        let Some(d) = self.domains().find(|d| d.mode == TermMode::Forget && self.passed(d)).copied() else { return Ok(None) };
        self.domain_forget(d.id, d.owner)?;
        Ok(Some(d.id))
    }

    /// The domains past their term in mode report or release, for their owners to be told (312-STO-0050).
    pub fn past_terms(&self) -> impl Iterator<Item = &Domain> + '_ { self.domains().filter(move |d| d.mode != TermMode::Forget && self.passed(d)) }

    // Takes a released domain's names and pins out of the store's tables; its blocks stay while a lease holds them.
    fn release_names(&mut self, id: u16) {
        let mut k = 0;
        while k < self.names { if self.heads[k].domain == id { self.heads.copy_within(k + 1..self.names, k); self.names -= 1; } else { k += 1; } }
        let mut k = 0;
        while k < self.pinned { if self.pins[k].domain == id { self.pins.copy_within(k + 1..self.pinned, k); self.pinned -= 1; } else { k += 1; } }
    }

    // Takes a forgotten domain's names, pins and blocks out of the store's tables.
    fn drop_domain(&mut self, id: u16) {
        self.release_names(id);
        // A removal shifts later entries back, so the same slot is looked at again.
        let mut i = 0;
        while i < self.index.len() { if self.index[i].used() && self.index[i].domain == id { self.remove(i); } else { i += 1; } }
    }

    /// The domain requests work in.
    pub fn domain(&self) -> u16 { self.domain }

    /// Works in domain `id` for the requests that follow (VOLUME: the volume's own); `NotFound` for one not live.
    pub fn set_domain(&mut self, id: u16) -> Result<(), Error> {
        if id == KEYS || self.keys_for(id).is_none() { return Err(Error::NotFound); }
        self.domain = id;
        Ok(())
    }

    /// The domains the store keeps, live and forgotten (a forgotten one until a collection has freed its records).
    pub fn domains(&self) -> impl Iterator<Item = &Domain> { self.domains.iter().flatten() }

    /// Makes a recovery key for a volume key kept off the medium (308-STO-0028), the first of two steps: 16 random
    /// bytes, under which a new recovery record keeps the volume key, written and flushed; returns the key. Nothing is
    /// erased: the older keys open the medium until the owner types the new one back (`recovery_keep`). `Invalid` for
    /// a key in the clear and `NoRandom` without a random source, nothing written.
        pub fn recovery_new(&mut self) -> Result<[u8; 16], Error> {
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        let (id, volume) = self.kept.ok_or(Error::Invalid)?;
        let mut recovery = [0u8; 16];
        if !self.crypto.random(&mut recovery) { return Err(Error::NoRandom); }
        let lba = self.room(1)?;
        self.claim(lba, 1);
        self.buffer[FRAME..FRAME + RECOVERY_RECORD].copy_from_slice(&recovery_record(&volume));
        self.write_under(lba, RECOVERY_RECORD, RECOVERY, &Keys::recovery(&recovery, &id))?;
        if self.remembered < RECOVERIES { self.recoveries[self.remembered] = lba; self.remembered += 1; }
        self.recovered += 1;
        Ok(recovery)
    }

    /// The second step (308-STO-0028): the owner types the key `recovery_new` showed back, and every recovery record
    /// it does not open is erased; returns how many. `Key` if it opens none, nothing erased: so the owner never holds
    /// only a key that no longer opens the medium.
        pub fn recovery_keep(&mut self, recovery: &[u8; 16]) -> Result<usize, Error> {
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        let (id, volume) = self.kept.ok_or(Error::Invalid)?;
        let keep = (Keys::recovery(recovery, &id), volume);
        let mut from = FIRST;
        loop {
            let Some(lba) = self.next_recovery(from)? else { return Err(Error::Key) };
            if self.recovery_opens(lba, &keep)? { break; }
            from = lba + 1;
        }
        self.erase_recoveries(Some(&keep))
    }

    /// Erases every recovery record, as forgetting a domain erases its key record, and returns how many: no recovery
    /// key opens the medium after it (308-STO-0028).
        pub fn recovery_forget(&mut self) -> Result<usize, Error> {
        if !self.dev.writable() { return Err(Error::ReadOnly); }
        self.erase_recoveries(None)
    }

    /// The recovery records on the medium: those the mount met and this mount wrote, less those it erased.
        pub fn recovery(&self) -> usize { self.recovered }

    // Erases every recovery record but those that `keep`'s keys open to its volume key (none: every one); returns how
    // many.
    fn erase_recoveries(&mut self, keep: Option<&(Keys, [u8; 32])>) -> Result<usize, Error> {
        let (mut erased, mut from) = (0, FIRST);
        while let Some(lba) = self.next_recovery(from)? {
            from = lba + 1;
            if let Some(keep) = keep { if self.recovery_opens(lba, keep)? { continue; } }
            self.erase(lba, 1)?;
            if let Some(k) = self.recoveries[..self.remembered].iter().position(|&p| p == lba) {
                self.recoveries.copy_within(k + 1..self.remembered, k);
                self.remembered -= 1;
            }
            self.recovered -= 1;
            self.release(lba, 1);
            erased += 1;
        }
        Ok(erased)
    }

    // The first recovery record from sector `from` on: among those remembered while every one is, else by a scan.
    fn next_recovery(&mut self, from: u64) -> Result<Option<u64>, Error> {
        if self.recovered == self.remembered { return Ok(self.recoveries[..self.remembered].iter().copied().filter(|&p| p >= from).min()); }
        find_recovery(&mut self.dev, self.buffer, from)
    }

    // Whether the recovery record at `lba` opens under `keys` to `volume`, this store's volume key.
    fn recovery_opens(&mut self, lba: u64, (keys, volume): &(Keys, [u8; 32])) -> Result<bool, Error> {
        if !self.dev.read(lba, &mut self.buffer[..SECTOR]) { return Err(Error::Device); }
        let opens = open_frame(self.crypto, Some(*keys), &mut self.buffer[..SECTOR], lba, 1, RECOVERY)
            && parse_recovery(&self.buffer[..SECTOR]) == Some(*volume);
        // The volume key does not stay in the buffer.
        self.buffer[..SECTOR].fill(0);
        Ok(opens)
    }

    /// Reads and checks the records from where the scrub stopped (309-STO-0025), about `budget` sectors of them, as a
    /// mount does: each opened under its domain's key, a block's bytes matched to its CID, any other record's digest
    /// checked; a forgotten domain's records and the recovery records are not opened. Nothing is written. `found` hears
    /// of each record that does not open or is not whole: its sector, and the block the index holds there. The pass
    /// that reaches the medium's end returns what it found, and the next call starts another.
    pub fn scrub(&mut self, budget: u64, found: &mut dyn FnMut(u64, Option<Cid>)) -> Result<Option<Scrubbed>, Error> {
        self.dev.forget();
        let sectors = self.dev.sectors();
        if self.scrub_at == 0 { (self.scrub_at, self.scrubbing) = (FIRST, Scrubbed::default()); }
        let mut read = 0;
        while read < budget && self.scrub_at < sectors {
            let lba = self.scrub_at;
            let window = (sectors - lba).min(RECORD_SECTORS as u64) as usize;
            if !self.dev.read(lba, &mut self.buffer[..window * SECTOR]) { return Err(Error::Device); }
            let mut next = lba + window as u64;
            for at in 0..window {
                let here = lba + at as u64;
                let sector = &self.buffer[at * SECTOR..(at + 1) * SECTOR];
                if let Some(n) = parse_frame(sector).filter(|&n| here + n as u64 <= sectors) {
                    let domain = u16::from_le_bytes([sector[10], sector[11]]);
                    let (whole, covers) = self.check(here, n as u64, domain)?;
                    self.scrubbing.records += 1;
                    if !whole {
                        self.scrubbing.corrupt += 1;
                        let block = self.index.iter().find(|e| e.used() && e.lba as u64 == here).and_then(|e| Cid::from_bytes(&e.key).ok());
                        found(here, block);
                    }
                    next = here + covers;
                    break;
                }
                if !zeros(sector) { self.scrubbing.damaged += 1; }
            }
            read += next - lba;
            self.scrub_at = next;
        }
        if self.scrub_at < sectors { return Ok(None); }
        self.scrub_at = 0;
        Ok(Some(self.scrubbing))
    }

    /// Whether a scrub's pass is under way.
    pub fn scrubbing(&self) -> bool { self.scrub_at != 0 }

    /// Drops the pass under way: the next scrub starts at the medium's first record.
    pub fn restart_scrub(&mut self) { self.scrub_at = 0; }

    // Whether the record of `n` sectors at `here`, sealed in `domain`, opens and is whole; and the sectors it covers.
    fn check(&mut self, here: u64, n: u64, domain: u16) -> Result<(bool, u64), Error> {
        // A recovery record opens only under its recovery key, which the store does not hold.
        if domain == RECOVERY && n == 1 { return Ok((true, n)); }
        if domain != VOLUME && domain != KEYS {
            match self.slot_of(domain).and_then(|k| self.domains[k]) {
                // Its key is destroyed: the next collection frees it.
                Some(d) if d.forgotten => return Ok((true, n)),
                Some(_) => {}
                // No key and no tombstone, as a mount counts it.
                None => return Ok((false, n)),
            }
        }
        if !self.open(here, n as usize, domain)? { return Ok((false, n)); }
        let sector = &self.buffer[..SECTOR];
        let one = n == 1;
        if domain == KEYS { return Ok((one && parse_key(sector).is_some(), n)); }
        if let Some((cid, size)) = parse_header(sector) { return Ok((record_sectors(size) as u64 == n && self.intact(&cid, size), n)); }
        if let Some(count) = parse_txn(sector) { return Ok((sealed_sectors((1 + count) * SECTOR) as u64 == n && self.commit_entries(count).is_some(), n)); }
        // A collection stopped in the middle of freeing this; the next mount finishes it.
        if let Some(m) = parse_free(sector).filter(|&m| one && domain == VOLUME && here + m <= self.dev.sectors()) { return Ok((true, m)); }
        // A kept index's part: its seal covers it.
        if is_part(sector) { return Ok((true, n)); }
        Ok((one && (parse_name(sector).is_some() || parse_pin(sector).is_some()), n))
    }

    /// The medium itself: the copy's gate opens through it (309-STO-0041), and the tests reach their simulated media.
    pub fn device(&mut self) -> &mut D { &mut self.dev }
}

// A root as an owner's account counts it: the CID and the domain it is in.
type Root = ([u8; cid::BYTES], u16);

// The store as the blocks of `dag`, `tree` and `journal`: reads go through `get`, so every block is checked against its CID.
impl<D: Device> dag::Blocks for Store<'_, D> {
    fn put(&mut self, codec: Codec, data: &[u8]) -> Result<Cid, dag::Error> {
        Store::put(self, codec, data).map_err(|e| match e { Error::Full => dag::Error::Full, _ => dag::Error::Store })
    }
    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, dag::Error> {
        Store::get(self, cid, out).map_err(|e| match e {
            Error::NotFound => { self.unread = Some(*cid); dag::Error::NotFound }
            Error::Corrupt => { self.unread = Some(*cid); dag::Error::Corrupt }
            _ => dag::Error::Store,
        })
    }
    fn has(&mut self, cid: &Cid) -> Result<bool, dag::Error> { Ok(self.contains(cid)) }
}
