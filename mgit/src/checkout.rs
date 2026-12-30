//! Working-tree checkout, `.mgit/` metadata persistence and per-file Git blob SHA-1 verification (650-DEV-0001).
//! Operates strictly through an abstract `CheckoutFs` rooted at the target directory (backed on MIND Core by a
//! directory-scoped `vfs` capability, MC-3.1, MC-3.4).
#![forbid(unsafe_code)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::object::{
    self, decode_loose, encode_loose, parse_commit, parse_tag, parse_tree, MODE_DIR, MODE_EXEC, MODE_FILE,
    MODE_FILE_GROUP_WRITABLE, MODE_GITLINK, MODE_SYMLINK,
};
use crate::pack::PackStore;
use crate::sha1::{git_hash_checked, parse_hex_32, CollisionInfo, ObjectId, ObjectKind};

pub const MAX_TREE_DEPTH: usize = 32;
pub const MAX_TAG_DEPTH: usize = 8;

/// Abstract directory-confined filesystem interface so checkout is host-tested identically to VFS execution.
pub trait CheckoutFs {
    type Error: core::fmt::Debug;

    /// Ensures relative directory `rel_path` (and its parents below the root) exists; `""` is the root itself.
    fn mkdir(&mut self, rel_path: &str) -> Result<(), Self::Error>;
    /// Creates or overwrites relative file `rel_path` with `data`.
    fn write_file(&mut self, rel_path: &str, data: &[u8]) -> Result<(), Self::Error>;
    /// Reads all bytes of relative file `rel_path`.
    fn read_file(&mut self, rel_path: &str) -> Result<Vec<u8>, Self::Error>;
    /// Removes relative file `rel_path` if present.
    fn remove_file(&mut self, rel_path: &str) -> Result<(), Self::Error>;
    /// Flushes cached writes for this directory's volume.
    fn flush(&mut self) -> Result<(), Self::Error>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error<E> {
    Fs(E),
    Object(object::Error),
    MissingObject(ObjectId),
    ExpectedCommit { oid: ObjectId, got: ObjectKind },
    ExpectedTree { oid: ObjectId, got: ObjectKind },
    ExpectedBlob { oid: ObjectId, got: ObjectKind },
    TagDepthExceeded,
    TreeDepthExceeded(String),
    TreeCycle(ObjectId),
    UnsupportedMode { path: String, mode: u32, kind: &'static str },
    ReadBackMismatch { path: String, expected: ObjectId, actual: ObjectId },
    NotARepository,
    CorruptMetadata(&'static str),
    Sha1Collision(CollisionInfo),
}

/// Non-representable entry skipped when `--skip-unsupported` is explicitly enabled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedEntry {
    pub path: String,
    pub mode: u32,
    pub kind: &'static str,
}

/// Summary of a completed checkout and any FAT representation notices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckoutReport {
    pub commit: ObjectId,
    pub tree: ObjectId,
    pub files_written: usize,
    pub files_verified: usize,
    pub files_removed: usize,
    /// Paths with mode `100755` (written and verified, reported because FAT stores no executable bit).
    pub executables: Vec<String>,
    /// Entries skipped only when `skip_unsupported` was set (`120000` symlinks, `160000` submodules).
    pub skipped: Vec<SkippedEntry>,
}

/// Tracked file entry in `.mgit/index`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexEntry {
    pub mode: u32,
    pub oid: ObjectId,
    pub path: String,
}

/// Persisted repository metadata in `<dir>/.mgit/`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoState {
    pub head: Option<ObjectId>,
    pub url: Option<String>,
    pub tracked_ref: Option<String>,
    pub ssh_pin: Option<[u8; 32]>,
    pub shallows: Vec<ObjectId>,
    pub index: Vec<IndexEntry>,
}

fn loose_rel_path(oid: ObjectId) -> String {
    let hex = oid.to_hex();
    let s = core::str::from_utf8(&hex).unwrap_or("00");
    format!(".mgit/objects/{}/{}", &s[..2], &s[2..])
}

/// Loads a previously stored object (commit/tree/tag from `.mgit/objects/` or verified blob from the working tree).
pub fn load_local_object<F: CheckoutFs>(
    fs: &mut F,
    index: &[IndexEntry],
    oid: ObjectId,
) -> Option<(ObjectKind, Vec<u8>)> {
    if let Ok(raw) = fs.read_file(&loose_rel_path(oid)) {
        if let Ok((kind, body)) = decode_loose(&raw, oid) {
            return Some((kind, Vec::from(body)));
        }
    }
    for entry in index {
        if entry.oid == oid {
            if let Ok(bytes) = fs.read_file(&entry.path) {
                if git_hash_checked(ObjectKind::Blob, &bytes) == Ok(oid) {
                    return Some((ObjectKind::Blob, bytes));
                }
            }
        }
    }
    None
}

/// Reads `<dir>/.mgit/` metadata for `mgit fetch` or `mgit verify`.
pub fn read_repo_state<F: CheckoutFs>(fs: &mut F) -> Result<RepoState, Error<F::Error>> {
    let head_bytes = fs.read_file(".mgit/HEAD").map_err(|_| Error::NotARepository)?;
    let head_str = core::str::from_utf8(&head_bytes).map_err(|_| Error::CorruptMetadata("non-UTF-8 .mgit/HEAD"))?;
    let head = ObjectId::from_hex(head_str.trim()).ok_or(Error::CorruptMetadata("bad OID in .mgit/HEAD"))?;

    let mut url = None;
    let mut tracked_ref = None;
    let mut ssh_pin = None;
    if let Ok(cfg_bytes) = fs.read_file(".mgit/config") {
        let cfg = core::str::from_utf8(&cfg_bytes).map_err(|_| Error::CorruptMetadata("non-UTF-8 .mgit/config"))?;
        for line in cfg.lines() {
            if let Some(u) = line.strip_prefix("url ") {
                url = Some(String::from(u.trim()));
            } else if let Some(r) = line.strip_prefix("ref ") {
                tracked_ref = Some(String::from(r.trim()));
            } else if let Some(p) = line.strip_prefix("ssh-pin ") {
                ssh_pin = Some(parse_hex_32(p.trim()).ok_or(Error::CorruptMetadata("bad ssh-pin in .mgit/config"))?);
            }
        }
    }

    let mut shallows = Vec::new();
    if let Ok(sh_bytes) = fs.read_file(".mgit/shallow") {
        let sh = core::str::from_utf8(&sh_bytes).map_err(|_| Error::CorruptMetadata("non-UTF-8 .mgit/shallow"))?;
        for line in sh.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let oid = ObjectId::from_hex(line).ok_or(Error::CorruptMetadata("bad OID in .mgit/shallow"))?;
            shallows.push(oid);
        }
    }

    let mut index = Vec::new();
    if let Ok(idx_bytes) = fs.read_file(".mgit/index") {
        let idx = core::str::from_utf8(&idx_bytes).map_err(|_| Error::CorruptMetadata("non-UTF-8 .mgit/index"))?;
        for line in idx.lines().filter(|l| !l.is_empty()) {
            let mut parts = line.splitn(3, ' ');
            let mode_str = parts.next().ok_or(Error::CorruptMetadata("short .mgit/index line"))?;
            let oid_str = parts.next().ok_or(Error::CorruptMetadata("short .mgit/index line"))?;
            let path_str = parts.next().ok_or(Error::CorruptMetadata("short .mgit/index line"))?;
            let mode = u32::from_str_radix(mode_str, 8).map_err(|_| Error::CorruptMetadata("bad mode in .mgit/index"))?;
            let oid = ObjectId::from_hex(oid_str).ok_or(Error::CorruptMetadata("bad OID in .mgit/index"))?;
            for seg in path_str.split('/') {
                object::check_entry_name(seg).map_err(Error::Object)?;
            }
            index.push(IndexEntry { mode, oid, path: String::from(path_str) });
        }
    }

    Ok(RepoState { head: Some(head), url, tracked_ref, ssh_pin, shallows, index })
}

struct PlannedFile {
    path: String,
    dir: String,
    mode: u32,
    oid: ObjectId,
}

fn find_object<F: CheckoutFs>(
    store: &PackStore,
    fs: &mut F,
    existing_index: &[IndexEntry],
    oid: ObjectId,
) -> Option<(ObjectKind, Vec<u8>)> {
    if let Some(obj) = store.get(&oid) {
        return Some((obj.kind, obj.data.clone()));
    }
    load_local_object(fs, existing_index, oid)
}

/// Checks out `target_oid` (commit or annotated tag) from `store` into `fs`, verifying every checked-out file's
/// `blob <len>\0<bytes>` SHA-1 on read-back and updating `.mgit/` metadata.
pub fn checkout_commit<F: CheckoutFs>(
    fs: &mut F,
    store: &PackStore,
    target_oid: ObjectId,
    remote_url: &str,
    tracked_ref: &str,
    existing: Option<&RepoState>,
    new_shallows: &[ObjectId],
    unshallows: &[ObjectId],
    skip_unsupported: bool,
) -> Result<CheckoutReport, Error<F::Error>> {
    let existing_index: &[IndexEntry] = existing.map_or(&[], |s| s.index.as_slice());

    // 1. Peel annotated tags (up to MAX_TAG_DEPTH) to reach the target commit.
    let mut current_oid = target_oid;
    let mut commit_obj = None;
    for _ in 0..=MAX_TAG_DEPTH {
        let (kind, data) = find_object(store, fs, existing_index, current_oid).ok_or(Error::MissingObject(current_oid))?;
        match kind {
            ObjectKind::Commit => {
                commit_obj = Some((current_oid, parse_commit(&data).map_err(Error::Object)?));
                break;
            }
            ObjectKind::Tag => {
                let tag = parse_tag(&data).map_err(Error::Object)?;
                current_oid = tag.target;
            }
            other => return Err(Error::ExpectedCommit { oid: current_oid, got: other }),
        }
    }
    let (commit_oid, commit) = commit_obj.ok_or(Error::TagDepthExceeded)?;

    // 2. Pre-validate the entire tree hierarchy and blob availability before writing any working-tree file.
    let mut plan: Vec<PlannedFile> = Vec::new();
    let mut dirs_to_create: BTreeSet<String> = BTreeSet::new();
    let mut skipped: Vec<SkippedEntry> = Vec::new();
    let mut preloaded_blobs: BTreeMap<ObjectId, Vec<u8>> = BTreeMap::new();

    // Explicit work stack: (tree_oid, rel_dir, depth, ancestor_tree_oids).
    let mut stack: Vec<(ObjectId, String, usize, Vec<ObjectId>)> = Vec::new();
    stack.push((commit.tree, String::new(), 0, alloc::vec![commit.tree]));

    while let Some((tree_oid, rel_dir, depth, ancestors)) = stack.pop() {
        let (kind, tree_bytes) = find_object(store, fs, existing_index, tree_oid).ok_or(Error::MissingObject(tree_oid))?;
        if kind != ObjectKind::Tree {
            return Err(Error::ExpectedTree { oid: tree_oid, got: kind });
        }
        let entries = parse_tree(&tree_bytes).map_err(Error::Object)?;
        // Push subtrees in reverse so forward order is preserved.
        for entry in entries {
            let rel_path = if rel_dir.is_empty() {
                entry.name.clone()
            } else {
                format!("{}/{}", rel_dir, entry.name)
            };
            match entry.mode {
                MODE_DIR => {
                    let next_depth = depth + 1;
                    if next_depth > MAX_TREE_DEPTH {
                        return Err(Error::TreeDepthExceeded(rel_path));
                    }
                    if ancestors.contains(&entry.oid) {
                        return Err(Error::TreeCycle(entry.oid));
                    }
                    dirs_to_create.insert(rel_path.clone());
                    let mut next_ancestors = ancestors.clone();
                    next_ancestors.push(entry.oid);
                    stack.push((entry.oid, rel_path, next_depth, next_ancestors));
                }
                MODE_FILE | MODE_FILE_GROUP_WRITABLE | MODE_EXEC => {
                    if let Some(obj) = store.get(&entry.oid) {
                        if obj.kind != ObjectKind::Blob {
                            return Err(Error::ExpectedBlob { oid: entry.oid, got: obj.kind });
                        }
                    } else if !preloaded_blobs.contains_key(&entry.oid) {
                        let (bkind, bdata) =
                            load_local_object(fs, existing_index, entry.oid).ok_or(Error::MissingObject(entry.oid))?;
                        if bkind != ObjectKind::Blob {
                            return Err(Error::ExpectedBlob { oid: entry.oid, got: bkind });
                        }
                        preloaded_blobs.insert(entry.oid, bdata);
                    }
                    plan.push(PlannedFile { path: rel_path, dir: rel_dir.clone(), mode: entry.mode, oid: entry.oid });
                }
                MODE_SYMLINK => {
                    if skip_unsupported {
                        skipped.push(SkippedEntry { path: rel_path, mode: entry.mode, kind: "symbolic link" });
                    } else {
                        return Err(Error::UnsupportedMode { path: rel_path, mode: entry.mode, kind: "symbolic link" });
                    }
                }
                MODE_GITLINK => {
                    if skip_unsupported {
                        skipped.push(SkippedEntry { path: rel_path, mode: entry.mode, kind: "submodule gitlink" });
                    } else {
                        return Err(Error::UnsupportedMode { path: rel_path, mode: entry.mode, kind: "submodule gitlink" });
                    }
                }
                other => return Err(Error::Object(object::Error::InvalidMode(other))),
            }
        }
    }

    plan.sort_by(|a, b| a.path.cmp(&b.path));

    // 3. Remove tracked files from a previous commit that are no longer in the new tree (or replaced by directories).
    let planned_paths: BTreeSet<&str> = plan.iter().map(|p| p.path.as_str()).collect();
    let mut files_removed = 0usize;
    for old in existing_index {
        if !planned_paths.contains(old.path.as_str()) {
            fs.remove_file(&old.path).map_err(Error::Fs)?;
            files_removed += 1;
        }
    }

    // 4. Create directories, write files and read-back verify every file's Git blob SHA-1.
    fs.mkdir("").map_err(Error::Fs)?;
    for dir in &dirs_to_create {
        fs.mkdir(dir).map_err(Error::Fs)?;
    }

    let mut files_written = 0usize;
    let mut files_verified = 0usize;
    let mut executables = Vec::new();
    let mut new_index = Vec::with_capacity(plan.len());

    let existing_by_path: BTreeMap<&str, ObjectId> = existing_index.iter().map(|e| (e.path.as_str(), e.oid)).collect();

    for item in &plan {
        if !item.dir.is_empty() && !dirs_to_create.contains(&item.dir) {
            fs.mkdir(&item.dir).map_err(Error::Fs)?;
            dirs_to_create.insert(item.dir.clone());
        }

        let mut already_valid = false;
        if existing_by_path.get(item.path.as_str()) == Some(&item.oid) {
            if let Ok(current_bytes) = fs.read_file(&item.path) {
                if git_hash_checked(ObjectKind::Blob, &current_bytes).map_err(Error::Sha1Collision)? == item.oid {
                    already_valid = true;
                }
            }
        }

        if !already_valid {
            let blob_bytes: &[u8] = if let Some(obj) = store.get(&item.oid) {
                &obj.data
            } else {
                preloaded_blobs.get(&item.oid).map(Vec::as_slice).ok_or(Error::MissingObject(item.oid))?
            };
            fs.write_file(&item.path, blob_bytes).map_err(Error::Fs)?;
            files_written += 1;

            let read_back = fs.read_file(&item.path).map_err(Error::Fs)?;
            let actual = git_hash_checked(ObjectKind::Blob, &read_back).map_err(Error::Sha1Collision)?;
            if actual != item.oid {
                return Err(Error::ReadBackMismatch { path: item.path.clone(), expected: item.oid, actual });
            }
        }
        files_verified += 1;
        if item.mode == MODE_EXEC {
            executables.push(item.path.clone());
        }
        new_index.push(IndexEntry { mode: item.mode, oid: item.oid, path: item.path.clone() });
    }

    // 5. Persist `.mgit/` metadata and non-blob objects (commits, trees, tags) for incremental fetch and offline verify.
    fs.mkdir(".mgit").map_err(Error::Fs)?;
    fs.mkdir(".mgit/objects").map_err(Error::Fs)?;
    let mut created_buckets: BTreeSet<String> = BTreeSet::new();
    for (&oid, obj) in store.iter() {
        // Persist commits, trees, tags, and small blobs (<= 256 KiB) for offline unified diffs in `mbuild` (650-DEV-0014).
        if matches!(obj.kind, ObjectKind::Commit | ObjectKind::Tree | ObjectKind::Tag)
            || (obj.kind == ObjectKind::Blob && obj.data.len() <= 256 * 1024)
        {
            let rel = loose_rel_path(oid);
            if let Some((bucket_dir, _)) = rel.rsplit_once('/') {
                if created_buckets.insert(String::from(bucket_dir)) {
                    fs.mkdir(bucket_dir).map_err(Error::Fs)?;
                }
            }
            let raw = encode_loose(obj.kind, &obj.data);
            fs.write_file(&rel, &raw).map_err(Error::Fs)?;
        }
    }

    let mut shallow_set: BTreeSet<ObjectId> = existing.map_or_else(BTreeSet::new, |s| s.shallows.iter().copied().collect());
    for &oid in unshallows {
        shallow_set.remove(&oid);
    }
    for &oid in new_shallows {
        shallow_set.insert(oid);
    }
    let mut shallow_text = String::new();
    for oid in &shallow_set {
        shallow_text.push_str(&format!("{}\n", oid));
    }

    let mut index_text = String::new();
    for entry in &new_index {
        index_text.push_str(&format!("{:06o} {} {}\n", entry.mode, entry.oid, entry.path));
    }

    let mut config_text = format!("url {}\nref {}\n", remote_url, tracked_ref);
    if let Some(pin) = existing.and_then(|s| s.ssh_pin) {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut hex = [0u8; 64];
        for (i, &b) in pin.iter().enumerate() {
            hex[i * 2] = HEX[(b >> 4) as usize];
            hex[i * 2 + 1] = HEX[(b & 0x0F) as usize];
        }
        config_text.push_str("ssh-pin ");
        config_text.push_str(core::str::from_utf8(&hex).unwrap_or(""));
        config_text.push('\n');
    }
    let head_text = format!("{}\n", commit_oid);

    fs.write_file(".mgit/config", config_text.as_bytes()).map_err(Error::Fs)?;
    fs.write_file(".mgit/shallow", shallow_text.as_bytes()).map_err(Error::Fs)?;
    fs.write_file(".mgit/index", index_text.as_bytes()).map_err(Error::Fs)?;
    fs.write_file(".mgit/HEAD", head_text.as_bytes()).map_err(Error::Fs)?;
    fs.flush().map_err(Error::Fs)?;

    Ok(CheckoutReport {
        commit: commit_oid,
        tree: commit.tree,
        files_written,
        files_verified,
        files_removed,
        executables,
        skipped,
    })
}

/// Records or updates `ssh-pin <64-hex>` in `.mgit/config` after an SSH clone or fetch.
pub fn save_ssh_pin<F: CheckoutFs>(
    fs: &mut F,
    remote_url: &str,
    tracked_ref: &str,
    pin: [u8; 32],
) -> Result<(), Error<F::Error>> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut hex = [0u8; 64];
    for (i, &b) in pin.iter().enumerate() {
        hex[i * 2] = HEX[(b >> 4) as usize];
        hex[i * 2 + 1] = HEX[(b & 0x0F) as usize];
    }
    let text = format!(
        "url {}\nref {}\nssh-pin {}\n",
        remote_url,
        tracked_ref,
        core::str::from_utf8(&hex).unwrap_or("")
    );
    fs.write_file(".mgit/config", text.as_bytes()).map_err(Error::Fs)?;
    fs.flush().map_err(Error::Fs)
}

/// Offline verification (`mgit verify <dir>`): checks `.mgit/HEAD`'s commit and every tracked file's Git blob SHA-1.
pub fn verify_worktree<F: CheckoutFs>(fs: &mut F) -> Result<(ObjectId, usize), Error<F::Error>> {
    let state = read_repo_state(fs)?;
    let head = state.head.ok_or(Error::NotARepository)?;
    if let Some((kind, data)) = load_local_object(fs, &state.index, head) {
        if kind != ObjectKind::Commit {
            return Err(Error::ExpectedCommit { oid: head, got: kind });
        }
        let _ = parse_commit(&data).map_err(Error::Object)?;
    }
    for entry in &state.index {
        let bytes = fs.read_file(&entry.path).map_err(Error::Fs)?;
        let actual = git_hash_checked(ObjectKind::Blob, &bytes).map_err(Error::Sha1Collision)?;
        if actual != entry.oid {
            return Err(Error::ReadBackMismatch { path: entry.path.clone(), expected: entry.oid, actual });
        }
    }
    Ok((head, state.index.len()))
}
