//! Working-tree status and diff collector against `.mgit/` loose & pack object stores (`650-DEV-0014`).
//! Enforces path confinement, reserved metadata exclusion, and the 1 MiB patch bound locally (`MC-3.1`, `MC-11.5`).
#![forbid(unsafe_code)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::crypto::{git_hash, ObjectId, ObjectKind, sha256_bytes};
use crate::store::{
    decode_loose_any, loose_object_path, parse_commit_tree, parse_tree_entries, unpack_packfile, StoredObject,
};

pub const MAX_PATCH_BYTES: usize = 1024 * 1024;
pub const MAX_CHANGES: usize = 256;
pub const MAX_PATH_LEN: usize = 240;
pub const MAX_TREE_DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FsEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

/// Abstract directory-confined filesystem interface so `mbuild` is host-tested identically to MIND Core VFS.
pub trait WorktreeFs {
    type Error: core::fmt::Debug;

    fn read_file(&self, rel_path: &str) -> Result<Vec<u8>, Self::Error>;
    fn list_dir(&self, rel_dir: &str) -> Result<Vec<FsEntry>, Self::Error>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Added {
        new_oid: ObjectId,
        sha256: [u8; 32],
        new_bytes: Vec<u8>,
    },
    Modified {
        mode: u32,
        old_oid: ObjectId,
        new_oid: ObjectId,
        sha256: [u8; 32],
        old_bytes: Option<Vec<u8>>,
        new_bytes: Vec<u8>,
    },
    Deleted {
        mode: u32,
        old_oid: ObjectId,
        old_bytes: Option<Vec<u8>>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeChange {
    pub path: String,
    pub kind: ChangeKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeStatus {
    pub base_commit: ObjectId,
    pub tracked_count: usize,
    pub added_count: usize,
    pub modified_count: usize,
    pub deleted_count: usize,
    pub total_patch_bytes: usize,
    pub changes: Vec<WorktreeChange>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorktreeError {
    NotARepository,
    CorruptMetadata(String),
    InvalidPath(String),
    PatchTooLarge { bytes: usize, limit: usize },
    TooManyChanges { count: usize, limit: usize },
    Fs(String),
}

impl core::fmt::Display for WorktreeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotARepository => f.write_str("NOT AN mgit WORKTREE (.mgit/HEAD NOT FOUND)"),
            Self::CorruptMetadata(why) => write!(f, "CORRUPT .mgit METADATA: {why}"),
            Self::InvalidPath(why) => write!(f, "REFUSED PATH: {why} (MC-11.5)"),
            Self::PatchTooLarge { bytes, limit } => {
                write!(f, "PATCH SIZE ({bytes} BYTES) EXCEEDS {limit} BYTES (1 MIB LIMIT, MC-11.5)")
            }
            Self::TooManyChanges { count, limit } => {
                write!(f, "CHANGE COUNT ({count}) EXCEEDS LIMIT OF {limit} FILES (MC-11.5)")
            }
            Self::Fs(why) => write!(f, "FILESYSTEM READ FAILED: {why}"),
        }
    }
}

/// Validates a relative path in the working tree or `.mgit/index` (`MC-11.5`).
pub fn validate_rel_path(path: &str) -> Result<(), String> {
    if path.is_empty() || path.len() > MAX_PATH_LEN {
        return Err(format!("path length {} out of 1..={MAX_PATH_LEN}", path.len()));
    }
    if path.starts_with('/') || path.ends_with('/') {
        return Err(format!("'{path}' has leading or trailing '/'"));
    }
    if path.bytes().any(|b| !(0x20..=0x7e).contains(&b) || b"\\:*?\"<>|".contains(&b)) {
        return Err(format!("'{path}' contains control or forbidden characters"));
    }
    let mut depth = 0usize;
    for seg in path.split('/') {
        depth += 1;
        if depth > MAX_TREE_DEPTH {
            return Err(format!("'{path}' exceeds {MAX_TREE_DEPTH} directory levels"));
        }
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(format!("'{path}' contains traversal segment '{seg}'"));
        }
        if seg.starts_with(' ') || seg.ends_with(' ') || seg.ends_with('.') {
            return Err(format!("'{path}' segment '{seg}' has invalid space/dot boundary"));
        }
        let trimmed = seg.trim_end_matches(['.', ' ']);
        if trimmed.eq_ignore_ascii_case(".git")
            || trimmed.eq_ignore_ascii_case(".mgit")
            || trimmed.eq_ignore_ascii_case("git~1")
            || trimmed.eq_ignore_ascii_case("mgit~1")
        {
            return Err(format!("'{path}' targets reserved Git metadata segment '{seg}'"));
        }
    }
    Ok(())
}

struct ObjectLookup<'a, F: WorktreeFs> {
    fs: &'a F,
    packed: BTreeMap<ObjectId, StoredObject>,
}

impl<'a, F: WorktreeFs> ObjectLookup<'a, F> {
    fn open(fs: &'a F) -> Result<Self, WorktreeError> {
        let mut packed = BTreeMap::new();
        if let Ok(entries) = fs.list_dir(".mgit/objects/pack") {
            let mut names: Vec<String> = entries
                .into_iter()
                .filter(|e| !e.is_dir && e.name.ends_with(".pack"))
                .map(|e| e.name)
                .collect();
            names.sort();
            for name in names {
                let rel = format!(".mgit/objects/pack/{name}");
                let raw = fs
                    .read_file(&rel)
                    .map_err(|e| WorktreeError::CorruptMetadata(format!("{rel}: {e:?}")))?;
                let map = unpack_packfile(&raw)
                    .map_err(|why| WorktreeError::CorruptMetadata(format!("{rel}: {why}")))?;
                for (oid, obj) in map {
                    packed.insert(oid, obj);
                }
            }
        }
        Ok(Self { fs, packed })
    }

    fn get(&self, oid: ObjectId) -> Option<StoredObject> {
        if let Some(obj) = self.packed.get(&oid) {
            return Some(obj.clone());
        }
        let rel = loose_object_path(oid);
        let raw = self.fs.read_file(&rel).ok()?;
        decode_loose_any(&raw, oid)
    }

    fn get_blob(&self, oid: ObjectId) -> Option<Vec<u8>> {
        let obj = self.get(oid)?;
        (obj.kind == ObjectKind::Blob).then_some(obj.data)
    }
}

fn load_baseline_index<F: WorktreeFs>(
    fs: &F,
    objects: &ObjectLookup<'_, F>,
    head: ObjectId,
) -> Result<BTreeMap<String, (u32, ObjectId)>, WorktreeError> {
    if let Ok(idx_bytes) = fs.read_file(".mgit/index") {
        let idx_str = core::str::from_utf8(&idx_bytes)
            .map_err(|_| WorktreeError::CorruptMetadata("non-UTF-8 .mgit/index".into()))?;
        let mut tracked = BTreeMap::new();
        for line in idx_str.lines().filter(|l| !l.is_empty()) {
            let mut parts = line.splitn(3, ' ');
            let mode_s = parts
                .next()
                .ok_or_else(|| WorktreeError::CorruptMetadata("short .mgit/index line".into()))?;
            let oid_s = parts
                .next()
                .ok_or_else(|| WorktreeError::CorruptMetadata("short .mgit/index line".into()))?;
            let path_s = parts
                .next()
                .ok_or_else(|| WorktreeError::CorruptMetadata("short .mgit/index line".into()))?;
            let mode = u32::from_str_radix(mode_s, 8)
                .map_err(|_| WorktreeError::CorruptMetadata("bad octal mode in .mgit/index".into()))?;
            let oid = ObjectId::from_hex(oid_s)
                .ok_or_else(|| WorktreeError::CorruptMetadata("bad OID in .mgit/index".into()))?;
            validate_rel_path(path_s).map_err(WorktreeError::InvalidPath)?;
            tracked.insert(String::from(path_s), (mode, oid));
        }
        return Ok(tracked);
    }

    // Fallback when `.mgit/index` is absent: reconstruct tracked files from `HEAD` commit & tree objects in `.mgit/objects/`.
    let commit = objects
        .get(head)
        .ok_or_else(|| WorktreeError::CorruptMetadata(format!("missing HEAD commit {head} and no .mgit/index")))?;
    if commit.kind != ObjectKind::Commit {
        return Err(WorktreeError::CorruptMetadata("HEAD is not a commit object".into()));
    }
    let root_tree = parse_commit_tree(&commit.data)
        .ok_or_else(|| WorktreeError::CorruptMetadata("malformed HEAD commit header".into()))?;

    let mut tracked = BTreeMap::new();
    let mut stack = alloc::vec![(root_tree, String::new(), 0usize)];
    while let Some((tree_oid, prefix, depth)) = stack.pop() {
        if depth > MAX_TREE_DEPTH {
            return Err(WorktreeError::InvalidPath("tree depth exceeds 32".into()));
        }
        let tree_obj = objects
            .get(tree_oid)
            .ok_or_else(|| WorktreeError::CorruptMetadata(format!("missing tree object {tree_oid}")))?;
        if tree_obj.kind != ObjectKind::Tree {
            return Err(WorktreeError::CorruptMetadata(format!("{tree_oid} is not a tree")));
        }
        let entries = parse_tree_entries(&tree_obj.data)
            .ok_or_else(|| WorktreeError::CorruptMetadata(format!("malformed tree {tree_oid}")))?;
        for (mode, name, oid) in entries {
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            validate_rel_path(&rel).map_err(WorktreeError::InvalidPath)?;
            if mode == 0o040000 {
                stack.push((oid, rel, depth + 1));
            } else if matches!(mode, 0o100644 | 0o100664 | 0o100755) {
                tracked.insert(rel, (mode, oid));
            }
        }
    }
    Ok(tracked)
}

fn scan_working_files<F: WorktreeFs>(fs: &F) -> Result<BTreeSet<String>, WorktreeError> {
    let mut found = BTreeSet::new();
    let mut stack = alloc::vec![(String::new(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > MAX_TREE_DEPTH {
            return Err(WorktreeError::InvalidPath(format!("working tree directory '{dir}' exceeds depth 32")));
        }
        let entries = fs
            .list_dir(&dir)
            .map_err(|e| WorktreeError::Fs(format!("list '{}': {e:?}", dir)))?;
        for entry in entries {
            if entry.name == "." || entry.name == ".." {
                continue;
            }
            let trimmed = entry.name.trim_end_matches(['.', ' ']);
            if dir.is_empty()
                && (trimmed.eq_ignore_ascii_case(".mgit")
                    || trimmed.eq_ignore_ascii_case("mgit~1")
                    || trimmed.eq_ignore_ascii_case(".git")
                    || trimmed.eq_ignore_ascii_case("git~1"))
            {
                continue;
            }
            let rel = if dir.is_empty() {
                entry.name
            } else {
                format!("{dir}/{}", entry.name)
            };
            validate_rel_path(&rel).map_err(WorktreeError::InvalidPath)?;
            if entry.is_dir {
                stack.push((rel, depth + 1));
            } else {
                if entry.size > MAX_PATCH_BYTES as u64 && found.len() > MAX_CHANGES {
                    // Tracked unchanged files may be larger than 1 MiB; size bound is enforced on actual modified/added files below.
                }
                found.insert(rel);
            }
        }
    }
    Ok(found)
}

/// Inspects an `mgit` working tree and computes all `Added`, `Modified`, and `Deleted` file changes against `.mgit/`.
pub fn inspect_worktree<F: WorktreeFs>(fs: &F) -> Result<WorktreeStatus, WorktreeError> {
    let head_bytes = fs.read_file(".mgit/HEAD").map_err(|_| WorktreeError::NotARepository)?;
    let head_str = core::str::from_utf8(&head_bytes)
        .map_err(|_| WorktreeError::CorruptMetadata("non-UTF-8 .mgit/HEAD".into()))?;
    let base_commit = ObjectId::from_hex(head_str.trim())
        .ok_or_else(|| WorktreeError::CorruptMetadata("bad 40-hex commit OID in .mgit/HEAD".into()))?;

    let objects = ObjectLookup::open(fs)?;
    let tracked = load_baseline_index(fs, &objects, base_commit)?;
    let tracked_count = tracked.len();
    let disk_files = scan_working_files(fs)?;

    // Build case-insensitive map of disk files so FAT case-folding matches tracked index entries accurately.
    let mut disk_by_lower: BTreeMap<String, String> = BTreeMap::new();
    for p in &disk_files {
        disk_by_lower.insert(p.to_ascii_lowercase(), p.clone());
    }

    let mut matched_disk_lower = BTreeSet::new();
    let mut changes = Vec::new();
    let mut added_count = 0usize;
    let mut modified_count = 0usize;
    let mut deleted_count = 0usize;
    let mut total_patch_bytes = 0usize;

    for (tracked_path, &(mode, old_oid)) in &tracked {
        let lower = tracked_path.to_ascii_lowercase();
        if let Some(actual_disk_path) = disk_by_lower.get(&lower) {
            matched_disk_lower.insert(lower);
            let bytes = fs
                .read_file(actual_disk_path)
                .map_err(|e| WorktreeError::Fs(format!("read '{}': {e:?}", actual_disk_path)))?;
            let new_oid = git_hash(ObjectKind::Blob, &bytes);
            if new_oid != old_oid {
                let next_total = total_patch_bytes.saturating_add(bytes.len());
                if next_total > MAX_PATCH_BYTES {
                    return Err(WorktreeError::PatchTooLarge {
                        bytes: next_total,
                        limit: MAX_PATCH_BYTES,
                    });
                }
                total_patch_bytes = next_total;
                modified_count += 1;
                let sha256 = sha256_bytes(&bytes);
                let old_bytes = objects.get_blob(old_oid);
                changes.push(WorktreeChange {
                    path: tracked_path.clone(),
                    kind: ChangeKind::Modified {
                        mode,
                        old_oid,
                        new_oid,
                        sha256,
                        old_bytes,
                        new_bytes: bytes,
                    },
                });
            }
        } else {
            deleted_count += 1;
            let old_bytes = objects.get_blob(old_oid);
            changes.push(WorktreeChange {
                path: tracked_path.clone(),
                kind: ChangeKind::Deleted {
                    mode,
                    old_oid,
                    old_bytes,
                },
            });
        }
    }

    for disk_path in &disk_files {
        let lower = disk_path.to_ascii_lowercase();
        if matched_disk_lower.contains(&lower) {
            continue;
        }
        let bytes = fs
            .read_file(disk_path)
            .map_err(|e| WorktreeError::Fs(format!("read '{}': {e:?}", disk_path)))?;
        let next_total = total_patch_bytes.saturating_add(bytes.len());
        if next_total > MAX_PATCH_BYTES {
            return Err(WorktreeError::PatchTooLarge {
                bytes: next_total,
                limit: MAX_PATCH_BYTES,
            });
        }
        total_patch_bytes = next_total;
        added_count += 1;
        let new_oid = git_hash(ObjectKind::Blob, &bytes);
        let sha256 = sha256_bytes(&bytes);
        changes.push(WorktreeChange {
            path: disk_path.clone(),
            kind: ChangeKind::Added {
                new_oid,
                sha256,
                new_bytes: bytes,
            },
        });
    }

    if changes.len() > MAX_CHANGES {
        return Err(WorktreeError::TooManyChanges {
            count: changes.len(),
            limit: MAX_CHANGES,
        });
    }
    changes.sort_by(|a, b| a.path.cmp(&b.path));

    Ok(WorktreeStatus {
        base_commit,
        tracked_count,
        added_count,
        modified_count,
        deleted_count,
        total_patch_bytes,
        changes,
    })
}
