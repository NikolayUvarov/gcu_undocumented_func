//! Pure-Rust POSIX path normalization onto MIND Core volume paths (`ram:`, `data/`, `log:`, `models:`, store volumes)
//! (650-DEV-0002 Phase A).
#![forbid(unsafe_code)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Known volume names when written in POSIX slash form (`/ram/foo` -> `ram:foo`, `/log/x` -> `log:x`).
const SLASH_VOLUMES: [&str; 3] = ["ram", "log", "models"];

/// Resolves `input` against `cwd` (e.g. `"ram:"` or `"ram:work"` or `"data"`) into a normalized MIND Core VFS path,
/// collapsing `.` and `..` without allowing `..` past a volume root.
pub fn resolve_path(cwd: &str, input: &str) -> Result<String, ()> {
    if input.is_empty() || input.bytes().any(|b| b == 0) {
        return Err(());
    }

    let (volume, raw_rel) = if let Some(colon) = input.find(':') {
        if !input[..colon].contains('/') {
            let vol = &input[..colon];
            if vol.is_empty() || !vol.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
                return Err(());
            }
            (String::from(vol), &input[colon + 1..])
        } else {
            return Err(());
        }
    } else if let Some(stripped) = input.strip_prefix('/') {
        // Collapse `.` and `..` at the POSIX `/` root first so `/../../ram/test` resolves to `/ram/test` -> `ram:test`.
        let collapsed = normalize_parts("", stripped)?;
        let first_seg = collapsed.split('/').next().unwrap_or("");
        if SLASH_VOLUMES.iter().any(|&v| v.eq_ignore_ascii_case(first_seg)) {
            let after = collapsed[first_seg.len()..].trim_start_matches('/');
            return normalize_parts(&first_seg.to_ascii_lowercase(), after);
        }
        return Ok(collapsed);
    } else {
        // Relative to `cwd`.
        let (cwd_vol, cwd_dir) = split_mind_path(cwd);
        let combined = if cwd_dir.is_empty() {
            String::from(input)
        } else {
            format!("{}/{}", cwd_dir, input)
        };
        return normalize_parts(&cwd_vol, &combined);
    };

    normalize_parts(&volume, raw_rel)
}

pub fn split_mind_path(path: &str) -> (String, String) {
    if let Some(colon) = path.find(':') {
        if !path[..colon].contains('/') {
            return (
                String::from(&path[..colon]),
                String::from(path[colon + 1..].trim_matches('/')),
            );
        }
    }
    (String::new(), String::from(path.trim_matches('/')))
}

fn normalize_parts(volume: &str, rel: &str) -> Result<String, ()> {
    let mut stack: Vec<&str> = Vec::new();
    for seg in rel.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if stack.pop().is_none() {
                // At volume root: POSIX `/..` stays at `/`, never escapes the volume.
            }
        } else {
            stack.push(seg);
        }
    }
    let joined = stack.join("/");
    if volume.is_empty() {
        Ok(joined)
    } else {
        Ok(format!("{}:{}", volume, joined))
    }
}

/// Converts a normalized MIND Core path (`ram:work/sub`) into a printable POSIX `getcwd` string (`/ram/work/sub` or
/// `/data/sub`).
pub fn to_posix_display(mind_path: &str) -> String {
    let (vol, rel) = split_mind_path(mind_path);
    if vol.is_empty() {
        if rel.is_empty() {
            String::from("/")
        } else {
            format!("/{}", rel)
        }
    } else if rel.is_empty() {
        format!("/{}", vol)
    } else {
        format!("/{}/{}", vol, rel)
    }
}
