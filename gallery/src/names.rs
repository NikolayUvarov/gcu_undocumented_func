//! The files that are pictures or videos, by their names (267-APP-0281, 267-APP-0283). No system calls: tested on the host by tests/gallery_host.rs.
use alloc::format;
use alloc::string::String;

/// What the names of the pictures and the videos end with (`fm/src/panel.rs` has the same).
pub const KINDS: [&str; 7] = [".jpg", ".jpeg", ".png", ".gif", ".webp", ".bmp", VIDEO];
const VIDEO: &str = ".avi";

/// Whether a file or a path is a video's.
pub fn is_video(path: &str) -> bool { path.rfind('.').is_some_and(|at| path[at..].eq_ignore_ascii_case(VIDEO)) }

/// A picture's or a video's name before its ending, and the ending as it is written there; None: it is neither.
pub fn split(file: &str) -> Option<(&str, &str)> {
    let (stem, kind) = file.split_at_checked(file.rfind('.')?)?;
    (!stem.is_empty() && KINDS.iter().any(|one| one.eq_ignore_ascii_case(kind))).then_some((stem, kind))
}

/// `name` in the directory `dir`, which may be a volume's root (`ram:`) or the boot disk's (nothing).
pub fn join(dir: &str, name: &str) -> String { if dir.is_empty() || dir.ends_with([':', '/']) { format!("{}{}", dir, name) } else { format!("{}/{}", dir, name) } }

/// The directory of a path, and the name in it.
pub fn part(path: &str) -> (&str, &str) {
    match path.rfind(['/', ':']) {
        Some(at) if path.as_bytes()[at] == b':' => path.split_at(at + 1),
        Some(at) => (&path[..at], &path[at + 1..]),
        None => ("", path),
    }
}
