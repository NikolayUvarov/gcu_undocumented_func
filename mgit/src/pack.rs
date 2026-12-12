//! Git Packfile v2 parser, streaming zlib decompression via `libmind::inflate` and bounded delta reconstruction
//! (`OBJ_OFS_DELTA` and `OBJ_REF_DELTA`) (650-DEV-0001).
#![forbid(unsafe_code)]

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;
use crate::inflate::{self, Input};
use crate::sha1::{self, git_hash_checked, CollisionInfo, ObjectId, ObjectKind, DIGEST};

/// Default safety bounds so an untrusted packfile cannot exhaust memory or stack.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_objects: usize,
    pub max_object_bytes: usize,
    pub max_total_bytes: usize,
    pub max_delta_depth: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_objects: 65_536,
            max_object_bytes: 16 << 20,
            max_total_bytes: 48 << 20,
            max_delta_depth: 64,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Truncated,
    BadMagic,
    UnsupportedVersion(u32),
    TooManyObjects { count: u32, max: usize },
    TrailerChecksum,
    BadObjectType(u8),
    VarintOverflow,
    ObjectTooLarge { size: usize, max: usize },
    TotalTooLarge { total: usize, max: usize },
    BadOfsOffset,
    MissingOfsBase(usize),
    MissingRefBase(ObjectId),
    BadZlibHeader,
    ZlibChecksum,
    ZlibCorrupt(&'static str),
    SizeMismatch { expected: usize, actual: usize },
    TrailingBytes(usize),
    DeltaTruncated,
    DeltaSourceSize { expected: usize, actual: usize },
    DeltaOutOfBounds,
    DeltaReservedOpcode,
    DeltaResultSize { expected: usize, actual: usize },
    DeltaDepthExceeded(usize),
    DeltaCycle,
    Sha1Collision(CollisionInfo),
}

/// One resolved Git object extracted from a packfile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedObject {
    pub kind: ObjectKind,
    pub data: Vec<u8>,
}

/// Unpacked and SHA-1-indexed object store produced from a packfile.
#[derive(Default)]
pub struct PackStore {
    objects: BTreeMap<ObjectId, ResolvedObject>,
}

impl PackStore {
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    pub fn get(&self, oid: &ObjectId) -> Option<&ResolvedObject> {
        self.objects.get(oid)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&ObjectId, &ResolvedObject)> {
        self.objects.iter()
    }
}

enum RawKind {
    Base(ObjectKind),
    OfsDelta { base_idx: usize },
    RefDelta { base_oid: ObjectId },
}

struct RawEntry {
    kind: RawKind,
    payload: Vec<u8>,
    resolved: Option<(ObjectKind, ObjectId, usize)>, // (kind, oid, chain_depth)
}

struct SliceInput<'a> {
    slice: &'a [u8],
    pos: usize,
}

impl Input for SliceInput<'_> {
    fn byte(&mut self) -> Option<u8> {
        let &b = self.slice.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }
}

/// Parses, verifies and resolves a Git Packfile v2 buffer.
/// `external` supplies previously fetched base objects (for thin/incremental fetch packs), if any.
pub fn unpack(
    pack: &[u8],
    limits: &Limits,
    external: &dyn Fn(ObjectId) -> Option<(ObjectKind, Vec<u8>)>,
) -> Result<PackStore, Error> {
    if pack.len() < 12 + DIGEST {
        return Err(Error::Truncated);
    }
    if &pack[..4] != b"PACK" {
        return Err(Error::BadMagic);
    }
    let version = u32::from_be_bytes([pack[4], pack[5], pack[6], pack[7]]);
    if version != 2 {
        return Err(Error::UnsupportedVersion(version));
    }
    let count_u32 = u32::from_be_bytes([pack[8], pack[9], pack[10], pack[11]]);
    if (count_u32 as usize) > limits.max_objects {
        return Err(Error::TooManyObjects { count: count_u32, max: limits.max_objects });
    }
    let body_end = pack.len() - DIGEST;
    let computed_trailer = sha1::digest_checked(&pack[..body_end]).map_err(Error::Sha1Collision)?;
    if computed_trailer != pack[body_end..] {
        return Err(Error::TrailerChecksum);
    }

    let count = count_u32 as usize;
    let mut entries: Vec<RawEntry> = Vec::with_capacity(count);
    let mut offset_to_idx: Vec<(usize, usize)> = Vec::with_capacity(count);
    let mut cursor = 12usize;
    let mut total_bytes = 0usize;

    for idx in 0..count {
        let entry_offset = cursor;
        let b0 = *pack.get(cursor).ok_or(Error::Truncated)?;
        cursor += 1;
        let raw_type = (b0 >> 4) & 0x07;
        let mut expected_size = usize::from(b0 & 0x0F);
        let mut shift = 4u32;
        let mut prev = b0;
        while prev & 0x80 != 0 {
            if shift >= (usize::BITS - 7) {
                return Err(Error::VarintOverflow);
            }
            let b = *pack.get(cursor).ok_or(Error::Truncated)?;
            cursor += 1;
            expected_size |= usize::from(b & 0x7F) << shift;
            shift += 7;
            prev = b;
        }
        if expected_size > limits.max_object_bytes {
            return Err(Error::ObjectTooLarge { size: expected_size, max: limits.max_object_bytes });
        }

        let kind = match raw_type {
            1 => RawKind::Base(ObjectKind::Commit),
            2 => RawKind::Base(ObjectKind::Tree),
            3 => RawKind::Base(ObjectKind::Blob),
            4 => RawKind::Base(ObjectKind::Tag),
            6 => {
                // Big-endian base-128 negative offset with +1 continuation bias.
                let mut b = *pack.get(cursor).ok_or(Error::Truncated)?;
                cursor += 1;
                let mut neg = usize::from(b & 0x7F);
                while b & 0x80 != 0 {
                    b = *pack.get(cursor).ok_or(Error::Truncated)?;
                    cursor += 1;
                    neg = neg
                        .checked_add(1)
                        .and_then(|v| v.checked_shl(7))
                        .ok_or(Error::VarintOverflow)?
                        | usize::from(b & 0x7F);
                }
                if neg == 0 || neg > entry_offset.saturating_sub(12) {
                    return Err(Error::BadOfsOffset);
                }
                let base_offset = entry_offset - neg;
                let pos = offset_to_idx
                    .binary_search_by_key(&base_offset, |&(off, _)| off)
                    .map_err(|_| Error::MissingOfsBase(base_offset))?;
                RawKind::OfsDelta { base_idx: offset_to_idx[pos].1 }
            }
            7 => {
                let end = cursor.checked_add(DIGEST).ok_or(Error::Truncated)?;
                if end > body_end {
                    return Err(Error::Truncated);
                }
                let base_oid = ObjectId::from_bytes(&pack[cursor..end]).ok_or(Error::Truncated)?;
                cursor = end;
                RawKind::RefDelta { base_oid }
            }
            other => return Err(Error::BadObjectType(other)),
        };

        total_bytes = total_bytes
            .checked_add(expected_size)
            .filter(|&t| t <= limits.max_total_bytes)
            .ok_or(Error::TotalTooLarge { total: total_bytes.saturating_add(expected_size), max: limits.max_total_bytes })?;

        let mut input = SliceInput { slice: &pack[cursor..body_end], pos: 0 };
        let mut out = Vec::with_capacity(expected_size);
        let mut overflow = false;
        let whole = inflate::zlib_from(&mut input, &mut |piece| {
            if out.len() + piece.len() > expected_size {
                overflow = true;
                return false;
            }
            out.extend_from_slice(piece);
            true
        })
        .map_err(|msg| match msg {
            "not a zlib stream" => Error::BadZlibHeader,
            "the checksum does not match" | "the checksum is missing" => Error::ZlibChecksum,
            other => Error::ZlibCorrupt(other),
        })?;

        if overflow || !whole || out.len() != expected_size {
            return Err(Error::SizeMismatch { expected: expected_size, actual: out.len() });
        }
        cursor += input.pos;
        offset_to_idx.push((entry_offset, idx));
        entries.push(RawEntry { kind, payload: out, resolved: None });
    }

    if cursor != body_end {
        return Err(Error::TrailingBytes(body_end - cursor));
    }

    // Iterative, stack-free resolution of base objects, OFS_DELTA and REF_DELTA chains.
    let mut oid_to_idx: BTreeMap<ObjectId, usize> = BTreeMap::new();
    let mut resolved_count = 0usize;

    // Pass 1: resolve all base objects and backward-pointing OFS_DELTA entries whose bases are already resolved.
    for idx in 0..count {
        let maybe_step = match entries[idx].kind {
            RawKind::Base(obj_kind) => {
                let oid = git_hash_checked(obj_kind, &entries[idx].payload).map_err(Error::Sha1Collision)?;
                Some((obj_kind, oid, 0usize, None))
            }
            RawKind::OfsDelta { base_idx } => {
                if let Some((base_kind, _, base_depth)) = entries[base_idx].resolved {
                    let depth = base_depth + 1;
                    if depth > limits.max_delta_depth {
                        return Err(Error::DeltaDepthExceeded(depth));
                    }
                    let reconstructed = apply_delta(&entries[base_idx].payload, &entries[idx].payload, limits.max_object_bytes)?;
                    total_bytes = total_bytes
                        .checked_add(reconstructed.len())
                        .filter(|&t| t <= limits.max_total_bytes)
                        .ok_or(Error::TotalTooLarge {
                            total: total_bytes.saturating_add(reconstructed.len()),
                            max: limits.max_total_bytes,
                        })?;
                    let oid = git_hash_checked(base_kind, &reconstructed).map_err(Error::Sha1Collision)?;
                    Some((base_kind, oid, depth, Some(reconstructed)))
                } else {
                    None
                }
            }
            RawKind::RefDelta { .. } => None,
        };
        if let Some((obj_kind, oid, depth, new_payload)) = maybe_step {
            if let Some(buf) = new_payload {
                entries[idx].payload = buf;
            }
            entries[idx].resolved = Some((obj_kind, oid, depth));
            oid_to_idx.entry(oid).or_insert(idx);
            resolved_count += 1;
        }
    }

    // Pass 2: iteratively resolve remaining REF_DELTA and dependent OFS_DELTA chains up to `max_delta_depth` rounds.
    let mut external_cache: BTreeMap<ObjectId, (ObjectKind, Vec<u8>)> = BTreeMap::new();
    while resolved_count < count {
        let mut progressed = false;
        for idx in 0..count {
            if entries[idx].resolved.is_some() {
                continue;
            }
            let resolved_step = match entries[idx].kind {
                RawKind::Base(_) => unreachable!(),
                RawKind::OfsDelta { base_idx } => {
                    if let Some((base_kind, _, base_depth)) = entries[base_idx].resolved {
                        let depth = base_depth + 1;
                        if depth > limits.max_delta_depth {
                            return Err(Error::DeltaDepthExceeded(depth));
                        }
                        let reconstructed = apply_delta(&entries[base_idx].payload, &entries[idx].payload, limits.max_object_bytes)?;
                        Some((base_kind, depth, reconstructed))
                    } else {
                        None
                    }
                }
                RawKind::RefDelta { base_oid } => {
                    if let Some(&base_idx) = oid_to_idx.get(&base_oid) {
                        if base_idx == idx {
                            return Err(Error::DeltaCycle);
                        }
                        let (base_kind, _, base_depth) = entries[base_idx].resolved.expect("indexed entry is resolved");
                        let depth = base_depth + 1;
                        if depth > limits.max_delta_depth {
                            return Err(Error::DeltaDepthExceeded(depth));
                        }
                        let reconstructed = apply_delta(&entries[base_idx].payload, &entries[idx].payload, limits.max_object_bytes)?;
                        Some((base_kind, depth, reconstructed))
                    } else {
                        if !external_cache.contains_key(&base_oid) {
                            if let Some(ext) = external(base_oid) {
                                external_cache.insert(base_oid, ext);
                            }
                        }
                        if let Some((base_kind, base_data)) = external_cache.get(&base_oid) {
                            let depth = 1;
                            if depth > limits.max_delta_depth {
                                return Err(Error::DeltaDepthExceeded(depth));
                            }
                            let reconstructed = apply_delta(base_data, &entries[idx].payload, limits.max_object_bytes)?;
                            Some((*base_kind, depth, reconstructed))
                        } else {
                            None
                        }
                    }
                }
            };

            if let Some((obj_kind, depth, reconstructed)) = resolved_step {
                total_bytes = total_bytes
                    .checked_add(reconstructed.len())
                    .filter(|&t| t <= limits.max_total_bytes)
                    .ok_or(Error::TotalTooLarge {
                        total: total_bytes.saturating_add(reconstructed.len()),
                        max: limits.max_total_bytes,
                    })?;
                let oid = git_hash_checked(obj_kind, &reconstructed).map_err(Error::Sha1Collision)?;
                entries[idx].payload = reconstructed;
                entries[idx].resolved = Some((obj_kind, oid, depth));
                oid_to_idx.entry(oid).or_insert(idx);
                resolved_count += 1;
                progressed = true;
            }
        }
        if !progressed {
            // Distinguish a missing external REF_DELTA base from a cycle among unresolved deltas.
            for entry in &entries {
                if entry.resolved.is_none() {
                    if let RawKind::RefDelta { base_oid } = entry.kind {
                        // Check whether any unresolved entry could ever produce `base_oid`: if none are left or it's external,
                        // determine if all unresolved form a cycle or point to an absent base.
                        let any_other_unresolved = entries.iter().filter(|e| e.resolved.is_none()).count() > 1;
                        if !any_other_unresolved {
                            return Err(Error::MissingRefBase(base_oid));
                        }
                        return Err(Error::MissingRefBase(base_oid));
                    }
                }
            }
            return Err(Error::DeltaCycle);
        }
    }

    let mut store = PackStore { objects: BTreeMap::new() };
    for entry in entries {
        let (kind, oid, _) = entry.resolved.expect("all entries resolved");
        store.objects.entry(oid).or_insert(ResolvedObject { kind, data: entry.payload });
    }
    Ok(store)
}

fn read_le_varint(data: &[u8], pos: &mut usize) -> Result<usize, Error> {
    let mut value = 0usize;
    let mut shift = 0u32;
    loop {
        let b = *data.get(*pos).ok_or(Error::DeltaTruncated)?;
        *pos += 1;
        if shift >= (usize::BITS - 7) && (b & 0x7F) > 0 {
            return Err(Error::VarintOverflow);
        }
        value |= usize::from(b & 0x7F) << shift;
        if b & 0x80 == 0 {
            return Ok(value);
        }
        shift += 7;
        if shift >= usize::BITS {
            return Err(Error::VarintOverflow);
        }
    }
}

/// Reconstructs a target object buffer from `base` and Git binary `delta` instructions.
pub fn apply_delta(base: &[u8], delta: &[u8], max_object_bytes: usize) -> Result<Vec<u8>, Error> {
    let mut pos = 0usize;
    let source_size = read_le_varint(delta, &mut pos)?;
    if source_size != base.len() {
        return Err(Error::DeltaSourceSize { expected: source_size, actual: base.len() });
    }
    let target_size = read_le_varint(delta, &mut pos)?;
    if target_size > max_object_bytes {
        return Err(Error::ObjectTooLarge { size: target_size, max: max_object_bytes });
    }
    let mut out = vec![0u8; 0];
    out.reserve_exact(target_size);

    while pos < delta.len() {
        let cmd = delta[pos];
        pos += 1;
        if cmd & 0x80 != 0 {
            let mut cp_off = 0usize;
            if cmd & 0x01 != 0 {
                cp_off |= usize::from(*delta.get(pos).ok_or(Error::DeltaTruncated)?);
                pos += 1;
            }
            if cmd & 0x02 != 0 {
                cp_off |= usize::from(*delta.get(pos).ok_or(Error::DeltaTruncated)?) << 8;
                pos += 1;
            }
            if cmd & 0x04 != 0 {
                cp_off |= usize::from(*delta.get(pos).ok_or(Error::DeltaTruncated)?) << 16;
                pos += 1;
            }
            if cmd & 0x08 != 0 {
                cp_off |= usize::from(*delta.get(pos).ok_or(Error::DeltaTruncated)?) << 24;
                pos += 1;
            }
            let mut cp_size = 0usize;
            if cmd & 0x10 != 0 {
                cp_size |= usize::from(*delta.get(pos).ok_or(Error::DeltaTruncated)?);
                pos += 1;
            }
            if cmd & 0x20 != 0 {
                cp_size |= usize::from(*delta.get(pos).ok_or(Error::DeltaTruncated)?) << 8;
                pos += 1;
            }
            if cmd & 0x40 != 0 {
                cp_size |= usize::from(*delta.get(pos).ok_or(Error::DeltaTruncated)?) << 16;
                pos += 1;
            }
            if cp_size == 0 {
                cp_size = 0x10000;
            }
            let src_end = cp_off.checked_add(cp_size).ok_or(Error::DeltaOutOfBounds)?;
            let dst_end = out.len().checked_add(cp_size).ok_or(Error::DeltaOutOfBounds)?;
            if src_end > base.len() || dst_end > target_size {
                return Err(Error::DeltaOutOfBounds);
            }
            out.extend_from_slice(&base[cp_off..src_end]);
        } else if cmd != 0 {
            let len = usize::from(cmd);
            let src_end = pos.checked_add(len).ok_or(Error::DeltaTruncated)?;
            if src_end > delta.len() {
                return Err(Error::DeltaTruncated);
            }
            let dst_end = out.len().checked_add(len).ok_or(Error::DeltaOutOfBounds)?;
            if dst_end > target_size {
                return Err(Error::DeltaOutOfBounds);
            }
            out.extend_from_slice(&delta[pos..src_end]);
            pos = src_end;
        } else {
            return Err(Error::DeltaReservedOpcode);
        }
    }

    if out.len() != target_size {
        return Err(Error::DeltaResultSize { expected: target_size, actual: out.len() });
    }
    Ok(out)
}
