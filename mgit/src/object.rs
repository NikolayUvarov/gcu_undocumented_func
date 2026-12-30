//! Git object parsers (`commit`, `tag`, `tree`) and path-component safety checks (650-DEV-0001).
#![forbid(unsafe_code)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::sha1::{git_hash_checked, CollisionInfo, ObjectId, ObjectKind, DIGEST};

/// Mode constants in Git tree entries (octal).
pub const MODE_DIR: u32 = 0o040000;
pub const MODE_FILE: u32 = 0o100644;
pub const MODE_FILE_GROUP_WRITABLE: u32 = 0o100664;
pub const MODE_EXEC: u32 = 0o100755;
pub const MODE_SYMLINK: u32 = 0o120000;
pub const MODE_GITLINK: u32 = 0o160000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    MalformedCommit(&'static str),
    MalformedTag(&'static str),
    MalformedTree(&'static str),
    InvalidMode(u32),
    UnsafeName(String),
    InvalidFatName(String),
    DuplicateEntry(String),
    MalformedLoose,
    HashMismatch { expected: ObjectId, actual: ObjectId },
    Sha1Collision(CollisionInfo),
}

/// Parsed Git commit header fields needed for checkout and history inspection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub tree: ObjectId,
    pub parents: Vec<ObjectId>,
}

/// Parsed Git annotated tag header fields needed to peel to a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub target: ObjectId,
    pub target_kind: ObjectKind,
}

/// One entry in a Git tree object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeEntry {
    pub mode: u32,
    pub name: String,
    pub oid: ObjectId,
}

/// Parses a `commit` object's payload.
pub fn parse_commit(body: &[u8]) -> Result<Commit, Error> {
    let header_end = body.windows(2).position(|w| w == b"\n\n").map_or(body.len(), |i| i);
    let header = core::str::from_utf8(&body[..header_end]).map_err(|_| Error::MalformedCommit("non-UTF-8 commit header"))?;
    let mut tree = None;
    let mut parents = Vec::new();
    for line in header.lines() {
        if line.starts_with(' ') {
            continue;
        }
        if let Some(hex) = line.strip_prefix("tree ") {
            if tree.is_some() {
                return Err(Error::MalformedCommit("multiple tree lines"));
            }
            tree = Some(ObjectId::from_hex(hex.trim()).ok_or(Error::MalformedCommit("bad tree OID"))?);
        } else if let Some(hex) = line.strip_prefix("parent ") {
            parents.push(ObjectId::from_hex(hex.trim()).ok_or(Error::MalformedCommit("bad parent OID"))?);
        }
    }
    let tree = tree.ok_or(Error::MalformedCommit("missing tree header"))?;
    Ok(Commit { tree, parents })
}

/// Parses an annotated `tag` object's payload.
pub fn parse_tag(body: &[u8]) -> Result<Tag, Error> {
    let header_end = body.windows(2).position(|w| w == b"\n\n").map_or(body.len(), |i| i);
    let header = core::str::from_utf8(&body[..header_end]).map_err(|_| Error::MalformedTag("non-UTF-8 tag header"))?;
    let mut target = None;
    let mut target_kind = None;
    for line in header.lines() {
        if let Some(hex) = line.strip_prefix("object ") {
            target = Some(ObjectId::from_hex(hex.trim()).ok_or(Error::MalformedTag("bad object OID"))?);
        } else if let Some(kind) = line.strip_prefix("type ") {
            target_kind = Some(ObjectKind::parse(kind.trim()).ok_or(Error::MalformedTag("unknown target type"))?);
        }
    }
    Ok(Tag {
        target: target.ok_or(Error::MalformedTag("missing object header"))?,
        target_kind: target_kind.ok_or(Error::MalformedTag("missing type header"))?,
    })
}

/// Validates one single path component from a Git tree for path-traversal and FAT compatibility.
pub fn check_entry_name(name: &str) -> Result<(), Error> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.bytes().any(|b| b == b'/' || b == b'\\' || b == b':' || b < 0x20 || b == 0x7F)
    {
        return Err(Error::UnsafeName(String::from(name)));
    }
    // Prevent `.git` / `.mgit` injection (including case-folded and 8.3 short-name aliases on FAT).
    let trimmed = name.trim_end_matches(['.', ' ']);
    if trimmed.eq_ignore_ascii_case(".git")
        || trimmed.eq_ignore_ascii_case(".mgit")
        || trimmed.eq_ignore_ascii_case("git~1")
        || trimmed.eq_ignore_ascii_case("mgit~1")
    {
        return Err(Error::UnsafeName(String::from(name)));
    }
    // Match `vfs_server/src/fat.rs`'s `valid_name` rules so FAT never rejects or mangles an accepted entry.
    if name.ends_with('.')
        || name.ends_with(' ')
        || name.encode_utf16().count() > 255
        || name.chars().any(|c| "\"*/:<>?\\|".contains(c))
    {
        return Err(Error::InvalidFatName(String::from(name)));
    }
    Ok(())
}

fn same_fat_name(a: &str, b: &str) -> bool {
    (a.len() == b.len() && a.eq_ignore_ascii_case(b))
        || a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase))
}

/// Parses a binary Git `tree` object into validated entries.
pub fn parse_tree(body: &[u8]) -> Result<Vec<TreeEntry>, Error> {
    let mut entries: Vec<TreeEntry> = Vec::new();
    let mut at = 0;
    while at < body.len() {
        let space_rel = body[at..].iter().position(|&b| b == b' ').ok_or(Error::MalformedTree("missing mode space"))?;
        let mode_bytes = &body[at..at + space_rel];
        if mode_bytes.is_empty() || mode_bytes.len() > 7 {
            return Err(Error::MalformedTree("bad mode length"));
        }
        let mut mode: u32 = 0;
        for &b in mode_bytes {
            if !(b'0'..=b'7').contains(&b) {
                return Err(Error::MalformedTree("non-octal mode"));
            }
            mode = (mode << 3) | u32::from(b - b'0');
        }
        if !matches!(mode, MODE_DIR | MODE_FILE | MODE_FILE_GROUP_WRITABLE | MODE_EXEC | MODE_SYMLINK | MODE_GITLINK) {
            return Err(Error::InvalidMode(mode));
        }
        let name_start = at + space_rel + 1;
        let nul_rel = body[name_start..].iter().position(|&b| b == 0).ok_or(Error::MalformedTree("missing name NUL"))?;
        let name_bytes = &body[name_start..name_start + nul_rel];
        let name = core::str::from_utf8(name_bytes).map_err(|_| Error::MalformedTree("non-UTF-8 entry name"))?;
        check_entry_name(name)?;
        if entries.iter().any(|existing| same_fat_name(&existing.name, name)) {
            return Err(Error::DuplicateEntry(String::from(name)));
        }
        let oid_start = name_start + nul_rel + 1;
        let oid_end = oid_start.checked_add(DIGEST).ok_or(Error::MalformedTree("truncated entry OID"))?;
        if oid_end > body.len() {
            return Err(Error::MalformedTree("truncated entry OID"));
        }
        let oid = ObjectId::from_bytes(&body[oid_start..oid_end]).ok_or(Error::MalformedTree("truncated entry OID"))?;
        entries.push(TreeEntry { mode, name: String::from(name), oid });
        at = oid_end;
    }
    Ok(entries)
}

/// Encodes a loose object (`"<kind> <len>\0<body>"`) for local `.mgit/objects/` persistence.
pub fn encode_loose(kind: ObjectKind, body: &[u8]) -> Vec<u8> {
    let header = format!("{} {}\0", kind.as_str(), body.len());
    let mut out = Vec::with_capacity(header.len() + body.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(body);
    out
}

/// Decodes and SHA-1-verifies a stored loose object against `expected`.
pub fn decode_loose(raw: &[u8], expected: ObjectId) -> Result<(ObjectKind, &[u8]), Error> {
    let nul = raw.iter().position(|&b| b == 0).ok_or(Error::MalformedLoose)?;
    let header = core::str::from_utf8(&raw[..nul]).map_err(|_| Error::MalformedLoose)?;
    let (kind_str, len_str) = header.split_once(' ').ok_or(Error::MalformedLoose)?;
    let kind = ObjectKind::parse(kind_str).ok_or(Error::MalformedLoose)?;
    let len: usize = len_str.parse().map_err(|_| Error::MalformedLoose)?;
    let body = &raw[nul + 1..];
    if body.len() != len {
        return Err(Error::MalformedLoose);
    }
    let actual = git_hash_checked(kind, body).map_err(Error::Sha1Collision)?;
    if actual != expected {
        return Err(Error::HashMismatch { expected, actual });
    }
    Ok((kind, body))
}
