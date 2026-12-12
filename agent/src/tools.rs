//! Agent tools, VFS scope path confinement, permission modes and audit logging (`agent`, 260-AGT-0003).
//!
//! Tool outputs (file contents, directory listings, command stdout) are strictly untrusted data (MC-11.5): nothing in
//! a tool's input or output can change `PermissionPolicy` or widen the VFS capability bound (MC-3.9).
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use crate::args::PermissionMode;
use crate::diff::{self, DiffLine};
use crate::llm::{CacheControl, ContentBlock, JsonValue, LocalJson, ToolDefinition};
use crate::mask;
use crate::pattern::Pattern;
use crate::webfetch;

pub const READ_FILE_BYTES_MAX: usize = 128 * 1024;
pub const READ_FILE_LINES_DEFAULT: usize = 400;
pub const TOOL_OUTPUT_BYTES_MAX: usize = 6 * 1024;
pub const SHELL_LINE_BYTES_MAX: usize = 240;
pub const FIND_DIRS_MAX: usize = 256;
pub const FIND_MATCHES_MAX: usize = 200;
pub const GREP_MATCHES_MAX: usize = 100;
pub const WALK_DEPTH_MAX: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsError {
    NotFound,
    Denied,
    IsDirectory,
    NotDirectory,
    NoSpace,
    Invalid,
    Io,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirItem {
    pub name: String,
    pub size: u32,
    pub is_dir: bool,
}

/// Abstract workspace confined to the chosen project directory (`ScopedVfsWorkspace` on MIND Core, `MockWorkspace` in host tests).
pub trait Workspace {
    fn read_file(&self, rel_path: &str, max_bytes: usize) -> Result<Vec<u8>, FsError>;
    fn write_file(&mut self, rel_path: &str, data: &[u8]) -> Result<(), FsError>;
    fn make_dir(&mut self, rel_path: &str) -> Result<(), FsError>;
    fn list_dir(&self, rel_path: &str) -> Result<Vec<DirItem>, FsError>;
    fn run_command(&mut self, line: &str) -> Result<String, String>;
    fn fetch_url(&mut self, url: &str) -> Result<String, String>;
    /// Records an audit line to the system log (`MC-10.3`).
    fn audit(&mut self, record: &str);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskStatus {
    Pending,
    InProgress,
    Done,
}

impl TaskStatus {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "pending" => Some(Self::Pending),
            "in_progress" => Some(Self::InProgress),
            "done" => Some(Self::Done),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Done => "done",
        }
    }

    pub fn mark(self) -> &'static str {
        match self {
            Self::Pending => "[ ]",
            Self::InProgress => "[>]",
            Self::Done => "[x]",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskItem {
    pub title: String,
    pub status: TaskStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalDecision {
    AllowOnce,
    AllowSession,
    Deny,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalProposal {
    pub tool_name: String,
    pub target: String,
    pub summary: String,
    pub diff: Vec<DiffLine>,
}

/// User interaction callback for permission confirmations and `ask_user` prompts.
pub trait Approver {
    fn approve(&mut self, proposal: &ApprovalProposal) -> ApprovalDecision;
    fn ask_user(&mut self, question: &str) -> Result<String, &'static str>;
}

/// Non-interactive approver for headless `agent -p`: state-changing actions not pre-listed in `--allow` are denied.
pub struct HeadlessApprover;

impl Approver for HeadlessApprover {
    fn approve(&mut self, _proposal: &ApprovalProposal) -> ApprovalDecision {
        ApprovalDecision::Deny
    }

    fn ask_user(&mut self, _question: &str) -> Result<String, &'static str> {
        Err("ask_user is unavailable in headless (-p) mode")
    }
}

/// Session permission state, modified exclusively by CLI startup flags or direct user keys (never by model/tool data, MC-3.9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionPolicy {
    mode: PermissionMode,
    headless: bool,
    session_allowed_tools: Vec<String>,
}

impl PermissionPolicy {
    pub fn new(mode: PermissionMode, headless: bool, initial_allowed: Vec<String>) -> Self {
        Self { mode, headless, session_allowed_tools: initial_allowed }
    }

    pub fn mode(&self) -> PermissionMode { self.mode }

    pub fn set_mode_by_user(&mut self, mode: PermissionMode) {
        self.mode = mode;
    }

    pub fn is_tool_preallowed(&self, tool_name: &str) -> bool {
        self.session_allowed_tools.iter().any(|t| t == tool_name || t == "*")
    }

    fn allow_tool_for_session_by_user(&mut self, tool_name: &str) {
        if !self.is_tool_preallowed(tool_name) {
            self.session_allowed_tools.push(tool_name.to_string());
        }
    }
}

/// Validates and normalizes a relative path within the project VFS scope; refuses `..`, volume prefixes and absolute paths.
pub fn sanitize_rel_path(raw: &str, allow_root: bool) -> Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.contains(':') {
        return Err("volume prefix ':' outside project scope is refused (MC-3.1, MC-11.4)");
    }
    if trimmed.contains('\\') {
        return Err("backslash in path is refused");
    }
    if trimmed.starts_with('/') {
        return Err("absolute path '/' outside project scope is refused (MC-3.1, MC-11.4)");
    }
    if trimmed.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return Err("control characters in path are refused");
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in trimmed.split('/') {
        match seg {
            "" | "." => {}
            ".." => return Err("parent traversal '..' outside project scope is refused (MC-3.1, MC-11.4)"),
            other => {
                if other.len() > 96 {
                    return Err("path component exceeds 96 bytes");
                }
                parts.push(other);
            }
        }
    }
    if parts.is_empty() {
        if allow_root {
            Ok(String::new())
        } else {
            Err("file path must not be empty")
        }
    } else {
        Ok(parts.join("/"))
    }
}

fn schema(json_literal: &str) -> JsonValue {
    LocalJson::parse_str(json_literal).unwrap_or_else(|_| JsonValue::empty_object())
}

/// Standard tool suite offered by `agent`, with `CacheControl::Ephemeral` on the final definition for prefix caching.
pub fn tool_definitions() -> Vec<ToolDefinition> {
    let mut defs = vec![
        ToolDefinition {
            name: "read_file".into(),
            description: "Read a UTF-8 file inside the project directory, optionally bounded to a 1-based line range.".into(),
            input_schema: schema(
                "{\"type\":\"object\",\"properties\":{\"path\":{\"type\":\"string\"},\"start_line\":{\"type\":\"integer\"},\"end_line\":{\"type\":\"integer\"}},\"required\":[\"path\"]}",
            ),
            strict: false,
            cache_control: None,
        },
        ToolDefinition {
            name: "list_dir".into(),
            description: "List entries of a directory inside the project (omit path or pass '.' for project root).".into(),
            input_schema: schema("{\"type\":\"object\",\"properties\":{\"path\":{\"type\":\"string\"}}}"),
            strict: false,
            cache_control: None,
        },
        ToolDefinition {
            name: "find_files".into(),
            description: "Find files inside the project whose names match a glob pattern such as '*.rs'.".into(),
            input_schema: schema(
                "{\"type\":\"object\",\"properties\":{\"pattern\":{\"type\":\"string\"},\"path\":{\"type\":\"string\"}},\"required\":[\"pattern\"]}",
            ),
            strict: false,
            cache_control: None,
        },
        ToolDefinition {
            name: "grep_files".into(),
            description: "Search UTF-8 files inside the project for lines matching a regular expression.".into(),
            input_schema: schema(
                "{\"type\":\"object\",\"properties\":{\"pattern\":{\"type\":\"string\"},\"path\":{\"type\":\"string\"},\"case_insensitive\":{\"type\":\"boolean\"}},\"required\":[\"pattern\"]}",
            ),
            strict: false,
            cache_control: None,
        },
        ToolDefinition {
            name: "write_file".into(),
            description: "Create or overwrite a file inside the project directory (requires user approval in ask mode).".into(),
            input_schema: schema(
                "{\"type\":\"object\",\"properties\":{\"path\":{\"type\":\"string\"},\"content\":{\"type\":\"string\"}},\"required\":[\"path\",\"content\"]}",
            ),
            strict: true,
            cache_control: None,
        },
        ToolDefinition {
            name: "edit_file".into(),
            description: "Replace an exact unique string in a file inside the project directory (shown as a diff for user approval).".into(),
            input_schema: schema(
                "{\"type\":\"object\",\"properties\":{\"path\":{\"type\":\"string\"},\"old_text\":{\"type\":\"string\"},\"new_text\":{\"type\":\"string\"}},\"required\":[\"path\",\"old_text\",\"new_text\"]}",
            ),
            strict: true,
            cache_control: None,
        },
        ToolDefinition {
            name: "make_dir".into(),
            description: "Create a directory inside the project.".into(),
            input_schema: schema("{\"type\":\"object\",\"properties\":{\"path\":{\"type\":\"string\"}},\"required\":[\"path\"]}"),
            strict: true,
            cache_control: None,
        },
        ToolDefinition {
            name: "run_command".into(),
            description: "Run one shell command line through the lent shell client (shell.wit run).".into(),
            input_schema: schema("{\"type\":\"object\",\"properties\":{\"command\":{\"type\":\"string\"}},\"required\":[\"command\"]}"),
            strict: true,
            cache_control: None,
        },
        ToolDefinition {
            name: "fetch_url".into(),
            description: "Fetch one https:// web page read-only and extract its visible plain text and links (requires user approval in ask mode).".into(),
            input_schema: schema("{\"type\":\"object\",\"properties\":{\"url\":{\"type\":\"string\"}},\"required\":[\"url\"]}"),
            strict: true,
            cache_control: None,
        },
        ToolDefinition {
            name: "ask_user".into(),
            description: "Ask the user a clarifying question at the terminal.".into(),
            input_schema: schema("{\"type\":\"object\",\"properties\":{\"question\":{\"type\":\"string\"}},\"required\":[\"question\"]}"),
            strict: true,
            cache_control: None,
        },
        ToolDefinition {
            name: "update_tasks".into(),
            description: "Update the live task checklist shown on the agent screen.".into(),
            input_schema: schema(
                "{\"type\":\"object\",\"properties\":{\"tasks\":{\"type\":\"array\",\"items\":{\"type\":\"object\",\"properties\":{\"title\":{\"type\":\"string\"},\"status\":{\"type\":\"string\",\"enum\":[\"pending\",\"in_progress\",\"done\"]}},\"required\":[\"title\",\"status\"]}}},\"required\":[\"tasks\"]}",
            ),
            strict: false,
            cache_control: Some(CacheControl::Ephemeral),
        },
    ];
    let last = defs.len() - 1;
    defs[last].cache_control = Some(CacheControl::Ephemeral);
    defs
}

pub struct ToolExecution {
    pub result_block: ContentBlock,
    pub log_line: String,
}

fn truncate_utf8(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut cut = max_bytes;
    while !text.is_char_boundary(cut) { cut -= 1; }
    format!("{}\n...[truncated to {} of {} bytes]", &text[..cut], cut, text.len())
}

fn sanitize_audit_arg(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars().take(96) {
        if ch.is_control() { out.push(' '); } else { out.push(ch); }
    }
    out
}

fn gate_state_change(
    proposal: &ApprovalProposal,
    ws: &mut dyn Workspace,
    policy: &mut PermissionPolicy,
    approver: &mut dyn Approver,
) -> Result<(), String> {
    let target_clean = sanitize_audit_arg(&proposal.target);
    if policy.mode() == PermissionMode::Plan {
        ws.audit(&format!("[AGENT] AUDIT {} {:?} -> REFUSED (PLAN MODE, MC-10.3)", proposal.tool_name, target_clean));
        return Err(format!("Refused: {} is disabled in read-only plan mode.", proposal.tool_name));
    }
    if policy.headless {
        if policy.is_tool_preallowed(&proposal.tool_name) {
            ws.audit(&format!("[AGENT] AUDIT {} {:?} -> ALLOWED (--allow, MC-10.3)", proposal.tool_name, target_clean));
            return Ok(());
        }
        ws.audit(&format!("[AGENT] AUDIT {} {:?} -> REFUSED (HEADLESS WITHOUT --allow, MC-10.3)", proposal.tool_name, target_clean));
        return Err(format!(
            "Refused in headless (-p) mode: pass --allow {} to permit this state-changing tool.",
            proposal.tool_name
        ));
    }
    if policy.mode() == PermissionMode::AllowSession || policy.is_tool_preallowed(&proposal.tool_name) {
        ws.audit(&format!("[AGENT] AUDIT {} {:?} -> ALLOWED (SESSION, MC-10.3)", proposal.tool_name, target_clean));
        return Ok(());
    }
    match approver.approve(proposal) {
        ApprovalDecision::AllowOnce => {
            ws.audit(&format!("[AGENT] AUDIT {} {:?} -> USER YES (MC-10.3)", proposal.tool_name, target_clean));
            Ok(())
        }
        ApprovalDecision::AllowSession => {
            policy.allow_tool_for_session_by_user(&proposal.tool_name);
            ws.audit(&format!("[AGENT] AUDIT {} {:?} -> USER ALLOW_SESSION (MC-10.3)", proposal.tool_name, target_clean));
            Ok(())
        }
        ApprovalDecision::Deny => {
            ws.audit(&format!("[AGENT] AUDIT {} {:?} -> USER NO (MC-10.3)", proposal.tool_name, target_clean));
            Err(format!("User declined {} on {:?}.", proposal.tool_name, proposal.target))
        }
    }
}

pub fn execute_tool_call(
    tool_use_id: &str,
    name: &str,
    input: &JsonValue,
    ws: &mut dyn Workspace,
    policy: &mut PermissionPolicy,
    tasks: &mut Vec<TaskItem>,
    approver: &mut dyn Approver,
) -> ToolExecution {
    let outcome: Result<(String, String), String> = match name {
        "read_file" => exec_read_file(input, ws),
        "list_dir" => exec_list_dir(input, ws),
        "find_files" => exec_find_files(input, ws),
        "grep_files" => exec_grep_files(input, ws),
        "write_file" => exec_write_file(input, ws, policy, approver),
        "edit_file" => exec_edit_file(input, ws, policy, approver),
        "make_dir" => exec_make_dir(input, ws, policy, approver),
        "run_command" => exec_run_command(input, ws, policy, approver),
        "fetch_url" => exec_fetch_url(input, ws, policy, approver),
        "ask_user" => exec_ask_user(input, approver),
        "update_tasks" => exec_update_tasks(input, tasks),
        other => Err(format!("Unknown tool {:?}", other)),
    };

    match outcome {
        Ok((content, summary)) => ToolExecution {
            result_block: ContentBlock::tool_result(tool_use_id, truncate_utf8(&content, TOOL_OUTPUT_BYTES_MAX), false),
            log_line: summary,
        },
        Err(err_msg) => ToolExecution {
            result_block: ContentBlock::tool_result(tool_use_id, truncate_utf8(&err_msg, TOOL_OUTPUT_BYTES_MAX), true),
            log_line: format!("[tool:{} ERROR] {}", name, err_msg),
        },
    }
}

fn exec_read_file(input: &JsonValue, ws: &dyn Workspace) -> Result<(String, String), String> {
    let raw_path = input.get("path").and_then(JsonValue::as_str).ok_or("read_file requires 'path'")?;
    let path = sanitize_rel_path(raw_path, false).map_err(String::from)?;
    let bytes = ws.read_file(&path, READ_FILE_BYTES_MAX).map_err(|e| format!("{}: {:?}", path, e))?;
    let text = core::str::from_utf8(&bytes).map_err(|_| format!("{}: binary file ({} bytes), not UTF-8", path, bytes.len()))?;
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    let start = input.get("start_line").and_then(JsonValue::as_u64).unwrap_or(1).max(1) as usize;
    let default_end = start.saturating_add(READ_FILE_LINES_DEFAULT - 1);
    let end = input.get("end_line").and_then(JsonValue::as_u64).map_or(default_end, |e| e as usize).max(start).min(total.max(1));

    let mut out = format!("File: {} ({} lines)\n", path, total);
    if total > 0 && start <= total {
        for idx in start..=end.min(total) {
            out.push_str(&format!("{}: {}\n", idx, lines[idx - 1]));
        }
    }
    Ok((out, format!("[tool] read_file {} (lines {}..={})", path, start, end.min(total))))
}

fn exec_list_dir(input: &JsonValue, ws: &dyn Workspace) -> Result<(String, String), String> {
    let raw_path = input.get("path").and_then(JsonValue::as_str).unwrap_or("");
    let path = sanitize_rel_path(raw_path, true).map_err(String::from)?;
    let mut entries = ws.list_dir(&path).map_err(|e| format!("{}: {:?}", if path.is_empty() { "." } else { &path }, e))?;
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    let shown = if path.is_empty() { "." } else { path.as_str() };
    let mut out = format!("Directory {} ({} entries):\n", shown, entries.len());
    for item in &entries {
        if item.is_dir {
            out.push_str(&format!("  {}/\n", item.name));
        } else {
            out.push_str(&format!("  {} ({} B)\n", item.name, item.size));
        }
    }
    Ok((out, format!("[tool] list_dir {} ({} entries)", shown, entries.len())))
}

fn walk_files(ws: &dyn Workspace, start_dir: &str, mut visit: impl FnMut(&str, &DirItem) -> bool) -> Result<(), String> {
    let mut queue: Vec<(String, usize)> = vec![(start_dir.to_string(), 0)];
    let mut visited_dirs = 0usize;
    let mut head = 0usize;
    while head < queue.len() && visited_dirs < FIND_DIRS_MAX {
        let (dir, depth) = queue[head].clone();
        head += 1;
        visited_dirs += 1;
        let Ok(mut entries) = ws.list_dir(&dir) else { continue; };
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        for entry in entries {
            let rel = if dir.is_empty() { entry.name.clone() } else { format!("{}/{}", dir, entry.name) };
            if !visit(&rel, &entry) {
                return Ok(());
            }
            if entry.is_dir && depth + 1 < WALK_DEPTH_MAX {
                queue.push((rel, depth + 1));
            }
        }
    }
    Ok(())
}

fn exec_find_files(input: &JsonValue, ws: &dyn Workspace) -> Result<(String, String), String> {
    let pat = input.get("pattern").and_then(JsonValue::as_str).ok_or("find_files requires 'pattern'")?;
    let raw_path = input.get("path").and_then(JsonValue::as_str).unwrap_or("");
    let base = sanitize_rel_path(raw_path, true).map_err(String::from)?;
    let mut matches = Vec::new();
    walk_files(ws, &base, |rel, entry| {
        if mask::glob(pat, &entry.name) || mask::glob(pat, rel) {
            matches.push(if entry.is_dir { format!("{}/", rel) } else { rel.to_string() });
        }
        matches.len() < FIND_MATCHES_MAX
    })?;
    let count = matches.len();
    let body = if matches.is_empty() {
        format!("No files matching {:?}.", pat)
    } else {
        matches.join("\n")
    };
    Ok((body, format!("[tool] find_files {:?} ({} matches)", pat, count)))
}

fn exec_grep_files(input: &JsonValue, ws: &dyn Workspace) -> Result<(String, String), String> {
    let pat_str = input.get("pattern").and_then(JsonValue::as_str).ok_or("grep_files requires 'pattern'")?;
    let fold = input.get("case_insensitive").and_then(JsonValue::as_bool).unwrap_or(false);
    let compiled = Pattern::new(pat_str, fold).map_err(|e| format!("invalid regex {:?}: {:?}", pat_str, e))?;
    let raw_path = input.get("path").and_then(JsonValue::as_str).unwrap_or("");
    let base = sanitize_rel_path(raw_path, true).map_err(String::from)?;

    let mut hits = Vec::new();
    // Allow grepping a single file directly as well as a directory tree.
    if !base.is_empty() {
        if let Ok(bytes) = ws.read_file(&base, READ_FILE_BYTES_MAX) {
            if let Ok(text) = core::str::from_utf8(&bytes) {
                for (ln, line) in text.lines().enumerate() {
                    if compiled.is_match(line) {
                        hits.push(format!("{}:{}: {}", base, ln + 1, line));
                        if hits.len() >= GREP_MATCHES_MAX { break; }
                    }
                }
                let count = hits.len();
                let body = if hits.is_empty() { format!("No matches for {:?} in {}.", pat_str, base) } else { hits.join("\n") };
                return Ok((body, format!("[tool] grep_files {:?} in {} ({} hits)", pat_str, base, count)));
            }
        }
    }

    walk_files(ws, &base, |rel, entry| {
        if !entry.is_dir && (entry.size as usize) <= READ_FILE_BYTES_MAX {
            if let Ok(bytes) = ws.read_file(rel, READ_FILE_BYTES_MAX) {
                if let Ok(text) = core::str::from_utf8(&bytes) {
                    for (ln, line) in text.lines().enumerate() {
                        if compiled.is_match(line) {
                            hits.push(format!("{}:{}: {}", rel, ln + 1, line));
                            if hits.len() >= GREP_MATCHES_MAX {
                                return false;
                            }
                        }
                    }
                }
            }
        }
        hits.len() < GREP_MATCHES_MAX
    })?;
    let count = hits.len();
    let body = if hits.is_empty() {
        format!("No matches for {:?}.", pat_str)
    } else {
        hits.join("\n")
    };
    Ok((body, format!("[tool] grep_files {:?} ({} hits)", pat_str, count)))
}

fn ensure_parent_dirs(ws: &mut dyn Workspace, rel_path: &str) {
    if let Some((parent, _)) = rel_path.rsplit_once('/') {
        let mut cur = String::new();
        for part in parent.split('/').filter(|p| !p.is_empty()) {
            if !cur.is_empty() { cur.push('/'); }
            cur.push_str(part);
            let _ = ws.make_dir(&cur);
        }
    }
}

fn exec_write_file(
    input: &JsonValue,
    ws: &mut dyn Workspace,
    policy: &mut PermissionPolicy,
    approver: &mut dyn Approver,
) -> Result<(String, String), String> {
    let raw_path = input.get("path").and_then(JsonValue::as_str).ok_or("write_file requires 'path'")?;
    let content = input.get("content").and_then(JsonValue::as_str).ok_or("write_file requires 'content'")?;
    let path = sanitize_rel_path(raw_path, false).map_err(String::from)?;

    let before = match ws.read_file(&path, READ_FILE_BYTES_MAX) {
        Ok(b) => String::from_utf8(b).unwrap_or_default(),
        Err(FsError::NotFound) => String::new(),
        Err(e) => return Err(format!("{}: {:?}", path, e)),
    };
    let diff_lines = diff::unified_diff(&path, &before, content, 3);
    let proposal = ApprovalProposal {
        tool_name: "write_file".into(),
        target: path.clone(),
        summary: format!("Write {} ({} bytes)", path, content.len()),
        diff: diff_lines,
    };
    gate_state_change(&proposal, ws, policy, approver)?;
    ensure_parent_dirs(ws, &path);
    ws.write_file(&path, content.as_bytes()).map_err(|e| format!("{}: {:?}", path, e))?;
    Ok((format!("Wrote {} ({} bytes).", path, content.len()), format!("[tool] write_file {} ({} B)", path, content.len())))
}

fn exec_edit_file(
    input: &JsonValue,
    ws: &mut dyn Workspace,
    policy: &mut PermissionPolicy,
    approver: &mut dyn Approver,
) -> Result<(String, String), String> {
    let raw_path = input.get("path").and_then(JsonValue::as_str).ok_or("edit_file requires 'path'")?;
    let old_text = input.get("old_text").and_then(JsonValue::as_str).ok_or("edit_file requires 'old_text'")?;
    let new_text = input.get("new_text").and_then(JsonValue::as_str).ok_or("edit_file requires 'new_text'")?;
    let path = sanitize_rel_path(raw_path, false).map_err(String::from)?;

    let bytes = ws.read_file(&path, READ_FILE_BYTES_MAX).map_err(|e| format!("{}: {:?}", path, e))?;
    let before = core::str::from_utf8(&bytes).map_err(|_| format!("{}: file is not UTF-8", path))?;
    let after = diff::apply_exact_edit(before, old_text, new_text).map_err(|why| format!("{}: {}", path, why))?;
    let diff_lines = diff::unified_diff(&path, before, &after, 3);

    let proposal = ApprovalProposal {
        tool_name: "edit_file".into(),
        target: path.clone(),
        summary: format!("Edit {}", path),
        diff: diff_lines,
    };
    gate_state_change(&proposal, ws, policy, approver)?;
    ws.write_file(&path, after.as_bytes()).map_err(|e| format!("{}: {:?}", path, e))?;
    Ok((format!("Edited {} ({} -> {} bytes).", path, before.len(), after.len()), format!("[tool] edit_file {}", path)))
}

fn exec_make_dir(
    input: &JsonValue,
    ws: &mut dyn Workspace,
    policy: &mut PermissionPolicy,
    approver: &mut dyn Approver,
) -> Result<(String, String), String> {
    let raw_path = input.get("path").and_then(JsonValue::as_str).ok_or("make_dir requires 'path'")?;
    let path = sanitize_rel_path(raw_path, false).map_err(String::from)?;
    let proposal = ApprovalProposal {
        tool_name: "make_dir".into(),
        target: path.clone(),
        summary: format!("Create directory {}", path),
        diff: vec![DiffLine::Added(format!("mkdir {}", path))],
    };
    gate_state_change(&proposal, ws, policy, approver)?;
    ensure_parent_dirs(ws, &path);
    ws.make_dir(&path).map_err(|e| format!("{}: {:?}", path, e))?;
    Ok((format!("Created directory {}.", path), format!("[tool] make_dir {}", path)))
}

fn exec_run_command(
    input: &JsonValue,
    ws: &mut dyn Workspace,
    policy: &mut PermissionPolicy,
    approver: &mut dyn Approver,
) -> Result<(String, String), String> {
    let cmd = input.get("command").and_then(JsonValue::as_str).ok_or("run_command requires 'command'")?.trim();
    if cmd.is_empty() {
        return Err("command must not be empty".into());
    }
    if cmd.len() > SHELL_LINE_BYTES_MAX {
        return Err(format!("command exceeds shell.wit limit of {} bytes", SHELL_LINE_BYTES_MAX));
    }
    if cmd.bytes().any(|b| b == b'\n' || b == b'\r' || b == 0) {
        return Err("command must be a single line without control characters".into());
    }
    let proposal = ApprovalProposal {
        tool_name: "run_command".into(),
        target: cmd.to_string(),
        summary: format!("Run shell command: {}", cmd),
        diff: vec![DiffLine::Added(format!("$ {}", cmd))],
    };
    gate_state_change(&proposal, ws, policy, approver)?;
    let out = ws.run_command(cmd)?;
    let body = if out.trim().is_empty() {
        String::from("(command completed with no output)")
    } else {
        out
    };
    Ok((body, format!("[tool] run_command {:?}", cmd)))
}

fn gate_network_fetch(
    proposal: &ApprovalProposal,
    ws: &mut dyn Workspace,
    policy: &mut PermissionPolicy,
    approver: &mut dyn Approver,
) -> Result<(), String> {
    let target_clean = sanitize_audit_arg(&proposal.target);
    if policy.headless {
        if policy.is_tool_preallowed("fetch_url") {
            ws.audit(&format!("[AGENT] AUDIT fetch_url {:?} -> ALLOWED (--allow, MC-10.3)", target_clean));
            return Ok(());
        }
        ws.audit(&format!(
            "[AGENT] AUDIT fetch_url {:?} -> REFUSED (HEADLESS WITHOUT --allow, MC-10.3)",
            target_clean
        ));
        return Err("Refused in headless (-p) mode: pass --allow fetch_url to permit outbound web fetches.".into());
    }
    if policy.mode() == PermissionMode::AllowSession || policy.is_tool_preallowed("fetch_url") {
        ws.audit(&format!("[AGENT] AUDIT fetch_url {:?} -> ALLOWED (SESSION, MC-10.3)", target_clean));
        return Ok(());
    }
    match approver.approve(proposal) {
        ApprovalDecision::AllowOnce => {
            ws.audit(&format!("[AGENT] AUDIT fetch_url {:?} -> USER YES (MC-10.3)", target_clean));
            Ok(())
        }
        ApprovalDecision::AllowSession => {
            policy.allow_tool_for_session_by_user("fetch_url");
            ws.audit(&format!("[AGENT] AUDIT fetch_url {:?} -> USER ALLOW_SESSION (MC-10.3)", target_clean));
            Ok(())
        }
        ApprovalDecision::Deny => {
            ws.audit(&format!("[AGENT] AUDIT fetch_url {:?} -> USER NO (MC-10.3)", target_clean));
            Err(format!("User declined fetch_url on {:?}.", proposal.target))
        }
    }
}

fn exec_fetch_url(
    input: &JsonValue,
    ws: &mut dyn Workspace,
    policy: &mut PermissionPolicy,
    approver: &mut dyn Approver,
) -> Result<(String, String), String> {
    let raw_url = input.get("url").and_then(JsonValue::as_str).ok_or("fetch_url requires 'url'")?;
    let valid_url = webfetch::validate_fetch_url(raw_url)?;
    let proposal = ApprovalProposal {
        tool_name: "fetch_url".into(),
        target: valid_url.clone(),
        summary: format!("Fetch read-only HTTPS page: {}", valid_url),
        diff: vec![DiffLine::Added(format!("GET {} (read-only text + links, no subresources)", valid_url))],
    };
    gate_network_fetch(&proposal, ws, policy, approver)?;
    let page_text = ws.fetch_url(&valid_url)?;
    Ok((page_text, format!("[tool] fetch_url {}", valid_url)))
}

fn exec_ask_user(input: &JsonValue, approver: &mut dyn Approver) -> Result<(String, String), String> {
    let q = input.get("question").and_then(JsonValue::as_str).ok_or("ask_user requires 'question'")?;
    let answer = approver.ask_user(q).map_err(String::from)?;
    Ok((answer.clone(), format!("[tool] ask_user {:?} -> {:?}", q, answer)))
}

fn exec_update_tasks(input: &JsonValue, tasks: &mut Vec<TaskItem>) -> Result<(String, String), String> {
    let arr = input.get("tasks").and_then(JsonValue::as_array).ok_or("update_tasks requires 'tasks' array")?;
    let mut next = Vec::new();
    for item in arr.iter().take(16) {
        let title = item.get("title").and_then(JsonValue::as_str).ok_or("task missing 'title'")?;
        let st_raw = item.get("status").and_then(JsonValue::as_str).ok_or("task missing 'status'")?;
        let status = TaskStatus::parse(st_raw).ok_or("task status must be pending, in_progress or done")?;
        next.push(TaskItem { title: title.to_string(), status });
    }
    *tasks = next;
    Ok((format!("Updated task checklist ({} items).", tasks.len()), format!("[tool] update_tasks ({} items)", tasks.len())))
}
