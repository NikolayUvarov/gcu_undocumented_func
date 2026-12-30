//! Offline `.mgit/objects/` reader for `mbuild` (`650-DEV-0014`):
//! supports `mgit` uncompressed loose objects, standard Git zlib-compressed loose objects,
//! and Git Packfile v2 (`.mgit/objects/pack/*.pack`) with `OFS_DELTA` and `REF_DELTA` resolution.
#![forbid(unsafe_code)]

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::crypto::{git_hash, ObjectId, ObjectKind, Sha1, SHA1_LEN};

const MAX_OBJECT_BYTES: usize = 8 * 1024 * 1024;
const MAX_PACK_OBJECTS: usize = 8192;
const MAX_DELTA_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredObject {
    pub kind: ObjectKind,
    pub data: Vec<u8>,
}

/// Decodes either an `mgit` uncompressed loose object (`"<kind> <len>\0<body>"`) or a zlib-compressed Git loose object,
/// verifying its SHA-1 matches `expected`.
pub fn decode_loose_any(raw: &[u8], expected: ObjectId) -> Option<StoredObject> {
    if let Some(obj) = decode_raw_loose(raw, expected) {
        return Some(obj);
    }
    let (inflated, consumed) = zlib_decompress_bounded(raw, MAX_OBJECT_BYTES + 64)?;
    if consumed != raw.len() {
        return None;
    }
    decode_raw_loose(&inflated, expected)
}

fn decode_raw_loose(raw: &[u8], expected: ObjectId) -> Option<StoredObject> {
    let nul = raw.iter().position(|&b| b == 0)?;
    if nul > 48 {
        return None;
    }
    let header = core::str::from_utf8(&raw[..nul]).ok()?;
    let (kind_str, len_str) = header.split_once(' ')?;
    let kind = ObjectKind::parse(kind_str)?;
    let len: usize = len_str.parse().ok()?;
    let body = &raw[nul + 1..];
    if body.len() != len {
        return None;
    }
    if git_hash(kind, body) != expected {
        return None;
    }
    Some(StoredObject {
        kind,
        data: Vec::from(body),
    })
}

struct SliceInput<'a> {
    data: &'a [u8],
    pos: usize,
}

impl crate::inflate::Input for SliceInput<'_> {
    fn byte(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }
}

/// Decompresses one RFC 1950 zlib stream (`CMF` + `FLG` + DEFLATE + 4-byte big-endian Adler-32) and returns `(data, total_consumed)`.
pub fn zlib_decompress_bounded(stream: &[u8], max_out: usize) -> Option<(Vec<u8>, usize)> {
    let mut input = SliceInput { data: stream, pos: 0 };
    let mut out = Vec::new();
    let mut exceeded = false;
    let whole = crate::inflate::zlib_from(&mut input, &mut |piece| {
        if out.len() + piece.len() > max_out {
            exceeded = true;
            return false;
        }
        out.extend_from_slice(piece);
        true
    })
    .ok()?;
    if !whole || exceeded {
        return None;
    }
    Some((out, input.pos))
}

/// Unpacks a Git Packfile v2 (`PACK`, version 2, objects + `OFS_DELTA`/`REF_DELTA` + 20-byte SHA-1 trailer).
pub fn unpack_packfile(pack: &[u8]) -> Result<BTreeMap<ObjectId, StoredObject>, &'static str> {
    if pack.len() < 32 || &pack[..4] != b"PACK" {
        return Err("MALFORMED PACK HEADER");
    }
    let ver = u32::from_be_bytes([pack[4], pack[5], pack[6], pack[7]]);
    if ver != 2 {
        return Err("UNSUPPORTED PACK VERSION");
    }
    let count = u32::from_be_bytes([pack[8], pack[9], pack[10], pack[11]]) as usize;
    if count > MAX_PACK_OBJECTS {
        return Err("PACK OBJECT COUNT EXCEEDS LIMIT");
    }
    let body_end = pack.len() - SHA1_LEN;
    let mut sha = Sha1::new();
    sha.update(&pack[..body_end]);
    if sha.finish() != pack[body_end..] {
        return Err("PACK TRAILER SHA-1 MISMATCH");
    }

    enum RawEntry {
        Base(usize, ObjectKind, Vec<u8>),
        OfsDelta(usize, usize, Vec<u8>),
        RefDelta(usize, ObjectId, Vec<u8>),
    }

    let mut entries = Vec::with_capacity(count);
    let mut at = 12usize;
    for _ in 0..count {
        if at >= body_end {
            return Err("TRUNCATED PACK STREAM");
        }
        let entry_offset = at;
        let first = pack[at];
        at += 1;
        let obj_type = (first >> 4) & 0x07;
        let mut expected_size = (first & 0x0f) as usize;
        let mut shift = 4usize;
        let mut cont = (first & 0x80) != 0;
        while cont {
            if at >= body_end || shift >= 60 {
                return Err("MALFORMED PACK ENTRY HEADER");
            }
            let b = pack[at];
            at += 1;
            expected_size |= ((b & 0x7f) as usize) << shift;
            shift += 7;
            cont = (b & 0x80) != 0;
        }
        if expected_size > MAX_OBJECT_BYTES {
            return Err("PACK ENTRY EXCEEDS OBJECT BOUND");
        }

        match obj_type {
            1..=4 => {
                let kind = match obj_type {
                    1 => ObjectKind::Commit,
                    2 => ObjectKind::Tree,
                    3 => ObjectKind::Blob,
                    _ => ObjectKind::Tag,
                };
                let (data, used) = zlib_decompress_bounded(&pack[at..body_end], expected_size).ok_or("BAD PACK ZLIB")?;
                if data.len() != expected_size {
                    return Err("PACK BASE SIZE MISMATCH");
                }
                at += used;
                entries.push(RawEntry::Base(entry_offset, kind, data));
            }
            6 => {
                if at >= body_end {
                    return Err("TRUNCATED OFS_DELTA");
                }
                let mut b = pack[at];
                at += 1;
                let mut neg_off = (b & 0x7f) as usize;
                while (b & 0x80) != 0 {
                    if at >= body_end {
                        return Err("TRUNCATED OFS_DELTA");
                    }
                    b = pack[at];
                    at += 1;
                    neg_off = ((neg_off + 1) << 7) | ((b & 0x7f) as usize);
                }
                if neg_off == 0 || neg_off > entry_offset {
                    return Err("INVALID OFS_DELTA OFFSET");
                }
                let (delta, used) = zlib_decompress_bounded(&pack[at..body_end], expected_size).ok_or("BAD DELTA ZLIB")?;
                if delta.len() != expected_size {
                    return Err("OFS_DELTA SIZE MISMATCH");
                }
                at += used;
                entries.push(RawEntry::OfsDelta(entry_offset, entry_offset - neg_off, delta));
            }
            7 => {
                if at + SHA1_LEN > body_end {
                    return Err("TRUNCATED REF_DELTA");
                }
                let mut oid_bytes = [0u8; SHA1_LEN];
                oid_bytes.copy_from_slice(&pack[at..at + SHA1_LEN]);
                at += SHA1_LEN;
                let (delta, used) = zlib_decompress_bounded(&pack[at..body_end], expected_size).ok_or("BAD DELTA ZLIB")?;
                if delta.len() != expected_size {
                    return Err("REF_DELTA SIZE MISMATCH");
                }
                at += used;
                entries.push(RawEntry::RefDelta(entry_offset, ObjectId(oid_bytes), delta));
            }
            _ => return Err("UNKNOWN PACK ENTRY TYPE"),
        }
    }
    if at != body_end {
        return Err("TRAILING BYTES IN PACK");
    }

    let mut by_oid: BTreeMap<ObjectId, StoredObject> = BTreeMap::new();
    let mut by_offset: BTreeMap<usize, ObjectId> = BTreeMap::new();
    let mut pending: Vec<RawEntry> = Vec::new();

    for e in entries {
        match e {
            RawEntry::Base(off, kind, data) => {
                let oid = git_hash(kind, &data);
                by_offset.insert(off, oid);
                by_oid.insert(oid, StoredObject { kind, data });
            }
            other => pending.push(other),
        }
    }

    for _ in 0..MAX_DELTA_DEPTH {
        if pending.is_empty() {
            break;
        }
        let mut next_pending = Vec::new();
        let mut progressed = false;
        for e in pending {
            match e {
                RawEntry::OfsDelta(off, base_off, delta) => {
                    if let Some(&base_oid) = by_offset.get(&base_off) {
                        let base = by_oid.get(&base_oid).ok_or("MISSING OFS BASE")?;
                        let data = apply_git_delta(&base.data, &delta)?;
                        let kind = base.kind;
                        let oid = git_hash(kind, &data);
                        by_offset.insert(off, oid);
                        by_oid.insert(oid, StoredObject { kind, data });
                        progressed = true;
                    } else {
                        next_pending.push(RawEntry::OfsDelta(off, base_off, delta));
                    }
                }
                RawEntry::RefDelta(off, base_oid, delta) => {
                    if let Some(base) = by_oid.get(&base_oid) {
                        let data = apply_git_delta(&base.data, &delta)?;
                        let kind = base.kind;
                        let oid = git_hash(kind, &data);
                        by_offset.insert(off, oid);
                        by_oid.insert(oid, StoredObject { kind, data });
                        progressed = true;
                    } else {
                        next_pending.push(RawEntry::RefDelta(off, base_oid, delta));
                    }
                }
                RawEntry::Base(..) => unreachable!(),
            }
        }
        pending = next_pending;
        if !progressed && !pending.is_empty() {
            return Err("UNRESOLVED DELTA CHAIN IN PACK");
        }
    }
    if !pending.is_empty() {
        return Err("DELTA DEPTH EXCEEDED IN PACK");
    }
    Ok(by_oid)
}

fn read_delta_varint(delta: &[u8], pos: &mut usize) -> Result<usize, &'static str> {
    let mut val = 0usize;
    let mut shift = 0usize;
    loop {
        let b = *delta.get(*pos).ok_or("TRUNCATED DELTA VARINT")?;
        *pos += 1;
        if shift >= 60 {
            return Err("DELTA VARINT OVERFLOW");
        }
        val |= ((b & 0x7f) as usize) << shift;
        if (b & 0x80) == 0 {
            return Ok(val);
        }
        shift += 7;
    }
}

fn apply_git_delta(base: &[u8], delta: &[u8]) -> Result<Vec<u8>, &'static str> {
    let mut pos = 0usize;
    let src_len = read_delta_varint(delta, &mut pos)?;
    if src_len != base.len() {
        return Err("DELTA SOURCE LENGTH MISMATCH");
    }
    let dst_len = read_delta_varint(delta, &mut pos)?;
    if dst_len > MAX_OBJECT_BYTES {
        return Err("DELTA RESULT EXCEEDS OBJECT BOUND");
    }
    let mut out = Vec::with_capacity(dst_len);
    while pos < delta.len() {
        let cmd = delta[pos];
        pos += 1;
        if (cmd & 0x80) != 0 {
            let mut cp_off = 0usize;
            let mut cp_size = 0usize;
            for bit in 0..4 {
                if (cmd & (1 << bit)) != 0 {
                    let b = *delta.get(pos).ok_or("TRUNCATED DELTA COPY")? as usize;
                    pos += 1;
                    cp_off |= b << (bit * 8);
                }
            }
            for bit in 0..3 {
                if (cmd & (1 << (4 + bit))) != 0 {
                    let b = *delta.get(pos).ok_or("TRUNCATED DELTA COPY")? as usize;
                    pos += 1;
                    cp_size |= b << (bit * 8);
                }
            }
            if cp_size == 0 {
                cp_size = 0x10000;
            }
            let slice = base
                .get(cp_off..cp_off.checked_add(cp_size).ok_or("DELTA OVERFLOW")?)
                .ok_or("DELTA COPY OUT OF BOUNDS")?;
            if out.len() + slice.len() > dst_len {
                return Err("DELTA OUTPUT OVERFLOW");
            }
            out.extend_from_slice(slice);
        } else if cmd > 0 {
            let take = cmd as usize;
            let slice = delta.get(pos..pos + take).ok_or("TRUNCATED DELTA INSERT")?;
            pos += take;
            if out.len() + take > dst_len {
                return Err("DELTA OUTPUT OVERFLOW");
            }
            out.extend_from_slice(slice);
        } else {
            return Err("RESERVED ZERO DELTA OPCODE");
        }
    }
    if out.len() != dst_len {
        return Err("DELTA RESULT LENGTH MISMATCH");
    }
    Ok(out)
}

/// Parses a Git commit object's `tree <40-hex>` header.
pub fn parse_commit_tree(body: &[u8]) -> Option<ObjectId> {
    let end = body.windows(2).position(|w| w == b"\n\n").unwrap_or(body.len());
    let hdr = core::str::from_utf8(&body[..end]).ok()?;
    for line in hdr.lines() {
        if let Some(hex) = line.strip_prefix("tree ") {
            return ObjectId::from_hex(hex.trim());
        }
    }
    None
}

/// Parses a binary Git `tree` object into `(mode, name, oid)` entries.
pub fn parse_tree_entries(body: &[u8]) -> Option<Vec<(u32, String, ObjectId)>> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < body.len() {
        let sp = body[at..].iter().position(|&b| b == b' ')?;
        let mode_str = core::str::from_utf8(&body[at..at + sp]).ok()?;
        let mode = u32::from_str_radix(mode_str, 8).ok()?;
        let name_start = at + sp + 1;
        let nul = body[name_start..].iter().position(|&b| b == 0)?;
        let name = core::str::from_utf8(&body[name_start..name_start + nul]).ok()?;
        let oid_start = name_start + nul + 1;
        let oid_bytes = body.get(oid_start..oid_start + SHA1_LEN)?;
        let mut arr = [0u8; SHA1_LEN];
        arr.copy_from_slice(oid_bytes);
        out.push((mode, String::from(name), ObjectId(arr)));
        at = oid_start + SHA1_LEN;
    }
    Some(out)
}

pub fn loose_object_path(oid: ObjectId) -> String {
    let hex = oid.to_hex();
    format!(".mgit/objects/{}/{}", &hex[..2], &hex[2..])
}
