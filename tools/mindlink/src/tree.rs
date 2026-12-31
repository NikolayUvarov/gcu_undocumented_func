//! A local tree as `mindlink put -r` and effector485's `stage` put it at the other end (351-LNK-0013): its directories,
//! each after its parent, and its files, both in the order of their names there. So a release tree of scripts/release.py
//! goes with its blobs/ first and its timestamps/, which the updater watches, last.
use std::fs;
use std::path::{Path, PathBuf};

pub struct Tree {
    /// The directories below the top one, by their names there.
    pub dirs: Vec<String>,
    /// The files: where each is here, its name there and its size.
    pub files: Vec<(PathBuf, String, u64)>,
}

/// The tree at `dir`, named `name` there. A link is followed to a file and refused to a directory, which could hold the
/// tree itself; a name that is not UTF-8 is refused, since the other end's names are.
pub fn walk(dir: &Path, name: &str) -> Result<Tree, String> {
    if !dir.is_dir() { return Err(format!("{}: not a directory", dir.display())); }
    let mut tree = Tree { dirs: Vec::new(), files: Vec::new() };
    below(dir, name, &mut tree)?;
    Ok(tree)
}

fn below(dir: &Path, name: &str, tree: &mut Tree) -> Result<(), String> {
    let failed = |path: &Path, e: std::io::Error| format!("{}: {e}", path.display());
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| failed(dir, e))? {
        let path = entry.map_err(|e| failed(dir, e))?.path();
        let own = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| format!("{}: its name is not UTF-8", path.display()))?.to_string();
        entries.push((own, path));
    }
    entries.sort();
    for (own, path) in entries {
        let there = format!("{name}/{own}");
        let about = fs::metadata(&path).map_err(|e| failed(&path, e))?;
        if !about.is_dir() { tree.files.push((path, there, about.len())); continue; }
        if fs::symlink_metadata(&path).is_ok_and(|m| m.is_symlink()) { return Err(format!("{}: a link to a directory", path.display())); }
        tree.dirs.push(there.clone());
        below(&path, &there, tree)?;
    }
    Ok(())
}
