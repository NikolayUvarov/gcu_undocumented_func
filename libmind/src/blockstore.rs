//! Rights of block store clients (issues 300-STO-0004, 302-STO-0001, 303-STO-0001..0004, 304-STO-0007, 300-STO-0018; Appendix B.6, MC-4.3, MC-4.7, MC-4.11): init
//! mints each client's capability with a badge, and `blockstore` decides every request by it. No system calls:
//! tests/blockstore_host.rs. Badges from `FIRST_DOMAIN_CLIENT` up are the clients `blockstore` mints for memory domains
//! (308-STO-0023), each with the rights of the client that asked for it. A store's recovery key in the form its owner
//! writes down and types back, and the right to make, keep, forget and use one (308-STO-0028). A name's copy on a second
//! medium is retention, as a publication is (309-STO-0040); listing the copy's names is reading, and bringing one back
//! into the store is a publication (309-STO-0041). Bits 4 to 7 of a badge name its owner apart from its rights, so the
//! updater's pins are its own (351-STO-0006).
use crate::sha256;

/// May read blocks and names (`get`, `has`, `resolve`, `history`, `snapshot`, `names`). Knowing a CID grants nothing: reading needs this right (MC-4.7).
pub const BADGE_GET: u16 = 1;
/// May store blocks (`put`) and start a collection (`collect`); storing is kept apart from reading (MC-4.11).
pub const BADGE_PUT: u16 = 2;
/// May retain objects: make names point at new roots or remove them (`publish`, `unpublish`, `commit`, MC-4.3: an
/// authorized publication) and pin or unpin objects (MC-4.11). Resolving a name or reading its history is reading.
pub const BADGE_PUBLISH: u16 = 4;
/// May make, keep and forget recovery keys of the volume key, and open a medium with one (`recovery-new`,
/// `recovery-keep`, `recovery-forget`, `recover`, blockstore.wit 2.4): a right of its own, as a recovery key opens the
/// whole medium on any machine (308-STO-0028). And may empty a store of another layout (`renew`, 2.11, 310-STO-0068).
pub const BADGE_RECOVER: u16 = 8;
/// The first badge of a domain's client; below it, the badges `init` and the shell give.
pub const FIRST_DOMAIN_CLIENT: u16 = 0x100;
/// The bits of a badge below FIRST_DOMAIN_CLIENT that name its owner and grant nothing: the store takes the whole badge
/// as the owner of the names, pins and account a client makes, so two clients of the same rights and another owner keep
/// theirs apart, and neither ends the other's pins (351-STO-0006). Rights are the bits below.
pub const OWNER_BITS: u16 = 0xf0;
/// The updater's owner: the running and the last-known-good releases it pins, which no client of another owner ends
/// (351-STO-0006, MC-9.3). `init` gives it with get, put and publish.
pub const OWNER_UPDATER: u16 = 0x10;

/// A request to the store, as its rights see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation { Put, Get, Has, Stat, Publish, Resolve, Collect, Unpublish, History, Pin, Unpin, Pins, Usage, Commit, Snapshot, Names, DomainCreate, DomainClient, DomainForget, Domains, Scrub, Scrubbed,
    RecoveryNew, RecoveryKeep, RecoveryForget, Recoveries, Recover, Copy, CopyStat, CopyNames, Rebuild, Renew }

/// Whether a client whose capability carries `badge` may make `operation`; bits of later rights are ignored.
pub fn allowed(badge: u16, operation: Operation) -> bool {
    match operation {
        // A collection frees only what nothing retains, as a put that finds no room does. A whole scrub on request reads
        // the medium on the caller's behalf, as a collection does (309-STO-0025).
        Operation::Put | Operation::Collect | Operation::Scrub => badge & BADGE_PUT != 0,
        // The copy's names are names: knowing one grants nothing (309-STO-0041).
        Operation::Get | Operation::Has | Operation::Resolve | Operation::History | Operation::Snapshot | Operation::Names
            | Operation::CopyNames => badge & BADGE_GET != 0,
        // Names and pins retain objects: retention is its own right, apart from reading and storing (MC-4.11).
        // Making and forgetting a memory domain is retention too (308-STO-0023), and so is a name's copy on a second
        // medium (309-STO-0040), and a name brought back from it, which publishes it (309-STO-0041).
        Operation::Publish | Operation::Unpublish | Operation::Commit | Operation::Pin | Operation::Unpin
            | Operation::DomainCreate | Operation::DomainForget | Operation::Copy | Operation::Rebuild => badge & BADGE_PUBLISH != 0,
        // A domain's client carries the rights of the client that asked for it.
        Operation::Stat | Operation::Pins | Operation::Usage | Operation::DomainClient | Operation::Domains | Operation::Scrubbed
            | Operation::CopyStat => badge & (BADGE_GET | BADGE_PUT | BADGE_PUBLISH) != 0,
        // A recovery key opens the medium anywhere: only its own right makes, keeps, forgets or uses one (308-STO-0028).
        Operation::RecoveryNew | Operation::RecoveryKeep | Operation::RecoveryForget | Operation::Recover
            // Emptying a store of another layout destroys all it holds (310-STO-0068).
            | Operation::Renew => badge & BADGE_RECOVER != 0,
        // How many there are is any client's, and the recovering one's.
        Operation::Recoveries => badge & (BADGE_GET | BADGE_PUT | BADGE_PUBLISH | BADGE_RECOVER) != 0,
    }
}

/// The rights a domain's client gets through `domain-client-with` (blockstore.wit 2.8, 312-STO-0049): those of `wanted`
/// the caller holds too, of get, put and publish; none in common, or a bit of `wanted` that is no such right, gives none.
pub fn narrowed(held: u16, wanted: u16) -> Option<u16> {
    const DOMAIN_RIGHTS: u16 = BADGE_GET | BADGE_PUT | BADGE_PUBLISH;
    if wanted & !DOMAIN_RIGHTS != 0 { return None; }
    let rights = held & wanted;
    (rights != 0).then_some(rights)
}

/// A durability class (its number in idl/blockstore.wit's `durability`) as the log and the tools write it (307-STO-0019).
pub fn class(durability: u8) -> &'static str { ["VOLATILE", "FLUSHED", "COPIED", "WRITTEN"].get(durability as usize).copied().unwrap_or("?") }

/// Bytes of a store's recovery key (308-STO-0028).
pub const RECOVERY_KEY: usize = 16;
/// Bytes of its text form: 32 characters of Crockford's base32 in 8 groups of 4, joined by `-`.
pub const RECOVERY_TEXT: usize = 39;
// Crockford's base32: the digits and the letters but I, L, O and U.
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Why a typed recovery key is not one: a mistake in typing it, told apart from a key that opens nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typo {
    /// A character no recovery key has (`U` among them).
    Character,
    /// Not 32 characters, the `-` and spaces aside.
    Length,
    /// The last 4 bytes are not the first 4 of the key's SHA-256.
    Check,
}

/// A recovery key as its owner writes it down: its 16 bytes and the first 4 of their SHA-256, in Crockford's base32.
pub fn recovery_text(key: &[u8; RECOVERY_KEY]) -> [u8; RECOVERY_TEXT] {
    let mut bytes = [0u8; RECOVERY_KEY + 4];
    bytes[..RECOVERY_KEY].copy_from_slice(key);
    bytes[RECOVERY_KEY..].copy_from_slice(&sha256::digest(key)[..4]);
    let mut text = [b'-'; RECOVERY_TEXT];
    for k in 0..32 {
        // The 5 bits from bit 5k on, the most significant first.
        let bit = 5 * k;
        let pair = (bytes[bit / 8] as u16) << 8 | bytes.get(bit / 8 + 1).copied().unwrap_or(0) as u16;
        text[k + k / 4] = CROCKFORD[(pair >> (11 - bit % 8)) as usize & 31];
    }
    text
}

/// The recovery key a typed text gives: case, `-` and spaces aside, `I` and `L` read as 1 and `O` as 0.
pub fn recovery_parse(text: &[u8]) -> Result<[u8; RECOVERY_KEY], Typo> {
    let mut bytes = [0u8; RECOVERY_KEY + 4];
    let mut k = 0;
    for &c in text {
        let symbol = match c.to_ascii_uppercase() {
            b'-' | b' ' => continue,
            b'I' | b'L' => 1,
            b'O' => 0,
            c => CROCKFORD.iter().position(|&s| s == c).ok_or(Typo::Character)? as u16,
        };
        if k == 32 { return Err(Typo::Length); }
        let bit = 5 * k;
        let pair = symbol << (11 - bit % 8);
        bytes[bit / 8] |= (pair >> 8) as u8;
        if let Some(b) = bytes.get_mut(bit / 8 + 1) { *b |= pair as u8; }
        k += 1;
    }
    if k != 32 { return Err(Typo::Length); }
    let key: [u8; RECOVERY_KEY] = bytes[..RECOVERY_KEY].try_into().unwrap();
    if bytes[RECOVERY_KEY..] != sha256::digest(&key)[..4] { return Err(Typo::Check); }
    Ok(key)
}
