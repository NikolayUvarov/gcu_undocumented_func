//! Pure `#![no_std]` unified diff formatter for `mbuild diff <worktree>` (`650-DEV-0014`).
#![forbid(unsafe_code)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::worktree::{ChangeKind, WorktreeChange, WorktreeStatus};

const CONTEXT_LINES: usize = 3;
const MAX_LCS_CELLS: usize = 250_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edit<'a> {
    Keep(&'a str),
    Remove(&'a str),
    Insert(&'a str),
}

fn is_binary(bytes: &[u8]) -> bool {
    bytes.contains(&0) || core::str::from_utf8(bytes).is_err()
}

fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    for l in &mut lines {
        if let Some(stripped) = l.strip_suffix('\r') {
            *l = stripped;
        }
    }
    lines
}

fn short_oid(hex: &str) -> &str {
    &hex[..hex.len().min(7)]
}

/// Renders a standard unified diff across all changes in `status`.
pub fn format_unified_diff(status: &WorktreeStatus) -> String {
    let mut out = String::new();
    for change in &status.changes {
        render_file_diff(&mut out, change);
    }
    out
}

fn render_file_diff(out: &mut String, change: &WorktreeChange) {
    let path = &change.path;
    match &change.kind {
        ChangeKind::Added { new_oid, new_bytes, .. } => {
            let new_hex = new_oid.to_hex();
            out.push_str(&format!("diff --mgit a/{path} b/{path}\n"));
            out.push_str("new file mode 100644\n");
            out.push_str(&format!("index 0000000..{}\n", short_oid(&new_hex)));
            if is_binary(new_bytes) {
                out.push_str(&format!("Binary file b/{path} added ({} bytes)\n", new_bytes.len()));
                return;
            }
            let new_str = core::str::from_utf8(new_bytes).unwrap_or("");
            let new_lines = split_lines(new_str);
            out.push_str("--- /dev/null\n");
            out.push_str(&format!("+++ b/{path}\n"));
            if !new_lines.is_empty() {
                out.push_str(&format!("@@ -0,0 +1,{} @@\n", new_lines.len()));
                for l in new_lines {
                    out.push('+');
                    out.push_str(l);
                    out.push('\n');
                }
            }
        }
        ChangeKind::Deleted { mode, old_oid, old_bytes } => {
            let old_hex = old_oid.to_hex();
            out.push_str(&format!("diff --mgit a/{path} b/{path}\n"));
            out.push_str(&format!("deleted file mode {:06o}\n", mode));
            out.push_str(&format!("index {}..0000000\n", short_oid(&old_hex)));
            out.push_str(&format!("--- a/{path}\n"));
            out.push_str("+++ /dev/null\n");
            if let Some(bytes) = old_bytes {
                if is_binary(bytes) {
                    out.push_str(&format!("Binary file a/{path} deleted ({} bytes)\n", bytes.len()));
                    return;
                }
                let old_str = core::str::from_utf8(bytes).unwrap_or("");
                let old_lines = split_lines(old_str);
                if !old_lines.is_empty() {
                    out.push_str(&format!("@@ -1,{} +0,0 @@\n", old_lines.len()));
                    for l in old_lines {
                        out.push('-');
                        out.push_str(l);
                        out.push('\n');
                    }
                }
            } else {
                out.push_str("@@ -1 +0,0 @@\n");
                out.push_str(&format!("-<base blob {old_hex} not cached locally>\n"));
            }
        }
        ChangeKind::Modified {
            mode,
            old_oid,
            new_oid,
            old_bytes,
            new_bytes,
            ..
        } => {
            let old_hex = old_oid.to_hex();
            let new_hex = new_oid.to_hex();
            out.push_str(&format!("diff --mgit a/{path} b/{path}\n"));
            out.push_str(&format!("index {}..{} {:06o}\n", short_oid(&old_hex), short_oid(&new_hex), mode));
            if is_binary(new_bytes) || old_bytes.as_deref().is_some_and(is_binary) {
                out.push_str(&format!("Binary files a/{path} and b/{path} differ\n"));
                return;
            }
            out.push_str(&format!("--- a/{path}\n"));
            out.push_str(&format!("+++ b/{path}\n"));
            let new_str = core::str::from_utf8(new_bytes).unwrap_or("");
            let new_lines = split_lines(new_str);
            if let Some(obytes) = old_bytes {
                let old_str = core::str::from_utf8(obytes).unwrap_or("");
                let old_lines = split_lines(old_str);
                let edits = compute_line_edits(&old_lines, &new_lines);
                render_hunks(out, &edits);
            } else {
                out.push_str(&format!("@@ -1 +1,{} @@\n", new_lines.len()));
                out.push_str(&format!("-<base blob {old_hex} not cached locally>\n"));
                for l in new_lines {
                    out.push('+');
                    out.push_str(l);
                    out.push('\n');
                }
            }
        }
    }
}

fn compute_line_edits<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<Edit<'a>> {
    // Trim common prefix and suffix first so large files with localized edits take tiny memory.
    let mut prefix = 0usize;
    while prefix < old.len() && prefix < new.len() && old[prefix] == new[prefix] {
        prefix += 1;
    }
    let mut old_end = old.len();
    let mut new_end = new.len();
    while old_end > prefix && new_end > prefix && old[old_end - 1] == new[new_end - 1] {
        old_end -= 1;
        new_end -= 1;
    }

    let mut edits = Vec::with_capacity(old.len() + new.len());
    for &l in &old[..prefix] {
        edits.push(Edit::Keep(l));
    }

    let mid_old = &old[prefix..old_end];
    let mid_new = &new[prefix..new_end];
    let m = mid_old.len();
    let n = mid_new.len();

    if m == 0 {
        for &l in mid_new {
            edits.push(Edit::Insert(l));
        }
    } else if n == 0 {
        for &l in mid_old {
            edits.push(Edit::Remove(l));
        }
    } else if m.saturating_mul(n) <= MAX_LCS_CELLS {
        let cols = n + 1;
        let mut dp = alloc::vec![0u32; (m + 1) * cols];
        for i in (0..m).rev() {
            for j in (0..n).rev() {
                dp[i * cols + j] = if mid_old[i] == mid_new[j] {
                    dp[(i + 1) * cols + (j + 1)] + 1
                } else {
                    dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
                };
            }
        }
        let (mut i, mut j) = (0usize, 0usize);
        while i < m && j < n {
            if mid_old[i] == mid_new[j] {
                edits.push(Edit::Keep(mid_old[i]));
                i += 1;
                j += 1;
            } else if dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)] {
                edits.push(Edit::Remove(mid_old[i]));
                i += 1;
            } else {
                edits.push(Edit::Insert(mid_new[j]));
                j += 1;
            }
        }
        while i < m {
            edits.push(Edit::Remove(mid_old[i]));
            i += 1;
        }
        while j < n {
            edits.push(Edit::Insert(mid_new[j]));
            j += 1;
        }
    } else {
        for &l in mid_old {
            edits.push(Edit::Remove(l));
        }
        for &l in mid_new {
            edits.push(Edit::Insert(l));
        }
    }

    for &l in &old[old_end..] {
        edits.push(Edit::Keep(l));
    }
    edits
}

fn render_hunks(out: &mut String, edits: &[Edit<'_>]) {
    let changed_indices: Vec<usize> = edits
        .iter()
        .enumerate()
        .filter_map(|(idx, e)| (!matches!(e, Edit::Keep(_))).then_some(idx))
        .collect();
    if changed_indices.is_empty() {
        return;
    }

    // Group adjacent changed regions whose context windows overlap.
    let mut groups: Vec<(usize, usize)> = Vec::new();
    for idx in changed_indices {
        let start = idx.saturating_sub(CONTEXT_LINES);
        let end = (idx + CONTEXT_LINES + 1).min(edits.len());
        if let Some(last) = groups.last_mut() {
            if start <= last.1 {
                last.1 = end;
                continue;
            }
        }
        groups.push((start, end));
    }

    for (start, end) in groups {
        let mut old_line = 1usize;
        let mut new_line = 1usize;
        for e in &edits[..start] {
            match e {
                Edit::Keep(_) => {
                    old_line += 1;
                    new_line += 1;
                }
                Edit::Remove(_) => old_line += 1,
                Edit::Insert(_) => new_line += 1,
            }
        }
        let mut old_count = 0usize;
        let mut new_count = 0usize;
        for e in &edits[start..end] {
            match e {
                Edit::Keep(_) => {
                    old_count += 1;
                    new_count += 1;
                }
                Edit::Remove(_) => old_count += 1,
                Edit::Insert(_) => new_count += 1,
            }
        }
        let old_hdr_start = if old_count == 0 { old_line.saturating_sub(1) } else { old_line };
        let new_hdr_start = if new_count == 0 { new_line.saturating_sub(1) } else { new_line };
        out.push_str(&format!(
            "@@ -{},{} +{},{} @@\n",
            old_hdr_start, old_count, new_hdr_start, new_count
        ));
        for e in &edits[start..end] {
            match e {
                Edit::Keep(l) => {
                    out.push(' ');
                    out.push_str(l);
                    out.push('\n');
                }
                Edit::Remove(l) => {
                    out.push('-');
                    out.push_str(l);
                    out.push('\n');
                }
                Edit::Insert(l) => {
                    out.push('+');
                    out.push_str(l);
                    out.push('\n');
                }
            }
        }
    }
}
