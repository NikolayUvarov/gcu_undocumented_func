//! Protocol-agnostic full-screen `mind::tui` chat layout and state machine (`950-COM-0009`).
//! Shared foundation for `msg` (Stage 3 of `issues/950-our-own-micro-messenger.md`) and future full-screen TUI clients.

use crate::font16;
use crate::keys::{Code, Key};
use crate::tui::{Grid, Line, Rect, Theme};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const COMPOSE_MAX_BYTES: usize = 4096;
const PROMPT_MAX_CHARS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryMark {
    None,
    Delivered,
    Read,
}

impl DeliveryMark {
    pub fn suffix(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Delivered => " [delivered]",
            Self::Read => " [read]",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConvEntry {
    pub target: String,
    pub label: Option<String>,
    pub unread: usize,
}

impl ConvEntry {
    pub fn display_label(&self) -> &str {
        self.label.as_deref().unwrap_or(self.target.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMedia {
    pub file_id: String,
    pub default_name: String,
    pub tag: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatButton {
    pub number: usize,
    pub label: String,
    pub action: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMessage {
    pub seq: u64,
    pub sender: String,
    pub time_hm: String,
    pub text: String,
    pub mark: DeliveryMark,
    pub reply_to: Option<i64>,
    pub edited: bool,
    pub media: Vec<ChatMedia>,
    pub buttons: Vec<ChatButton>,
}

impl ChatMessage {
    pub fn simple(seq: u64, sender: String, time_hm: String, text: String, mark: DeliveryMark) -> Self {
        Self {
            seq,
            sender,
            time_hm,
            text,
            mark,
            reply_to: None,
            edited: false,
            media: Vec::new(),
            buttons: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatFocus {
    Conversations,
    Compose,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatPrompt {
    Search,
    OpenPeer,
    DownloadMedia { file_id: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatAction {
    None,
    SelectConversation(usize),
    OpenConversation(String),
    Send(String),
    SendDocument { path: String, caption: Option<String> },
    DownloadFile { file_id: String, dest_path: String },
    ActivateButton {
        msg_seq: u64,
        button_number: usize,
        action: String,
    },
    NextAccount,
    Refresh,
    Quit,
}

#[derive(Clone, Debug)]
struct RenderedLine {
    text: String,
    msg_seq: u64,
}

/// Replaces characters absent from MIND Core's 8x16 font (`font16::CODES`) with `<U+XXXX>` tags.
pub fn font_clean(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch == '\n' {
            out.push('\n');
            continue;
        }
        if ch.is_control() {
            out.push(' ');
            continue;
        }
        let code = ch as u32;
        let in_font = u16::try_from(code)
            .ok()
            .is_some_and(|u| font16::CODES.binary_search(&u).is_ok());
        if in_font {
            out.push(ch);
        } else {
            out.push_str(&format!("<U+{code:04X}>"));
        }
    }
    out
}

/// Formats a Unix epoch timestamp (seconds UTC) as `HH:MM`.
pub fn format_utc_hm(timestamp_s: u64) -> String {
    let secs_in_day = timestamp_s % 86_400;
    let hh = secs_in_day / 3600;
    let mm = (secs_in_day % 3600) / 60;
    format!("{hh:02}:{mm:02}")
}

pub struct ChatScreen {
    pub program_name: &'static str,
    pub slash_send_enabled: bool,
    pub multi_account_ctrl_n: bool,
    pub account_label: String,
    pub security_badge: String,
    pub conversations: Vec<ConvEntry>,
    pub selected_conv: usize,
    pub list_scroll: usize,
    pub messages: Vec<ChatMessage>,
    pub scroll_from_bottom: usize,
    pub viewport_h: usize,
    pub msg_wrap_w: usize,
    pub focus: ChatFocus,
    pub compose: String,
    pub search_query: String,
    pub search_hits: Vec<usize>,
    pub search_cursor: usize,
    pub prompt: Option<(ChatPrompt, String)>,
    pub status: String,
}

impl ChatScreen {
    pub fn new(account_label: String, security_badge: String) -> Self {
        Self::with_program("msg", true, account_label, security_badge)
    }

    pub fn with_program(
        program_name: &'static str,
        slash_send_enabled: bool,
        account_label: String,
        security_badge: String,
    ) -> Self {
        Self {
            program_name,
            slash_send_enabled,
            multi_account_ctrl_n: false,
            account_label,
            security_badge,
            conversations: Vec::new(),
            selected_conv: 0,
            list_scroll: 0,
            messages: Vec::new(),
            scroll_from_bottom: 0,
            viewport_h: 16,
            msg_wrap_w: 50,
            focus: ChatFocus::Conversations,
            compose: String::new(),
            search_query: String::new(),
            search_hits: Vec::new(),
            search_cursor: 0,
            prompt: None,
            status: String::from("Ready"),
        }
    }

    pub fn active_target(&self) -> Option<&str> {
        self.conversations
            .get(self.selected_conv)
            .map(|c| c.target.as_str())
    }

    pub fn active_label(&self) -> Option<&str> {
        self.conversations
            .get(self.selected_conv)
            .map(ConvEntry::display_label)
    }

    pub fn set_conversations(&mut self, list: Vec<ConvEntry>, keep_target: Option<&str>) {
        self.conversations = list;
        if let Some(t) = keep_target {
            if let Some(pos) = self.conversations.iter().position(|c| c.target == t) {
                self.selected_conv = pos;
            }
        }
        if self.selected_conv >= self.conversations.len() {
            self.selected_conv = self.conversations.len().saturating_sub(1);
        }
    }

    pub fn set_messages(&mut self, msgs: Vec<ChatMessage>, pin_to_bottom: bool) {
        self.messages = msgs;
        if pin_to_bottom {
            self.scroll_from_bottom = 0;
        }
        self.recompute_search_hits();
    }

    fn build_rendered_lines(&self, wrap_w: usize) -> Vec<RenderedLine> {
        let width = wrap_w.max(16);
        let mut out = Vec::new();
        for m in &self.messages {
            let clean_sender = font_clean(&m.sender);
            let clean_time = font_clean(&m.time_hm);
            let clean_body = font_clean(&m.text);
            let mut meta = String::new();
            if let Some(rep) = m.reply_to {
                meta.push_str(&format!(" (reply->#{rep})"));
            }
            if m.edited {
                meta.push_str(" (edited)");
            }
            let suffix = m.mark.suffix();
            let raw_paras: Vec<&str> = clean_body.split('\n').collect();
            for (p_idx, para) in raw_paras.iter().enumerate() {
                let prefix = if p_idx == 0 {
                    format!("#{} [{}] {}{meta}: ", m.seq, clean_time, clean_sender)
                } else {
                    String::from("    ")
                };
                let mut full = prefix;
                full.push_str(para);
                if p_idx + 1 == raw_paras.len() {
                    full.push_str(suffix);
                }
                let wrapped = wrap_plain_line(&full, width, "    ");
                for line in wrapped {
                    out.push(RenderedLine {
                        text: line,
                        msg_seq: m.seq,
                    });
                }
            }
            for med in &m.media {
                if med.tag.is_empty() {
                    continue;
                }
                let med_line = format!("    {}", font_clean(&med.tag));
                for line in wrap_plain_line(&med_line, width, "      ") {
                    out.push(RenderedLine {
                        text: line,
                        msg_seq: m.seq,
                    });
                }
            }
            if !m.buttons.is_empty() {
                let mut btn_line = String::from("    Buttons:");
                for b in &m.buttons {
                    btn_line.push_str(&format!(" [{}: {}]", b.number, font_clean(&b.label)));
                }
                for line in wrap_plain_line(&btn_line, width, "      ") {
                    out.push(RenderedLine {
                        text: line,
                        msg_seq: m.seq,
                    });
                }
            }
        }
        out
    }

    fn recompute_search_hits(&mut self) {
        self.search_hits.clear();
        if self.search_query.is_empty() {
            self.search_cursor = 0;
            return;
        }
        let needle = self.search_query.to_ascii_lowercase();
        let rendered = self.build_rendered_lines(self.msg_wrap_w);
        for (idx, line) in rendered.iter().enumerate() {
            if line.text.to_ascii_lowercase().contains(&needle) {
                self.search_hits.push(idx);
            }
        }
        if self.search_cursor >= self.search_hits.len() {
            self.search_cursor = self.search_hits.len().saturating_sub(1);
        }
    }

    fn jump_to_hit(&mut self, rendered_len: usize, hit_idx: usize) {
        let Some(&line_idx) = self.search_hits.get(hit_idx) else {
            return;
        };
        let vh = self.viewport_h.max(1);
        let max_top = rendered_len.saturating_sub(vh);
        let desired_top = line_idx.saturating_sub(vh / 2).min(max_top);
        self.scroll_from_bottom = max_top.saturating_sub(desired_top);
    }

    fn step_search(&mut self, next_older: bool) {
        let rendered = self.build_rendered_lines(self.msg_wrap_w);
        self.recompute_search_hits();
        if self.search_hits.is_empty() {
            self.status = format!("No match for '{}'", self.search_query);
            return;
        }
        if next_older {
            if self.search_cursor == 0 {
                self.search_cursor = self.search_hits.len() - 1;
            } else {
                self.search_cursor -= 1;
            }
        } else {
            self.search_cursor = (self.search_cursor + 1) % self.search_hits.len();
        }
        let hit = self.search_cursor;
        let seq = rendered
            .get(self.search_hits[hit])
            .map_or(0, |l| l.msg_seq);
        self.jump_to_hit(rendered.len(), hit);
        self.status = format!(
            "Match {}/{} for '{}' (#{seq})",
            hit + 1,
            self.search_hits.len(),
            self.search_query
        );
    }

    pub fn key(&mut self, key: Key) -> ChatAction {
        if let Some((kind, mut buf)) = self.prompt.take() {
            match key.code() {
                Code::Esc => {
                    self.status = String::from("Cancelled");
                    return ChatAction::None;
                }
                Code::Enter => match kind {
                    ChatPrompt::Search => {
                        self.search_query = buf.trim().into();
                        if self.search_query.is_empty() {
                            self.search_hits.clear();
                            self.status = String::from("Search cleared");
                        } else {
                            let rendered_len = self.build_rendered_lines(self.msg_wrap_w).len();
                            self.recompute_search_hits();
                            if self.search_hits.is_empty() {
                                self.status = format!("No match for '{}'", self.search_query);
                            } else {
                                self.search_cursor = self.search_hits.len() - 1;
                                let cur = self.search_cursor;
                                self.jump_to_hit(rendered_len, cur);
                                self.status = format!(
                                    "Match {}/{} for '{}'",
                                    cur + 1,
                                    self.search_hits.len(),
                                    self.search_query
                                );
                            }
                        }
                        return ChatAction::None;
                    }
                    ChatPrompt::OpenPeer => {
                        let target = String::from(buf.trim());
                        if target.is_empty() {
                            return ChatAction::None;
                        }
                        return ChatAction::OpenConversation(target);
                    }
                    ChatPrompt::DownloadMedia { file_id } => {
                        let dest_path = String::from(buf.trim());
                        if dest_path.is_empty() {
                            return ChatAction::None;
                        }
                        return ChatAction::DownloadFile { file_id, dest_path };
                    }
                },
                Code::Backspace => {
                    buf.pop();
                    self.prompt = Some((kind, buf));
                    return ChatAction::None;
                }
                _ => {
                    if let Some(ch) = key.text() {
                        if buf.chars().count() < PROMPT_MAX_CHARS {
                            buf.push(ch);
                        }
                    }
                    self.prompt = Some((kind, buf));
                    return ChatAction::None;
                }
            }
        }

        if key.is_ctrl('q') {
            return ChatAction::Quit;
        }
        if key.is_ctrl('o') {
            self.prompt = Some((ChatPrompt::OpenPeer, String::new()));
            return ChatAction::None;
        }
        if key.is_ctrl('f') {
            self.prompt = Some((ChatPrompt::Search, self.search_query.clone()));
            return ChatAction::None;
        }
        if key.is_ctrl('r') {
            return ChatAction::Refresh;
        }
        if self.multi_account_ctrl_n && key.is_ctrl('n') {
            return ChatAction::NextAccount;
        }

        match self.focus {
            ChatFocus::Conversations => self.key_conversations(key),
            ChatFocus::Compose => self.key_compose(key),
        }
    }

    fn key_conversations(&mut self, key: Key) -> ChatAction {
        match key.code() {
            Code::Up => {
                if self.selected_conv > 0 {
                    self.selected_conv -= 1;
                    self.scroll_from_bottom = 0;
                    return ChatAction::SelectConversation(self.selected_conv);
                }
                ChatAction::None
            }
            Code::Down => {
                if self.selected_conv + 1 < self.conversations.len() {
                    self.selected_conv += 1;
                    self.scroll_from_bottom = 0;
                    return ChatAction::SelectConversation(self.selected_conv);
                }
                ChatAction::None
            }
            Code::Enter | Code::Tab => {
                self.focus = ChatFocus::Compose;
                ChatAction::None
            }
            Code::PageUp => {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_add(self.viewport_h.max(1));
                ChatAction::None
            }
            Code::PageDown => {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_sub(self.viewport_h.max(1));
                ChatAction::None
            }
            Code::End => {
                self.scroll_from_bottom = 0;
                ChatAction::None
            }
            Code::Esc => ChatAction::Quit,
            _ => match key.latin() {
                Some('q') => ChatAction::Quit,
                Some('/') => {
                    self.prompt = Some((ChatPrompt::Search, self.search_query.clone()));
                    ChatAction::None
                }
                Some('n') => {
                    if !self.search_query.is_empty() {
                        self.step_search(true);
                    }
                    ChatAction::None
                }
                Some('N') => {
                    if !self.search_query.is_empty() {
                        self.step_search(false);
                    }
                    ChatAction::None
                }
                Some('o') => {
                    self.prompt = Some((ChatPrompt::OpenPeer, String::new()));
                    ChatAction::None
                }
                Some('d') => {
                    // Prefer a search-highlighted message's attachment if active, otherwise the newest attachment.
                    let searched_seq = if !self.search_hits.is_empty() {
                        let rendered = self.build_rendered_lines(self.msg_wrap_w);
                        self.search_hits
                            .get(self.search_cursor)
                            .and_then(|&idx| rendered.get(idx))
                            .map(|l| l.msg_seq)
                    } else {
                        None
                    };
                    let picked = searched_seq
                        .and_then(|seq| {
                            self.messages
                                .iter()
                                .find(|m| m.seq == seq)
                                .and_then(|m| m.media.last().map(|med| (m.seq, med)))
                        })
                        .or_else(|| {
                            self.messages
                                .iter()
                                .rev()
                                .find_map(|m| m.media.last().map(|med| (m.seq, med)))
                        });
                    if let Some((seq, med)) = picked {
                        if self.program_name == "msg" {
                            let safe_name = if med.default_name.is_empty() {
                                String::from("attachment.bin")
                            } else {
                                med.default_name.clone()
                            };
                            return ChatAction::DownloadFile {
                                file_id: med.file_id.clone(),
                                dest_path: format!("downloads/{seq}_{safe_name}"),
                            };
                        }
                        let def = if med.default_name.is_empty() {
                            String::from("ram:media.bin")
                        } else {
                            format!("ram:{}", med.default_name)
                        };
                        self.prompt = Some((
                            ChatPrompt::DownloadMedia {
                                file_id: med.file_id.clone(),
                            },
                            def,
                        ));
                    } else {
                        self.status = String::from("No media attachment in current chat to download");
                    }
                    ChatAction::None
                }
                Some(ch @ '1'..='9') => {
                    let num = (ch as u8 - b'0') as usize;
                    for m in self.messages.iter().rev() {
                        if let Some(b) = m.buttons.iter().find(|b| b.number == num) {
                            return ChatAction::ActivateButton {
                                msg_seq: m.seq,
                                button_number: b.number,
                                action: b.action.clone(),
                            };
                        }
                    }
                    ChatAction::None
                }
                Some('r') => ChatAction::Refresh,
                Some('k') => {
                    if self.selected_conv > 0 {
                        self.selected_conv -= 1;
                        self.scroll_from_bottom = 0;
                        return ChatAction::SelectConversation(self.selected_conv);
                    }
                    ChatAction::None
                }
                Some('j') => {
                    if self.selected_conv + 1 < self.conversations.len() {
                        self.selected_conv += 1;
                        self.scroll_from_bottom = 0;
                        return ChatAction::SelectConversation(self.selected_conv);
                    }
                    ChatAction::None
                }
                _ => ChatAction::None,
            },
        }
    }

    fn key_compose(&mut self, key: Key) -> ChatAction {
        if (key.code() == Code::Enter && key.shift()) || key.is_ctrl('n') {
            if self.compose.len() < COMPOSE_MAX_BYTES {
                self.compose.push('\n');
            } else {
                self.status = format!("{COMPOSE_MAX_BYTES}-byte message limit reached");
            }
            return ChatAction::None;
        }
        match key.code() {
            Code::Esc | Code::Tab => {
                self.focus = ChatFocus::Conversations;
                ChatAction::None
            }
            Code::Enter => {
                if self.compose.trim().is_empty() {
                    return ChatAction::None;
                }
                let text = core::mem::take(&mut self.compose);
                if self.slash_send_enabled {
                    let trimmed = text.trim();
                    if let Some(rest) = trimmed.strip_prefix("/send ") {
                        let rest = rest.trim();
                        if !rest.is_empty() {
                            let (path, caption) = match rest.split_once(char::is_whitespace) {
                                Some((p, c)) => {
                                    let ct = c.trim();
                                    (
                                        String::from(p),
                                        if ct.is_empty() { None } else { Some(String::from(ct)) },
                                    )
                                }
                                None => (String::from(rest), None),
                            };
                            return ChatAction::SendDocument { path, caption };
                        }
                    }
                }
                ChatAction::Send(text)
            }
            Code::Backspace => {
                self.compose.pop();
                ChatAction::None
            }
            Code::Up => {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_add(1);
                ChatAction::None
            }
            Code::Down => {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_sub(1);
                ChatAction::None
            }
            Code::PageUp => {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_add(self.viewport_h.max(1));
                ChatAction::None
            }
            Code::PageDown => {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_sub(self.viewport_h.max(1));
                ChatAction::None
            }
            Code::End if key.ctrl() => {
                self.scroll_from_bottom = 0;
                ChatAction::None
            }
            _ => {
                if let Some(ch) = key.text() {
                    if self.compose.len() + ch.len_utf8() <= COMPOSE_MAX_BYTES {
                        self.compose.push(ch);
                    } else {
                        self.status = format!("{COMPOSE_MAX_BYTES}-byte message limit reached");
                    }
                }
                ChatAction::None
            }
        }
    }

    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
        let area = grid.area();
        let (w, h) = (area.w, area.h);
        grid.clear(theme.panel);
        if w < 30 || h < 8 {
            return None;
        }

        // Row 0: account title + Stage 1 security disclaimer (MC-12.3).
        grid.fill(Rect::new(0, 0, w, 1), ' ', theme.header);
        let badge = format!(" [{}] ", font_clean(&self.security_badge));
        let title = format!(" {}: {}", self.program_name, font_clean(&self.account_label));
        let room = w.saturating_sub(badge.chars().count());
        grid.text_max(0, 0, &title, room, theme.header);
        grid.text_right(w, 0, &badge, theme.header);

        // Split pane geometry (rows 1..h-3).
        let pane_h = h - 4;
        let left_w = (w / 3).clamp(18, 28).min(w.saturating_sub(16));
        let right_w = w - left_w;
        let left_rect = Rect::new(0, 1, left_w, pane_h);
        let right_rect = Rect::new(left_w, 1, right_w, pane_h);

        let left_frame_style = if self.focus == ChatFocus::Conversations {
            theme.header
        } else {
            theme.frame
        };
        let right_frame_style = if self.focus == ChatFocus::Compose {
            theme.header
        } else {
            theme.frame
        };
        grid.frame_titled(left_rect, Line::Single, "Chats", left_frame_style, left_frame_style);

        let conv_title = match self.active_label() {
            Some(t) if !self.search_query.is_empty() => {
                format!("{} [find: {}]", font_clean(t), font_clean(&self.search_query))
            }
            Some(t) => font_clean(t),
            None => String::from("(no conversation)"),
        };
        grid.frame_titled(right_rect, Line::Single, &conv_title, right_frame_style, right_frame_style);

        // Left pane: selectable conversation list with unread counts.
        let left_in = left_rect.inner();
        if left_in.h > 0 && left_in.w > 0 {
            if self.selected_conv < self.list_scroll {
                self.list_scroll = self.selected_conv;
            } else if self.selected_conv >= self.list_scroll + left_in.h {
                self.list_scroll = self.selected_conv + 1 - left_in.h;
            }
            if self.conversations.is_empty() {
                grid.text_max(left_in.x, left_in.y, "(press 'o' to open)", left_in.w, theme.dim);
            } else {
                for row in 0..left_in.h {
                    let idx = self.list_scroll + row;
                    let Some(entry) = self.conversations.get(idx) else {
                        break;
                    };
                    let is_sel = idx == self.selected_conv;
                    let row_style = if is_sel { theme.selected } else { theme.panel };
                    grid.fill(Rect::new(left_in.x, left_in.y + row, left_in.w, 1), ' ', row_style);
                    let badge_str = if entry.unread > 0 {
                        format!("[{}]", entry.unread)
                    } else {
                        String::new()
                    };
                    let name_room = left_in.w.saturating_sub(badge_str.chars().count() + 1);
                    let clean_name = font_clean(entry.display_label());
                    grid.text_max(left_in.x, left_in.y + row, &clean_name, name_room, row_style);
                    if !badge_str.is_empty() {
                        let b_style = if is_sel { theme.selected } else { theme.marked };
                        grid.text_right(left_in.right(), left_in.y + row, &badge_str, b_style);
                    }
                }
            }
        }

        // Right pane: scrollable conversation message history (newest at bottom).
        let right_in = right_rect.inner();
        self.viewport_h = right_in.h.max(1);
        self.msg_wrap_w = right_in.w.max(16);
        let rendered = self.build_rendered_lines(self.msg_wrap_w);
        let max_scroll = rendered.len().saturating_sub(self.viewport_h);
        if self.scroll_from_bottom > max_scroll {
            self.scroll_from_bottom = max_scroll;
        }
        let top_idx = max_scroll - self.scroll_from_bottom;
        let search_lower = (!self.search_query.is_empty()).then(|| self.search_query.to_ascii_lowercase());

        if right_in.h > 0 && right_in.w > 0 {
            if rendered.is_empty() {
                grid.text_max(
                    right_in.x,
                    right_in.y,
                    "(no messages yet — press Enter to compose)",
                    right_in.w,
                    theme.dim,
                );
            } else {
                for row in 0..right_in.h {
                    let Some(line) = rendered.get(top_idx + row) else {
                        break;
                    };
                    let is_hit = search_lower
                        .as_ref()
                        .is_some_and(|q| line.text.to_ascii_lowercase().contains(q));
                    let st = if is_hit { theme.marked } else { theme.panel };
                    grid.text_max(right_in.x, right_in.y + row, &line.text, right_in.w, st);
                }
            }
        }

        // Row h - 3: compose line or modal search / open-conversation prompt.
        let compose_y = h - 3;
        let mut cursor = None;
        if let Some((ref kind, ref buf)) = self.prompt {
            grid.fill(Rect::new(0, compose_y, w, 1), ' ', theme.input);
            let prefix = match kind {
                ChatPrompt::Search => " Find in conversation: ",
                ChatPrompt::OpenPeer => " Open chat / peer: ",
                ChatPrompt::DownloadMedia { .. } => " Save media to (ram: or data/): ",
            };
            let clean_buf = font_clean(buf);
            let p_len = prefix.chars().count();
            let avail = w.saturating_sub(p_len + 1);
            let tail: String = clean_buf
                .chars()
                .skip(clean_buf.chars().count().saturating_sub(avail))
                .collect();
            let x0 = grid.text_max(0, compose_y, prefix, w, theme.input);
            let x1 = x0 + grid.text_max(x0, compose_y, &tail, w.saturating_sub(x0), theme.input);
            cursor = Some((x1.min(w - 1), compose_y));
        } else {
            let comp_style = if self.focus == ChatFocus::Compose {
                theme.input
            } else {
                theme.panel
            };
            grid.fill(Rect::new(0, compose_y, w, 1), ' ', comp_style);
            let target_hint = self.active_label().unwrap_or("—");
            let prefix = format!(" [{}] > ", font_clean(target_hint));
            let preview = font_clean(&self.compose).replace('\n', "\\n");
            let p_len = prefix.chars().count();
            let avail = w.saturating_sub(p_len + 1);
            let tail: String = preview
                .chars()
                .skip(preview.chars().count().saturating_sub(avail))
                .collect();
            let x0 = grid.text_max(0, compose_y, &prefix, w, comp_style);
            let x1 = x0 + grid.text_max(x0, compose_y, &tail, w.saturating_sub(x0), comp_style);
            if self.focus == ChatFocus::Compose {
                cursor = Some((x1.min(w - 1), compose_y));
            }
        }

        // Row h - 2: status bar.
        grid.fill(Rect::new(0, h - 2, w, 1), ' ', theme.status);
        let scroll_note = if self.scroll_from_bottom > 0 {
            format!(" [scrolled +{}]", self.scroll_from_bottom)
        } else {
            String::new()
        };
        let status_line = format!(" {}{}", font_clean(&self.status), scroll_note);
        grid.text_max(0, h - 2, &status_line, w, theme.status);

        // Row h - 1: key bar.
        grid.fill(Rect::new(0, h - 1, w, 1), ' ', theme.fkey_label);
        let hints = if self.prompt.is_some() {
            " Enter confirm  Esc cancel  Backspace erase"
        } else if self.focus == ChatFocus::Compose {
            if self.slash_send_enabled {
                " Enter send (/send <path> file)  Shift+Enter newline  Esc/Tab chats  ↑↓ scroll"
            } else {
                " Enter send  Shift+Enter newline  Esc/Tab chats  ↑↓/PgUp/PgDn scroll  Ctrl+F find"
            }
        } else if self.slash_send_enabled {
            if self.multi_account_ctrl_n {
                " ↑↓ chat  Enter compose  Ctrl+N account  1-9 btn  d download  / find  o open  r sync  q quit"
            } else {
                " ↑↓ chat  Enter compose  1-9 button  d download  / find (n/N)  o open chat  r sync  q quit"
            }
        } else {
            " ↑↓ select chat  Enter compose  / find (n/N)  o open peer/#room  r refresh  q quit"
        };
        grid.text_max(0, h - 1, hints, w, theme.fkey_label);
        cursor
    }
}

fn wrap_plain_line(line: &str, width: usize, cont_indent: &str) -> Vec<String> {
    if line.chars().count() <= width {
        return alloc::vec![String::from(line)];
    }
    let mut out = Vec::new();
    let mut current = String::new();
    let mut col = 0usize;
    for word in line.split(' ') {
        let wlen = word.chars().count();
        if col == 0 {
            if wlen <= width {
                current.push_str(word);
                col = wlen;
            } else {
                for ch in word.chars() {
                    current.push(ch);
                    col += 1;
                    if col >= width {
                        out.push(core::mem::take(&mut current));
                        current.push_str(cont_indent);
                        col = cont_indent.chars().count();
                    }
                }
            }
        } else if col + 1 + wlen <= width {
            current.push(' ');
            current.push_str(word);
            col += 1 + wlen;
        } else {
            out.push(core::mem::take(&mut current));
            current.push_str(cont_indent);
            col = cont_indent.chars().count();
            if col + wlen <= width {
                current.push_str(word);
                col += wlen;
            } else {
                for ch in word.chars() {
                    current.push(ch);
                    col += 1;
                    if col >= width {
                        out.push(core::mem::take(&mut current));
                        current.push_str(cont_indent);
                        col = cont_indent.chars().count();
                    }
                }
            }
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}
