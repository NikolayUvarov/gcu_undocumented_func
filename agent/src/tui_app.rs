//! Full-screen and windowed `mind::tui` state and renderer for `agent` (260-AGT-0003).
//!
//! Draws exclusively into a `tui::Grid` so the exact layout, wrapping, task panel and modal diff-approval workflow
//! compile and run in host tests (`tests/agent_host.rs`) as well as on a MIND Core screen or `wm` window.
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use crate::args::{format_cost_usd, PermissionMode};
use crate::diff::DiffLine;
use crate::keys::{Code, Key};
use crate::llm::{ContentBlock, Role};
use crate::session::Session;
use crate::tools::{ApprovalDecision, ApprovalProposal, TaskItem, TaskStatus};
use crate::tui::widgets::{Edit, History, InputLine};
use crate::tui::{Grid, Line, Rect, Style, Theme, DARK};

const MAX_TRANSCRIPT_ENTRIES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    User,
    Assistant,
    Thinking,
    Tool,
    Error,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptEntry {
    pub kind: EntryKind,
    pub text: String,
    pub streaming: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiAction {
    None,
    Redraw,
    SubmitPrompt(String),
    SetMode(PermissionMode),
    ListModels,
    CountTokens,
    Compact,
    Clear,
    Quit,
}

pub struct TuiApp {
    pub entries: Vec<TranscriptEntry>,
    pub input: InputLine,
    pub history: History<16>,
    pub scroll_up: usize,
    pub busy: bool,
    pub status_note: String,
    pub approval_scroll: usize,
    pub ask_input: InputLine,
    pub in_cost_micros: Option<u64>,
    pub out_cost_micros: Option<u64>,
}

impl Default for TuiApp {
    fn default() -> Self {
        Self::new()
    }
}

impl TuiApp {
    pub fn new() -> Self {
        let mut app = Self {
            entries: Vec::new(),
            input: InputLine::new(),
            history: History::new(),
            scroll_up: 0,
            busy: false,
            status_note: String::from("Ready — type a task and press Enter (/help for commands)"),
            approval_scroll: 0,
            ask_input: InputLine::new(),
            in_cost_micros: None,
            out_cost_micros: None,
        };
        app.push_entry(
            EntryKind::System,
            "MIND Agent ready. File writes and commands ask for approval in ASK mode (F2 switches ASK / ALLOW / PLAN).",
        );
        app
    }

    pub fn populate_from_session(&mut self, session: &Session) {
        if session.messages.is_empty() {
            return;
        }
        self.push_entry(
            EntryKind::System,
            &format!("Resumed session {} ({} prior messages).", session.id, session.messages.len()),
        );
        for msg in &session.messages {
            for block in &msg.content {
                match (msg.role, block) {
                    (Role::User, ContentBlock::Text { text, .. }) => self.push_entry(EntryKind::User, text),
                    (Role::Assistant, ContentBlock::Text { text, .. }) if !text.is_empty() => {
                        self.push_entry(EntryKind::Assistant, text);
                    }
                    (Role::Assistant, ContentBlock::ToolUse { name, .. }) => {
                        self.push_entry(EntryKind::Tool, &format!("[call] {}", name));
                    }
                    (Role::User, ContentBlock::ToolResult { is_error: true, content, .. }) => {
                        self.push_entry(EntryKind::Error, &format!("[tool error] {}", first_line(content)));
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn push_entry(&mut self, kind: EntryKind, text: &str) {
        self.finish_streaming();
        if self.entries.len() >= MAX_TRANSCRIPT_ENTRIES {
            self.entries.remove(0);
        }
        self.entries.push(TranscriptEntry {
            kind,
            text: text.to_string(),
            streaming: false,
        });
        self.scroll_up = 0;
    }

    pub fn append_assistant_delta(&mut self, piece: &str) {
        if piece.is_empty() {
            return;
        }
        if let Some(last) = self.entries.last_mut() {
            if last.kind == EntryKind::Assistant && last.streaming {
                last.text.push_str(piece);
                self.scroll_up = 0;
                return;
            }
        }
        self.finish_streaming();
        if self.entries.len() >= MAX_TRANSCRIPT_ENTRIES {
            self.entries.remove(0);
        }
        self.entries.push(TranscriptEntry {
            kind: EntryKind::Assistant,
            text: piece.to_string(),
            streaming: true,
        });
        self.scroll_up = 0;
    }

    pub fn append_thinking_delta(&mut self, piece: &str) {
        if piece.is_empty() {
            return;
        }
        if let Some(last) = self.entries.last_mut() {
            if last.kind == EntryKind::Thinking && last.streaming {
                last.text.push_str(piece);
                self.scroll_up = 0;
                return;
            }
        }
        self.finish_streaming();
        if self.entries.len() >= MAX_TRANSCRIPT_ENTRIES {
            self.entries.remove(0);
        }
        self.entries.push(TranscriptEntry {
            kind: EntryKind::Thinking,
            text: piece.to_string(),
            streaming: true,
        });
        self.scroll_up = 0;
    }

    pub fn finish_streaming(&mut self) {
        if let Some(last) = self.entries.last_mut() {
            last.streaming = false;
        }
    }

    /// Processes a key while idle at the prompt.
    pub fn handle_idle_key(&mut self, key: Key, current_mode: PermissionMode) -> UiAction {
        if key.is_ctrl('q') || key.code() == Code::F(10) {
            return UiAction::Quit;
        }
        if key.code() == Code::F(2) {
            let next = match current_mode {
                PermissionMode::Ask => PermissionMode::AllowSession,
                PermissionMode::AllowSession => PermissionMode::Plan,
                PermissionMode::Plan => PermissionMode::Ask,
            };
            return UiAction::SetMode(next);
        }
        match key.code() {
            Code::PageUp => {
                self.scroll_up = self.scroll_up.saturating_add(8);
                return UiAction::Redraw;
            }
            Code::PageDown => {
                self.scroll_up = self.scroll_up.saturating_sub(8);
                return UiAction::Redraw;
            }
            _ => {}
        }
        if self.history.key(key, &mut self.input) {
            return UiAction::Redraw;
        }
        match self.input.key(key) {
            Edit::Changed | Edit::Moved => {
                self.history.reset();
                UiAction::Redraw
            }
            Edit::Cancel => {
                if self.input.is_empty() {
                    UiAction::Quit
                } else {
                    self.input.clear();
                    self.history.reset();
                    UiAction::Redraw
                }
            }
            Edit::Submit => {
                let line = self.input.as_str().trim().to_string();
                self.input.clear();
                self.history.reset();
                if line.is_empty() {
                    return UiAction::None;
                }
                self.history.push(&line);
                self.dispatch_line(&line)
            }
            Edit::Unchanged | Edit::Ignored => UiAction::None,
        }
    }

    fn dispatch_line(&mut self, line: &str) -> UiAction {
        if let Some(cmd) = line.strip_prefix('/') {
            let mut parts = cmd.split_whitespace();
            match parts.next().unwrap_or("") {
                "quit" | "exit" | "q" => return UiAction::Quit,
                "clear" => return UiAction::Clear,
                "compact" => return UiAction::Compact,
                "models" => return UiAction::ListModels,
                "count" => return UiAction::CountTokens,
                "mode" => {
                    if let Some(arg) = parts.next() {
                        if let Some(m) = PermissionMode::parse(arg) {
                            return UiAction::SetMode(m);
                        }
                    }
                    self.push_entry(EntryKind::Error, "Usage: /mode <ask|allow|plan>");
                    return UiAction::Redraw;
                }
                "help" => {
                    self.push_entry(
                        EntryKind::System,
                        "Commands: /mode <ask|allow|plan> · /models · /count · /compact · /clear · /quit · F2:cycle mode · PgUp/PgDn:scroll · Esc:cancel turn or quit",
                    );
                    return UiAction::Redraw;
                }
                _ => {}
            }
        }
        self.push_entry(EntryKind::User, line);
        UiAction::SubmitPrompt(line.to_string())
    }

    /// Processes a key inside the modal diff/command approval dialog.
    pub fn handle_approval_key(&mut self, key: Key, diff_len: usize, view_rows: usize) -> Option<ApprovalDecision> {
        let max_scroll = diff_len.saturating_sub(view_rows.max(1));
        match key.code() {
            Code::Esc => return Some(ApprovalDecision::Deny),
            Code::Up => self.approval_scroll = self.approval_scroll.saturating_sub(1),
            Code::Down => self.approval_scroll = (self.approval_scroll + 1).min(max_scroll),
            Code::PageUp => self.approval_scroll = self.approval_scroll.saturating_sub(view_rows.max(1)),
            Code::PageDown => self.approval_scroll = (self.approval_scroll + view_rows.max(1)).min(max_scroll),
            Code::Home => self.approval_scroll = 0,
            Code::End => self.approval_scroll = max_scroll,
            _ => {}
        }
        match key.latin() {
            Some('y' | 'Y') => Some(ApprovalDecision::AllowOnce),
            Some('a' | 'A') => Some(ApprovalDecision::AllowSession),
            Some('n' | 'N') => Some(ApprovalDecision::Deny),
            _ => None,
        }
    }

    /// Processes a key inside the modal `ask_user` prompt (`Ok(Some(answer))` on Enter, `Err(())` on Esc).
    pub fn handle_ask_user_key(&mut self, key: Key) -> Result<Option<String>, ()> {
        match self.ask_input.key(key) {
            Edit::Submit => {
                let ans = self.ask_input.as_str().trim().to_string();
                self.ask_input.clear();
                Ok(Some(ans))
            }
            Edit::Cancel => {
                self.ask_input.clear();
                Err(())
            }
            _ => Ok(None),
        }
    }

    /// Renders the entire agent screen (and optional modal overlay), returning the active cursor position.
    pub fn draw(
        &mut self,
        grid: &mut Grid,
        session: &Session,
        mode: PermissionMode,
        approval: Option<&ApprovalProposal>,
        question: Option<&str>,
    ) -> Option<(usize, usize)> {
        let theme: &Theme = &DARK;
        grid.clear(theme.panel);
        if grid.cols < 16 || grid.rows < 6 {
            grid.text(0, 0, "Window too small", theme.error);
            return None;
        }

        // Row 0: Header bar (project, provider/model, permission mode badge).
        let bar_style = Style::new(0xE6F0FF, 0x1D2D3E);
        grid.fill(Rect::new(0, 0, grid.cols, 1), ' ', bar_style);
        let proj = if session.project_dir.is_empty() { "/" } else { session.project_dir.as_str() };
        let head = format!(" MIND Agent · {} · {}/{}", proj, session.profile_name, session.model);
        grid.text_max(0, 0, &head, grid.cols.saturating_sub(20), bar_style);

        let mode_badge = format!(" {} ", mode.label());
        let mode_style = match mode {
            PermissionMode::Ask => Style::new(0x101820, 0x80D0FF),
            PermissionMode::AllowSession => theme.ok,
            PermissionMode::Plan => Style::new(0x101820, 0xFFD060),
        };
        grid.text_right(grid.cols.saturating_sub(1), 0, &mode_badge, mode_style);

        // Reserve bottom rows:
        // rows - 1: status bar
        // rows - 2: prompt input line (or streaming banner)
        // rows - 3: horizontal divider (with status note)
        // optional task checklist rows above divider when tasks exist and height allows.
        let max_task_rows = if !session.tasks.is_empty() && grid.rows >= 12 {
            session.tasks.len().min(4) + 1
        } else {
            0
        };
        let prompt_y = grid.rows - 2;
        let divider_y = grid.rows - 3;
        let tasks_top = divider_y.saturating_sub(max_task_rows);
        let transcript_h = tasks_top.saturating_sub(1);

        // Transcript area: rows 1 .. 1 + transcript_h.
        self.draw_transcript(grid, Rect::new(0, 1, grid.cols, transcript_h), theme);

        // Live task checklist band (when active).
        if max_task_rows > 0 {
            self.draw_tasks(grid, Rect::new(0, tasks_top, grid.cols, max_task_rows), &session.tasks, theme);
        }

        // Divider row with status note.
        grid.hline(0, divider_y, grid.cols, Line::Single, theme.frame);
        if !self.status_note.is_empty() && grid.cols > 6 {
            let note = format!(" {} ", self.status_note);
            grid.text_max(2, divider_y, &note, grid.cols - 4, theme.dim);
        }

        // Prompt row.
        let mut cursor = None;
        if self.busy && approval.is_none() && question.is_none() {
            let busy_style = Style::new(0xFFD060, 0x18222C);
            grid.text_padded(0, prompt_y, "  Streaming response… (press Esc to cancel turn)", grid.cols, busy_style);
        } else {
            let input_bg = Style::new(0xFFFFFF, 0x1A2634);
            grid.fill(Rect::new(0, prompt_y, grid.cols, 1), ' ', input_bg);
            grid.text(0, prompt_y, "> ", Style::new(0x80D0FF, 0x1A2634));
            let cx = self.input.draw(grid, 2, prompt_y, grid.cols.saturating_sub(2), input_bg);
            if approval.is_none() && question.is_none() {
                cursor = Some((cx, prompt_y));
            }
        }

        // Bottom status bar.
        let mut status = format!(
            " in:{} out:{} cache:{}",
            session.total_input_tokens, session.total_output_tokens, session.total_cached_tokens
        );
        if let Some(cost) = format_cost_usd(
            session.total_input_tokens,
            session.total_output_tokens,
            self.in_cost_micros,
            self.out_cost_micros,
        ) {
            status.push_str(&format!(" {}", cost));
        }
        status.push_str(&format!(" · sess:{} ", session.id));
        grid.fill(Rect::new(0, grid.rows - 1, grid.cols, 1), ' ', theme.status);
        grid.text_max(0, grid.rows - 1, &status, grid.cols, theme.status);
        let hints = "F2:mode PgUp/Dn:scroll Esc:quit ";
        if status.chars().count() + hints.len() < grid.cols {
            grid.text_right(grid.cols, grid.rows - 1, hints, theme.status);
        }

        // Modal overlays (approval diff or ask_user).
        if let Some(prop) = approval {
            self.draw_approval_modal(grid, prop, theme);
        } else if let Some(q) = question {
            cursor = Some(self.draw_ask_user_modal(grid, q, theme));
        }

        cursor
    }

    fn draw_transcript(&mut self, grid: &mut Grid, area: Rect, theme: &Theme) {
        if area.h == 0 || area.w < 4 {
            return;
        }
        let wrap_w = area.w.saturating_sub(2).max(1);
        let mut rendered: Vec<(String, Style)> = Vec::new();

        for entry in &self.entries {
            let (prefix, style) = match entry.kind {
                EntryKind::User => ("You> ", Style::new(0x80D0FF, theme.panel.bg)),
                EntryKind::Assistant => ("", theme.panel),
                EntryKind::Thinking => ("[think] ", theme.dim),
                EntryKind::Tool => ("", theme.accent),
                EntryKind::Error => ("", Style::new(0xFF8080, theme.panel.bg)),
                EntryKind::System => ("", theme.marked),
            };
            wrap_entry_lines(prefix, &entry.text, wrap_w, style, &mut rendered);
            if matches!(entry.kind, EntryKind::User | EntryKind::Assistant) {
                rendered.push((String::new(), theme.panel));
            }
        }

        let max_scroll = rendered.len().saturating_sub(area.h);
        if self.scroll_up > max_scroll {
            self.scroll_up = max_scroll;
        }
        let end = rendered.len().saturating_sub(self.scroll_up);
        let start = end.saturating_sub(area.h);

        for (row, (line, style)) in rendered[start..end].iter().enumerate() {
            grid.text_max(area.x + 1, area.y + row, line, area.w.saturating_sub(2), *style);
        }
    }

    fn draw_tasks(&self, grid: &mut Grid, area: Rect, tasks: &[TaskItem], theme: &Theme) {
        if area.h == 0 {
            return;
        }
        grid.hline(area.x, area.y, area.w, Line::Single, theme.frame);
        let done_count = tasks.iter().filter(|t| t.status == TaskStatus::Done).count();
        let title = format!(" Tasks ({}/{}) ", done_count, tasks.len());
        grid.text_max(area.x + 2, area.y, &title, area.w.saturating_sub(4), theme.header);

        for (idx, item) in tasks.iter().take(area.h.saturating_sub(1)).enumerate() {
            let style = match item.status {
                TaskStatus::InProgress => theme.accent,
                TaskStatus::Done => Style::new(0x70B080, theme.panel.bg),
                TaskStatus::Pending => theme.dim,
            };
            let row_text = format!(" {} {}", item.status.mark(), item.title);
            grid.text_max(area.x + 1, area.y + 1 + idx, &row_text, area.w.saturating_sub(2), style);
        }
    }

    pub fn approval_diff_rows(grid_rows: usize) -> usize {
        let h = grid_rows.saturating_sub(4).max(6);
        h.saturating_sub(4).max(1)
    }

    fn draw_approval_modal(&mut self, grid: &mut Grid, prop: &ApprovalProposal, theme: &Theme) {
        let w = grid.cols.saturating_sub(4).max(14).min(grid.cols);
        let h = grid.rows.saturating_sub(4).max(6).min(grid.rows);
        let box_area = grid.area().centered(w, h);
        let title = format!("Approve {} ({})", prop.tool_name, prop.target);
        grid.frame_titled(box_area, Line::Double, &title, theme.dialog_frame, theme.dialog_frame);
        let inner = box_area.inner();
        grid.fill(inner, ' ', theme.dialog);

        if inner.h == 0 || inner.w == 0 {
            return;
        }
        grid.text_max(inner.x + 1, inner.y, &prop.summary, inner.w.saturating_sub(2), Style::new(0xFFD060, theme.dialog.bg));

        let diff_rows = inner.h.saturating_sub(2);
        let max_scroll = prop.diff.len().saturating_sub(diff_rows.max(1));
        if self.approval_scroll > max_scroll {
            self.approval_scroll = max_scroll;
        }
        for r in 0..diff_rows {
            let Some(dl) = prop.diff.get(self.approval_scroll + r) else { break; };
            let st = match dl {
                DiffLine::Header(_) | DiffLine::Hunk(_) => Style::new(0x80D0FF, theme.dialog.bg),
                DiffLine::Added(_) => Style::new(0xA6E3A1, 0x183020),
                DiffLine::Removed(_) => Style::new(0xFF9090, 0x381820),
                DiffLine::Context(_) => theme.dialog,
            };
            grid.text_padded(inner.x + 1, inner.y + 1 + r, &dl.as_text(), inner.w.saturating_sub(2), st);
        }

        let footer_y = inner.bottom().saturating_sub(1);
        let prompt = " [Y] Allow once   [A] Allow for session   [N / Esc] Deny   (Up/Down: scroll) ";
        grid.text_padded(inner.x, footer_y, prompt, inner.w, Style::new(0x101820, 0x80D0FF));
    }

    fn draw_ask_user_modal(&mut self, grid: &mut Grid, question: &str, theme: &Theme) -> (usize, usize) {
        let w = grid.cols.saturating_sub(6).max(16).min(grid.cols);
        let h = 8.min(grid.rows);
        let box_area = grid.area().centered(w, h);
        grid.frame_titled(box_area, Line::Double, "Agent Question (ask_user)", theme.dialog_frame, theme.dialog_frame);
        let inner = box_area.inner();
        grid.fill(inner, ' ', theme.dialog);

        let mut q_lines = Vec::new();
        wrap_entry_lines("", question, inner.w.saturating_sub(2).max(1), theme.dialog, &mut q_lines);
        for (i, (ln, st)) in q_lines.iter().take(inner.h.saturating_sub(3)).enumerate() {
            grid.text_max(inner.x + 1, inner.y + i, ln, inner.w.saturating_sub(2), *st);
        }
        let input_y = inner.bottom().saturating_sub(2);
        let cx = self.ask_input.draw(grid, inner.x + 1, input_y, inner.w.saturating_sub(2), theme.input);
        grid.text_max(
            inner.x + 1,
            inner.bottom().saturating_sub(1),
            "Enter: submit answer   Esc: decline",
            inner.w.saturating_sub(2),
            Style::new(0x80D0FF, theme.dialog.bg),
        );
        (cx, input_y)
    }
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or(s)
}

fn wrap_entry_lines(prefix: &str, text: &str, width: usize, style: Style, out: &mut Vec<(String, Style)>) {
    let width = width.max(1);
    let raw_lines: Vec<&str> = if text.is_empty() { alloc::vec![""] } else { text.split('\n').collect() };
    for (idx, raw) in raw_lines.iter().enumerate() {
        let full = if idx == 0 && !prefix.is_empty() {
            format!("{}{}", prefix, raw)
        } else if !prefix.is_empty() {
            format!("{}{}", " ".repeat(prefix.chars().count().min(width / 2)), raw)
        } else {
            (*raw).to_string()
        };
        if full.is_empty() {
            out.push((String::new(), style));
            continue;
        }
        let mut chunk = String::new();
        let mut col = 0usize;
        for ch in full.chars() {
            let ch = if ch == '\t' { ' ' } else { ch };
            if col >= width {
                out.push((core::mem::take(&mut chunk), style));
                col = 0;
            }
            chunk.push(ch);
            col += 1;
        }
        if !chunk.is_empty() {
            out.push((chunk, style));
        }
    }
}
