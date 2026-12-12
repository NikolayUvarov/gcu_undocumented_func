//! Exact-match file editing and unified line diff engine for `agent` (260-AGT-0003).
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffLine {
    Header(String),
    Hunk(String),
    Context(String),
    Removed(String),
    Added(String),
}

impl DiffLine {
    pub fn as_text(&self) -> String {
        match self {
            Self::Header(s) | Self::Hunk(s) => s.clone(),
            Self::Context(s) => format!(" {}", s),
            Self::Removed(s) => format!("-{}", s),
            Self::Added(s) => format!("+{}", s),
        }
    }
}

/// Replaces `old_text` with `new_text` in `original`, requiring `old_text` to appear uniquely.
pub fn apply_exact_edit(original: &str, old_text: &str, new_text: &str) -> Result<String, &'static str> {
    if old_text.is_empty() {
        return Err("old_text must not be empty");
    }
    let Some(first) = original.find(old_text) else {
        return Err("old_text was not found in the file");
    };
    let rest_start = first + old_text.len();
    if original[rest_start..].contains(old_text) {
        return Err("old_text matches multiple locations; include more surrounding lines");
    }
    let mut out = String::with_capacity(original.len() - old_text.len() + new_text.len());
    out.push_str(&original[..first]);
    out.push_str(new_text);
    out.push_str(&original[rest_start..]);
    Ok(out)
}

fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() { return Vec::new(); }
    text.lines().collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Equal(usize),
    Delete(usize),
    Insert(usize),
}

/// Computes a compact unified diff between `before` and `after` with `context` surrounding lines.
pub fn unified_diff(path: &str, before: &str, after: &str, context: usize) -> Vec<DiffLine> {
    let old_lines = split_lines(before);
    let new_lines = split_lines(after);

    let mut out = Vec::new();
    out.push(DiffLine::Header(format!("--- a/{}", path)));
    out.push(DiffLine::Header(format!("+++ b/{}", path)));

    if old_lines == new_lines {
        return out;
    }

    // Trim common prefix and suffix first so LCS only runs on the changed middle window.
    let mut prefix = 0;
    while prefix < old_lines.len() && prefix < new_lines.len() && old_lines[prefix] == new_lines[prefix] {
        prefix += 1;
    }
    let mut old_end = old_lines.len();
    let mut new_end = new_lines.len();
    while old_end > prefix && new_end > prefix && old_lines[old_end - 1] == new_lines[new_end - 1] {
        old_end -= 1;
        new_end -= 1;
    }

    let mid_old = &old_lines[prefix..old_end];
    let mid_new = &new_lines[prefix..new_end];

    let mut ops = Vec::with_capacity(old_lines.len() + new_lines.len());
    for i in 0..prefix {
        ops.push(Op::Equal(i));
    }

    // Bounded DP LCS when the middle window fits comfortably in memory; direct delete+insert fallback for huge windows.
    if mid_old.len().saturating_mul(mid_new.len()) <= 65_536 {
        let cols = mid_new.len() + 1;
        let mut dp = vec![0u16; (mid_old.len() + 1) * cols];
        for i in (0..mid_old.len()).rev() {
            for j in (0..mid_new.len()).rev() {
                dp[i * cols + j] = if mid_old[i] == mid_new[j] {
                    dp[(i + 1) * cols + (j + 1)].saturating_add(1)
                } else {
                    dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < mid_old.len() && j < mid_new.len() {
            if mid_old[i] == mid_new[j] {
                ops.push(Op::Equal(prefix + i));
                i += 1;
                j += 1;
            } else if dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)] {
                ops.push(Op::Delete(prefix + i));
                i += 1;
            } else {
                ops.push(Op::Insert(prefix + j));
                j += 1;
            }
        }
        while i < mid_old.len() {
            ops.push(Op::Delete(prefix + i));
            i += 1;
        }
        while j < mid_new.len() {
            ops.push(Op::Insert(prefix + j));
            j += 1;
        }
    } else {
        for i in 0..mid_old.len() {
            ops.push(Op::Delete(prefix + i));
        }
        for j in 0..mid_new.len() {
            ops.push(Op::Insert(prefix + j));
        }
    }

    for i in old_end..old_lines.len() {
        ops.push(Op::Equal(i));
    }

    // Group changes into hunks with `context` lines before and after.
    let change_indices: Vec<usize> = ops.iter().enumerate()
        .filter_map(|(idx, op)| (!matches!(op, Op::Equal(_))).then_some(idx))
        .collect();
    if change_indices.is_empty() {
        return out;
    }

    let mut groups: Vec<(usize, usize)> = Vec::new();
    for idx in change_indices {
        let start = idx.saturating_sub(context);
        let end = (idx + context + 1).min(ops.len());
        if let Some(last) = groups.last_mut() {
            if start <= last.1 {
                last.1 = last.1.max(end);
                continue;
            }
        }
        groups.push((start, end));
    }

    for (g_start, g_end) in groups {
        let mut old_line_start = 1usize;
        let mut new_line_start = 1usize;
        for op in &ops[..g_start] {
            match op {
                Op::Equal(_) => { old_line_start += 1; new_line_start += 1; }
                Op::Delete(_) => old_line_start += 1,
                Op::Insert(_) => new_line_start += 1,
            }
        }
        let mut old_count = 0usize;
        let mut new_count = 0usize;
        for op in &ops[g_start..g_end] {
            match op {
                Op::Equal(_) => { old_count += 1; new_count += 1; }
                Op::Delete(_) => old_count += 1,
                Op::Insert(_) => new_count += 1,
            }
        }
        if old_lines.is_empty() { old_line_start = 0; }
        if new_lines.is_empty() { new_line_start = 0; }
        out.push(DiffLine::Hunk(format!(
            "@@ -{},{} +{},{} @@",
            old_line_start, old_count, new_line_start, new_count
        )));
        for op in &ops[g_start..g_end] {
            match *op {
                Op::Equal(oi) => out.push(DiffLine::Context(old_lines[oi].to_string())),
                Op::Delete(oi) => out.push(DiffLine::Removed(old_lines[oi].to_string())),
                Op::Insert(ni) => out.push(DiffLine::Added(new_lines[ni].to_string())),
            }
        }
    }
    out
}
