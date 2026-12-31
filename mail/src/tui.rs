//! Pure `no_std` full-screen `mind::tui` mutt-manner interface for `mail` (`261-COM-0011`).
//! Provides folder list with unread counts, `References`/`In-Reply-To` envelope threading, safe message reader,
//! attachment save prompt, built-in compose/reply editor, and bounded `SLOT_OWN` offline cache codecs.

use crate::font16;
use crate::keys::{Code, Key};
use crate::tui::{Grid, Line, Rect, Theme};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const BODY_MAX_BYTES: usize = 65_536;
const HEADER_INPUT_MAX: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderEntry {
    pub name: String,
    pub special_use: String,
    pub total: u32,
    pub unseen: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvelopeRow {
    pub uid: u32,
    pub seen: bool,
    pub flagged: bool,
    pub answered: bool,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub message_id: String,
    pub in_reply_to: String,
    pub size: u64,
}

impl EnvelopeRow {
    pub fn flags_tag(&self) -> String {
        let n = if self.seen { ' ' } else { 'N' };
        let f = if self.flagged { '*' } else { ' ' };
        let r = if self.answered { 'r' } else { ' ' };
        format!("[{n}{f}{r}]")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadedItem {
    pub row_idx: usize,
    pub depth: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedMail {
    pub folder: String,
    pub uid: u32,
    pub from: String,
    pub reply_addr: String,
    pub to: String,
    pub cc: String,
    pub date: String,
    pub subject: String,
    pub message_id: String,
    pub references: Vec<String>,
    pub remote_images_blocked: usize,
    pub body_from_html: bool,
    pub body_text: String,
    pub attachments: Vec<(String, String, usize)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftMail {
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub attach_path: String,
    pub body: String,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub reply_source: Option<(String, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexFocus {
    Envelopes,
    Folders,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailMode {
    Index,
    Reader,
    Compose,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MailPrompt {
    Search,
    MoveTo { uid: u32, return_to_index: bool },
    SaveAttachment { uid: u32, att_index: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MailAction {
    None,
    Quit,
    SelectFolder(String),
    RefreshFolder,
    OpenMessage { folder: String, uid: u32 },
    StartReply { folder: String, uid: u32 },
    ToggleFlagged {
        folder: String,
        uid: u32,
        set_flagged: bool,
    },
    MoveMessage {
        folder: String,
        uid: u32,
        dest_folder: String,
    },
    SaveAttachment {
        folder: String,
        uid: u32,
        att_index: usize,
        dest_path: String,
    },
    SendDraft(DraftMail),
    SaveDraft(DraftMail),
}

/// Replaces characters outside MIND Core's 8x16 font (`font16::CODES`) with `<U+XXXX>` tags.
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

fn normalize_msg_id(raw: &str) -> String {
    let t = raw.trim();
    if let (Some(lt), Some(gt)) = (t.find('<'), t.rfind('>')) {
        if lt < gt {
            return String::from(&t[lt..=gt]);
        }
    }
    String::from(t)
}

pub fn strip_re_prefix(subject: &str) -> &str {
    let mut s = subject.trim();
    loop {
        if s.get(..3).is_some_and(|start| start.eq_ignore_ascii_case("re:")) {
            s = s[3..].trim_start();
        } else {
            return s;
        }
    }
}

/// Threads envelopes by `In-Reply-To` -> `Message-ID` (with `Re:` normalized subject fallback), cycle-safe (`MC-11.5`).
pub fn thread_envelopes(rows: &[EnvelopeRow]) -> Vec<ThreadedItem> {
    let n = rows.len();
    let mut parent: Vec<Option<usize>> = alloc::vec![None; n];
    let norm_ids: Vec<String> = rows.iter().map(|r| normalize_msg_id(&r.message_id)).collect();

    for i in 0..n {
        let irt = normalize_msg_id(&rows[i].in_reply_to);
        if !irt.is_empty() {
            if let Some(p) = (0..n).find(|&j| j != i && !norm_ids[j].is_empty() && norm_ids[j] == irt) {
                parent[i] = Some(p);
                continue;
            }
        }
        let raw_subj = rows[i].subject.trim();
        let base = strip_re_prefix(raw_subj);
        if base.len() < raw_subj.len() && !base.is_empty() {
            if let Some(p) = (0..i)
                .rev()
                .find(|&j| strip_re_prefix(&rows[j].subject).eq_ignore_ascii_case(base))
            {
                parent[i] = Some(p);
            }
        }
    }

    // Break any cycle (`MC-11.5`).
    for start in 0..n {
        let mut cur = parent[start];
        let mut steps = 0usize;
        while let Some(p) = cur {
            if p == start || steps >= n {
                parent[start] = None;
                break;
            }
            cur = parent[p];
            steps += 1;
        }
    }

    let mut out = Vec::with_capacity(n);
    let mut emitted = alloc::vec![false; n];
    fn emit_subtree(
        idx: usize,
        depth: usize,
        parent: &[Option<usize>],
        emitted: &mut [bool],
        out: &mut Vec<ThreadedItem>,
    ) {
        if emitted[idx] {
            return;
        }
        emitted[idx] = true;
        out.push(ThreadedItem {
            row_idx: idx,
            depth: depth.min(6),
        });
        for child in 0..parent.len() {
            if parent[child] == Some(idx) {
                emit_subtree(child, depth + 1, parent, emitted, out);
            }
        }
    }

    for i in 0..n {
        if parent[i].is_none() {
            emit_subtree(i, 0, &parent, &mut emitted, &mut out);
        }
    }
    for i in 0..n {
        if !emitted[i] {
            emit_subtree(i, 0, &parent, &mut emitted, &mut out);
        }
    }
    out
}

fn esc_cache(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "")
}

fn unesc_cache(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(o) => {
                    out.push('\\');
                    out.push(o);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Encodes an envelope list into a bounded `<= 15 KiB` offline cache record for `SLOT_OWN`.
pub fn encode_envelopes_cache(rows: &[EnvelopeRow]) -> String {
    let start = rows.len().saturating_sub(64);
    let mut out = String::new();
    for r in &rows[start..] {
        let line = format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            r.uid,
            r.seen as u8,
            r.flagged as u8,
            r.answered as u8,
            r.size,
            esc_cache(&r.from),
            esc_cache(&r.subject),
            esc_cache(&r.date),
            esc_cache(&r.message_id),
            esc_cache(&r.in_reply_to),
        );
        if out.len() + line.len() > 15_360 {
            break;
        }
        out.push_str(&line);
    }
    out
}

pub fn decode_envelopes_cache(raw: &str) -> Vec<EnvelopeRow> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() < 10 {
            continue;
        }
        let Ok(uid) = p[0].parse::<u32>() else { continue };
        let Ok(size) = p[4].parse::<u64>() else { continue };
        out.push(EnvelopeRow {
            uid,
            seen: p[1] == "1",
            flagged: p[2] == "1",
            answered: p[3] == "1",
            size,
            from: unesc_cache(p[5]),
            subject: unesc_cache(p[6]),
            date: unesc_cache(p[7]),
            message_id: unesc_cache(p[8]),
            in_reply_to: unesc_cache(p[9]),
        });
    }
    out
}

pub fn build_reply_draft(msg: &LoadedMail) -> DraftMail {
    let base = strip_re_prefix(&msg.subject);
    let subject = if base.is_empty() {
        String::from("Re: (no subject)")
    } else {
        format!("Re: {base}")
    };
    let mut refs = msg.references.clone();
    if !msg.message_id.is_empty() && !refs.iter().any(|r| r == &msg.message_id) {
        refs.push(msg.message_id.clone());
    }
    let in_reply_to = (!msg.message_id.is_empty()).then(|| msg.message_id.clone());
    let mut quoted = String::new();
    if !msg.date.is_empty() {
        quoted.push_str(&format!("On {}, {} wrote:\n", msg.date, msg.from));
    } else {
        quoted.push_str(&format!("{} wrote:\n", msg.from));
    }
    for line in msg.body_text.lines().take(64) {
        quoted.push_str("> ");
        quoted.push_str(line);
        quoted.push('\n');
    }
    quoted.push('\n');
    DraftMail {
        to: msg.reply_addr.clone(),
        cc: String::new(),
        subject,
        attach_path: String::new(),
        body: quoted,
        in_reply_to,
        references: refs,
        reply_source: Some((msg.folder.clone(), msg.uid)),
    }
}

pub struct MailScreen {
    pub account_label: String,
    pub security_badge: String,
    pub mode: MailMode,
    pub index_focus: IndexFocus,
    pub folders: Vec<FolderEntry>,
    pub active_folder: String,
    pub folder_cursor: usize,
    pub folder_scroll: usize,
    pub envelopes: Vec<EnvelopeRow>,
    pub threaded: Vec<ThreadedItem>,
    pub selected_thread: usize,
    pub env_scroll: usize,
    pub env_viewport_h: usize,
    pub reader: Option<LoadedMail>,
    pub reader_scroll: usize,
    pub reader_viewport_h: usize,
    pub reader_wrap_w: usize,
    pub compose: Option<DraftMail>,
    pub compose_field: usize, // 0=To, 1=Cc, 2=Subject, 3=Attach, 4=Body
    pub compose_return: MailMode,
    pub compose_sent_lock: bool,
    pub compose_scroll: usize,
    pub search_query: String,
    pub prompt: Option<(MailPrompt, String)>,
    pub status: String,
}

impl MailScreen {
    pub fn new(account_label: String, security_badge: String) -> Self {
        Self {
            account_label,
            security_badge,
            mode: MailMode::Index,
            index_focus: IndexFocus::Envelopes,
            folders: Vec::new(),
            active_folder: String::from("INBOX"),
            folder_cursor: 0,
            folder_scroll: 0,
            envelopes: Vec::new(),
            threaded: Vec::new(),
            selected_thread: 0,
            env_scroll: 0,
            env_viewport_h: 16,
            reader: None,
            reader_scroll: 0,
            reader_viewport_h: 18,
            reader_wrap_w: 74,
            compose: None,
            compose_field: 0,
            compose_return: MailMode::Index,
            compose_sent_lock: false,
            compose_scroll: 0,
            search_query: String::new(),
            prompt: None,
            status: String::from("Ready"),
        }
    }

    pub fn set_folders(&mut self, list: Vec<FolderEntry>, active: &str) {
        self.active_folder = String::from(active);
        self.folders = list;
        if let Some(pos) = self.folders.iter().position(|f| f.name == active) {
            self.folder_cursor = pos;
        } else if self.folder_cursor >= self.folders.len() {
            self.folder_cursor = self.folders.len().saturating_sub(1);
        }
    }

    pub fn set_envelopes(&mut self, rows: Vec<EnvelopeRow>, keep_uid: Option<u32>) {
        self.threaded = thread_envelopes(&rows);
        self.envelopes = rows;
        if let Some(uid) = keep_uid {
            if let Some(pos) = self
                .threaded
                .iter()
                .position(|ti| self.envelopes[ti.row_idx].uid == uid)
            {
                self.selected_thread = pos;
            }
        }
        if self.selected_thread >= self.threaded.len() {
            self.selected_thread = self.threaded.len().saturating_sub(1);
        }
    }

    pub fn selected_envelope(&self) -> Option<&EnvelopeRow> {
        let ti = self.threaded.get(self.selected_thread)?;
        self.envelopes.get(ti.row_idx)
    }

    pub fn open_reader(&mut self, msg: LoadedMail) {
        for r in &mut self.envelopes {
            if r.uid == msg.uid && msg.folder == self.active_folder {
                r.seen = true;
            }
        }
        self.reader = Some(msg);
        self.reader_scroll = 0;
        self.mode = MailMode::Reader;
    }

    pub fn open_compose(&mut self, draft: DraftMail, start_in_body: bool) {
        self.compose_return = if self.mode == MailMode::Compose {
            self.compose_return
        } else {
            self.mode
        };
        self.compose_field = if start_in_body { 4 } else { 0 };
        self.compose_sent_lock = false;
        self.compose_scroll = 0;
        self.compose = Some(draft);
        self.mode = MailMode::Compose;
    }

    pub fn finish_compose(&mut self) {
        self.compose = None;
        self.compose_sent_lock = false;
        self.mode = self.compose_return;
    }

    fn build_reader_lines(&self, msg: &LoadedMail, wrap_w: usize) -> Vec<String> {
        let w = wrap_w.max(24);
        let mut lines = Vec::new();
        lines.push(format!("From:    {}", font_clean(&msg.from)));
        if !msg.to.is_empty() {
            lines.push(format!("To:      {}", font_clean(&msg.to)));
        }
        if !msg.cc.is_empty() {
            lines.push(format!("Cc:      {}", font_clean(&msg.cc)));
        }
        if !msg.date.is_empty() {
            lines.push(format!("Date:    {}", font_clean(&msg.date)));
        }
        lines.push(format!(
            "Subject: {}",
            if msg.subject.is_empty() {
                String::from("(no subject)")
            } else {
                font_clean(&msg.subject)
            }
        ));
        if !msg.message_id.is_empty() {
            lines.push(format!("Msg-ID:  {}", font_clean(&msg.message_id)));
        }
        if msg.remote_images_blocked > 0 {
            lines.push(format!(
                "[privacy: {} remote image(s) blocked — never fetched]",
                msg.remote_images_blocked
            ));
        }
        if msg.body_from_html {
            lines.push(String::from("[content: HTML reduced to safe plain text]"));
        }
        lines.push(core::iter::repeat('─').take(w.min(72)).collect());

        let clean_body = font_clean(&msg.body_text);
        for raw_line in clean_body.split('\n') {
            lines.extend(wrap_plain(raw_line, w));
        }

        if !msg.attachments.is_empty() {
            lines.push(String::new());
            for (idx, (fname, mtype, sz)) in msg.attachments.iter().enumerate() {
                lines.push(format!(
                    "[Attachment #{}: {} ({}, {sz} bytes) — press 's' to save]",
                    idx + 1,
                    font_clean(fname),
                    font_clean(mtype),
                ));
            }
        }
        lines
    }

    fn step_search(&mut self, forward: bool) {
        if self.search_query.is_empty() {
            return;
        }
        let needle = self.search_query.to_ascii_lowercase();
        match self.mode {
            MailMode::Index => {
                let total = self.threaded.len();
                if total == 0 {
                    self.status = format!("No match for '{}'", self.search_query);
                    return;
                }
                for step in 1..=total {
                    let idx = if forward {
                        (self.selected_thread + step) % total
                    } else {
                        (self.selected_thread + total - (step % total)) % total
                    };
                    let r = &self.envelopes[self.threaded[idx].row_idx];
                    if r.subject.to_ascii_lowercase().contains(&needle)
                        || r.from.to_ascii_lowercase().contains(&needle)
                    {
                        self.selected_thread = idx;
                        self.status = format!("Match for '{}' at UID {}", self.search_query, r.uid);
                        return;
                    }
                }
                self.status = format!("No match for '{}'", self.search_query);
            }
            MailMode::Reader => {
                let Some(ref msg) = self.reader else { return };
                let lines = self.build_reader_lines(msg, self.reader_wrap_w);
                if lines.is_empty() {
                    return;
                }
                let total = lines.len();
                let start = self.reader_scroll.min(total - 1);
                for step in 1..=total {
                    let idx = if forward {
                        (start + step) % total
                    } else {
                        (start + total - (step % total)) % total
                    };
                    if lines[idx].to_ascii_lowercase().contains(&needle) {
                        self.reader_scroll = idx;
                        self.status = format!("Match for '{}' on line {}", self.search_query, idx + 1);
                        return;
                    }
                }
                self.status = format!("No match for '{}'", self.search_query);
            }
            MailMode::Compose => {}
        }
    }

    pub fn key(&mut self, key: Key) -> MailAction {
        if let Some((kind, mut buf)) = self.prompt.take() {
            match key.code() {
                Code::Esc => {
                    self.status = String::from("Cancelled");
                    return MailAction::None;
                }
                Code::Enter => match kind {
                    MailPrompt::Search => {
                        self.search_query = String::from(buf.trim());
                        if self.search_query.is_empty() {
                            self.status = String::from("Search cleared");
                        } else {
                            // Check current item first, else step forward.
                            if self.mode == MailMode::Index {
                                self.selected_thread = self.threaded.len().saturating_sub(1);
                            } else if self.mode == MailMode::Reader {
                                self.reader_scroll = 0;
                            }
                            self.step_search(true);
                        }
                        return MailAction::None;
                    }
                    MailPrompt::MoveTo { uid, return_to_index } => {
                        let dest = String::from(buf.trim());
                        if dest.is_empty() {
                            return MailAction::None;
                        }
                        if return_to_index {
                            self.mode = MailMode::Index;
                        }
                        return MailAction::MoveMessage {
                            folder: self.active_folder.clone(),
                            uid,
                            dest_folder: dest,
                        };
                    }
                    MailPrompt::SaveAttachment { uid, att_index } => {
                        let dest = String::from(buf.trim());
                        if dest.is_empty() {
                            return MailAction::None;
                        }
                        return MailAction::SaveAttachment {
                            folder: self.active_folder.clone(),
                            uid,
                            att_index,
                            dest_path: dest,
                        };
                    }
                },
                Code::Backspace => {
                    buf.pop();
                    self.prompt = Some((kind, buf));
                    return MailAction::None;
                }
                _ => {
                    if let Some(ch) = key.text() {
                        if buf.chars().count() < HEADER_INPUT_MAX {
                            buf.push(ch);
                        }
                    }
                    self.prompt = Some((kind, buf));
                    return MailAction::None;
                }
            }
        }

        match self.mode {
            MailMode::Index => self.key_index(key),
            MailMode::Reader => self.key_reader(key),
            MailMode::Compose => self.key_compose(key),
        }
    }

    fn key_index(&mut self, key: Key) -> MailAction {
        if key.is_ctrl('q') {
            return MailAction::Quit;
        }
        if key.is_ctrl('r') {
            return MailAction::RefreshFolder;
        }
        if key.code() == Code::Tab {
            self.index_focus = match self.index_focus {
                IndexFocus::Envelopes => IndexFocus::Folders,
                IndexFocus::Folders => IndexFocus::Envelopes,
            };
            return MailAction::None;
        }

        if self.index_focus == IndexFocus::Folders {
            return match key.code() {
                Code::Up => {
                    self.folder_cursor = self.folder_cursor.saturating_sub(1);
                    MailAction::None
                }
                Code::Down => {
                    if self.folder_cursor + 1 < self.folders.len() {
                        self.folder_cursor += 1;
                    }
                    MailAction::None
                }
                Code::Enter => {
                    self.index_focus = IndexFocus::Envelopes;
                    if let Some(f) = self.folders.get(self.folder_cursor) {
                        return MailAction::SelectFolder(f.name.clone());
                    }
                    MailAction::None
                }
                Code::Esc => {
                    self.index_focus = IndexFocus::Envelopes;
                    MailAction::None
                }
                _ => match key.latin() {
                    Some('k') => {
                        self.folder_cursor = self.folder_cursor.saturating_sub(1);
                        MailAction::None
                    }
                    Some('j') => {
                        if self.folder_cursor + 1 < self.folders.len() {
                            self.folder_cursor += 1;
                        }
                        MailAction::None
                    }
                    Some('q') => MailAction::Quit,
                    _ => MailAction::None,
                },
            };
        }

        match key.code() {
            Code::Up => {
                self.selected_thread = self.selected_thread.saturating_sub(1);
                MailAction::None
            }
            Code::Down => {
                if self.selected_thread + 1 < self.threaded.len() {
                    self.selected_thread += 1;
                }
                MailAction::None
            }
            Code::PageUp => {
                self.selected_thread = self.selected_thread.saturating_sub(self.env_viewport_h.max(1));
                MailAction::None
            }
            Code::PageDown => {
                let max_i = self.threaded.len().saturating_sub(1);
                self.selected_thread = (self.selected_thread + self.env_viewport_h.max(1)).min(max_i);
                MailAction::None
            }
            Code::Enter => {
                if let Some(env) = self.selected_envelope() {
                    return MailAction::OpenMessage {
                        folder: self.active_folder.clone(),
                        uid: env.uid,
                    };
                }
                MailAction::None
            }
            Code::Esc => MailAction::Quit,
            _ => match key.latin() {
                Some('q') => MailAction::Quit,
                Some('k') => {
                    self.selected_thread = self.selected_thread.saturating_sub(1);
                    MailAction::None
                }
                Some('j') => {
                    if self.selected_thread + 1 < self.threaded.len() {
                        self.selected_thread += 1;
                    }
                    MailAction::None
                }
                Some('g') => {
                    self.index_focus = IndexFocus::Folders;
                    MailAction::None
                }
                Some('u') => MailAction::RefreshFolder,
                Some('c') => {
                    self.open_compose(
                        DraftMail {
                            to: String::new(),
                            cc: String::new(),
                            subject: String::new(),
                            attach_path: String::new(),
                            body: String::new(),
                            in_reply_to: None,
                            references: Vec::new(),
                            reply_source: None,
                        },
                        false,
                    );
                    MailAction::None
                }
                Some('r') => {
                    if let Some(env) = self.selected_envelope() {
                        return MailAction::StartReply {
                            folder: self.active_folder.clone(),
                            uid: env.uid,
                        };
                    }
                    MailAction::None
                }
                Some('f') => {
                    if let Some(env) = self.selected_envelope() {
                        return MailAction::ToggleFlagged {
                            folder: self.active_folder.clone(),
                            uid: env.uid,
                            set_flagged: !env.flagged,
                        };
                    }
                    MailAction::None
                }
                Some('d') => {
                    if let Some(env) = self.selected_envelope() {
                        return MailAction::MoveMessage {
                            folder: self.active_folder.clone(),
                            uid: env.uid,
                            dest_folder: String::from("Trash"),
                        };
                    }
                    MailAction::None
                }
                Some('m') => {
                    if let Some(env) = self.selected_envelope() {
                        self.prompt = Some((
                            MailPrompt::MoveTo {
                                uid: env.uid,
                                return_to_index: false,
                            },
                            String::from("Archive"),
                        ));
                    }
                    MailAction::None
                }
                Some('/') => {
                    self.prompt = Some((MailPrompt::Search, self.search_query.clone()));
                    MailAction::None
                }
                Some('n') => {
                    self.step_search(true);
                    MailAction::None
                }
                Some('N') => {
                    self.step_search(false);
                    MailAction::None
                }
                _ => MailAction::None,
            },
        }
    }

    fn key_reader(&mut self, key: Key) -> MailAction {
        if key.is_ctrl('q') {
            self.mode = MailMode::Index;
            return MailAction::None;
        }
        match key.code() {
            Code::Esc | Code::Left => {
                self.mode = MailMode::Index;
                MailAction::None
            }
            Code::Up => {
                self.reader_scroll = self.reader_scroll.saturating_sub(1);
                MailAction::None
            }
            Code::Down => {
                self.reader_scroll = self.reader_scroll.saturating_add(1);
                MailAction::None
            }
            Code::PageUp => {
                self.reader_scroll = self.reader_scroll.saturating_sub(self.reader_viewport_h.max(1));
                MailAction::None
            }
            Code::PageDown => {
                self.reader_scroll = self.reader_scroll.saturating_add(self.reader_viewport_h.max(1));
                MailAction::None
            }
            _ => match key.latin() {
                Some('q') => {
                    self.mode = MailMode::Index;
                    MailAction::None
                }
                Some('k') => {
                    self.reader_scroll = self.reader_scroll.saturating_sub(1);
                    MailAction::None
                }
                Some('j' | ' ') => {
                    self.reader_scroll = self.reader_scroll.saturating_add(1);
                    MailAction::None
                }
                Some('r') => {
                    if let Some(ref msg) = self.reader {
                        let draft = build_reply_draft(msg);
                        self.open_compose(draft, true);
                    }
                    MailAction::None
                }
                Some('c') => {
                    self.open_compose(
                        DraftMail {
                            to: String::new(),
                            cc: String::new(),
                            subject: String::new(),
                            attach_path: String::new(),
                            body: String::new(),
                            in_reply_to: None,
                            references: Vec::new(),
                            reply_source: None,
                        },
                        false,
                    );
                    MailAction::None
                }
                Some('s') => {
                    if let Some(ref msg) = self.reader {
                        if let Some((fname, _, _)) = msg.attachments.first() {
                            let clean: String = fname
                                .chars()
                                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                                .take(48)
                                .collect();
                            let def = if clean.is_empty() {
                                String::from("ram:attachment.bin")
                            } else {
                                format!("ram:{clean}")
                            };
                            self.prompt = Some((
                                MailPrompt::SaveAttachment {
                                    uid: msg.uid,
                                    att_index: 0,
                                },
                                def,
                            ));
                        } else {
                            self.status = String::from("Message has no attachments");
                        }
                    }
                    MailAction::None
                }
                Some('f') => {
                    if let Some(ref msg) = self.reader {
                        let cur_flagged = self
                            .envelopes
                            .iter()
                            .find(|e| e.uid == msg.uid)
                            .is_some_and(|e| e.flagged);
                        return MailAction::ToggleFlagged {
                            folder: msg.folder.clone(),
                            uid: msg.uid,
                            set_flagged: !cur_flagged,
                        };
                    }
                    MailAction::None
                }
                Some('d') => {
                    if let Some(ref msg) = self.reader {
                        let folder = msg.folder.clone();
                        let uid = msg.uid;
                        self.mode = MailMode::Index;
                        return MailAction::MoveMessage {
                            folder,
                            uid,
                            dest_folder: String::from("Trash"),
                        };
                    }
                    MailAction::None
                }
                Some('m') => {
                    if let Some(ref msg) = self.reader {
                        self.prompt = Some((
                            MailPrompt::MoveTo {
                                uid: msg.uid,
                                return_to_index: true,
                            },
                            String::from("Archive"),
                        ));
                    }
                    MailAction::None
                }
                Some('/') => {
                    self.prompt = Some((MailPrompt::Search, self.search_query.clone()));
                    MailAction::None
                }
                Some('n') => {
                    self.step_search(true);
                    MailAction::None
                }
                Some('N') => {
                    self.step_search(false);
                    MailAction::None
                }
                _ => MailAction::None,
            },
        }
    }

    fn key_compose(&mut self, key: Key) -> MailAction {
        let Some(ref mut draft) = self.compose else {
            self.mode = MailMode::Index;
            return MailAction::None;
        };

        // Ctrl+S or F2 sends once per compose action (MC-6.6).
        if key.is_ctrl('s') || key.code() == Code::F(2) {
            if self.compose_sent_lock {
                return MailAction::None;
            }
            if draft.to.trim().is_empty() {
                self.status = String::from("Recipient 'To:' is required before sending");
                return MailAction::None;
            }
            self.compose_sent_lock = true;
            return MailAction::SendDraft(draft.clone());
        }
        // Ctrl+D or F3 saves draft locally and to Drafts folder.
        if key.is_ctrl('d') || key.code() == Code::F(3) {
            return MailAction::SaveDraft(draft.clone());
        }

        match key.code() {
            Code::Esc => {
                self.compose = None;
                self.compose_sent_lock = false;
                self.mode = self.compose_return;
                self.status = String::from("Compose cancelled");
                MailAction::None
            }
            Code::Tab => {
                if key.shift() {
                    self.compose_field = if self.compose_field == 0 { 4 } else { self.compose_field - 1 };
                } else {
                    self.compose_field = (self.compose_field + 1) % 5;
                }
                MailAction::None
            }
            Code::Up => {
                if self.compose_field > 0 && self.compose_field < 4 {
                    self.compose_field -= 1;
                } else if self.compose_field == 4 {
                    self.compose_scroll = self.compose_scroll.saturating_sub(1);
                }
                MailAction::None
            }
            Code::Down => {
                if self.compose_field < 4 {
                    self.compose_field += 1;
                } else {
                    self.compose_scroll = self.compose_scroll.saturating_add(1);
                }
                MailAction::None
            }
            Code::Enter => {
                if self.compose_field < 4 {
                    self.compose_field += 1;
                } else if draft.body.len() < BODY_MAX_BYTES {
                    draft.body.push('\n');
                }
                MailAction::None
            }
            Code::Backspace => {
                match self.compose_field {
                    0 => {
                        draft.to.pop();
                    }
                    1 => {
                        draft.cc.pop();
                    }
                    2 => {
                        draft.subject.pop();
                    }
                    3 => {
                        draft.attach_path.pop();
                    }
                    _ => {
                        draft.body.pop();
                    }
                }
                MailAction::None
            }
            _ => {
                if let Some(ch) = key.text() {
                    match self.compose_field {
                        0 if draft.to.chars().count() < HEADER_INPUT_MAX => draft.to.push(ch),
                        1 if draft.cc.chars().count() < HEADER_INPUT_MAX => draft.cc.push(ch),
                        2 if draft.subject.chars().count() < HEADER_INPUT_MAX => draft.subject.push(ch),
                        3 if draft.attach_path.chars().count() < HEADER_INPUT_MAX => draft.attach_path.push(ch),
                        4 if draft.body.len() + ch.len_utf8() <= BODY_MAX_BYTES => draft.body.push(ch),
                        _ => {}
                    }
                }
                MailAction::None
            }
        }
    }

    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
        let area = grid.area();
        let (w, h) = (area.w, area.h);
        grid.clear(theme.panel);
        if w < 32 || h < 10 {
            return None;
        }

        // Row 0: account & Stage 1 security notice (MC-12.3).
        grid.fill(Rect::new(0, 0, w, 1), ' ', theme.header);
        let badge = format!(" [{}] ", font_clean(&self.security_badge));
        let title = format!(" mail: {}", font_clean(&self.account_label));
        let room = w.saturating_sub(badge.chars().count());
        grid.text_max(0, 0, &title, room, theme.header);
        grid.text_right(w, 0, &badge, theme.header);

        let body_h = h - 3;
        let mut cursor = None;

        match self.mode {
            MailMode::Index => self.draw_index(grid, theme, w, body_h),
            MailMode::Reader => self.draw_reader(grid, theme, w, body_h),
            MailMode::Compose => cursor = self.draw_compose(grid, theme, w, body_h),
        }

        // Row h - 2: modal prompt or status bar.
        if let Some((ref kind, ref buf)) = self.prompt {
            grid.fill(Rect::new(0, h - 2, w, 1), ' ', theme.input);
            let prefix = match kind {
                MailPrompt::Search => " Search: ",
                MailPrompt::MoveTo { .. } => " Move message to folder: ",
                MailPrompt::SaveAttachment { .. } => " Save attachment to (ram: or data/): ",
            };
            let clean_buf = font_clean(buf);
            let avail = w.saturating_sub(prefix.chars().count() + 1);
            let tail: String = clean_buf
                .chars()
                .skip(clean_buf.chars().count().saturating_sub(avail))
                .collect();
            let x0 = grid.text_max(0, h - 2, prefix, w, theme.input);
            let x1 = x0 + grid.text_max(x0, h - 2, &tail, w.saturating_sub(x0), theme.input);
            cursor = Some((x1.min(w - 1), h - 2));
        } else {
            grid.fill(Rect::new(0, h - 2, w, 1), ' ', theme.status);
            grid.text_max(0, h - 2, &format!(" {}", font_clean(&self.status)), w, theme.status);
        }

        // Row h - 1: key bar.
        grid.fill(Rect::new(0, h - 1, w, 1), ' ', theme.fkey_label);
        let hints = if self.prompt.is_some() {
            " Enter confirm  Esc cancel  Backspace erase"
        } else {
            match self.mode {
                MailMode::Index => {
                    " ↑↓ move  Enter read  Tab/g folders  c compose  r reply  f flag  d trash  m move  / search  u sync  q quit"
                }
                MailMode::Reader => {
                    " ↑↓/PgUp/PgDn scroll  r reply  s save-attach  f flag  d trash  m move  / search  q/Esc index"
                }
                MailMode::Compose => {
                    " Tab next field  Ctrl+S (or F2) send  Ctrl+D (or F3) save draft  Esc cancel"
                }
            }
        };
        grid.text_max(0, h - 1, hints, w, theme.fkey_label);
        cursor
    }

    fn draw_index(&mut self, grid: &mut Grid, theme: &Theme, w: usize, body_h: usize) {
        let left_w = (w / 4).clamp(18, 26).min(w.saturating_sub(20));
        let right_w = w - left_w;
        let left_rect = Rect::new(0, 1, left_w, body_h);
        let right_rect = Rect::new(left_w, 1, right_w, body_h);

        let lf_style = if self.index_focus == IndexFocus::Folders {
            theme.header
        } else {
            theme.frame
        };
        let rf_style = if self.index_focus == IndexFocus::Envelopes {
            theme.header
        } else {
            theme.frame
        };
        grid.frame_titled(left_rect, Line::Single, "Folders", lf_style, lf_style);

        let env_title = if self.search_query.is_empty() {
            format!("{} ({})", font_clean(&self.active_folder), self.envelopes.len())
        } else {
            format!(
                "{} ({}) [find: {}]",
                font_clean(&self.active_folder),
                self.envelopes.len(),
                font_clean(&self.search_query)
            )
        };
        grid.frame_titled(right_rect, Line::Single, &env_title, rf_style, rf_style);

        // Folders pane.
        let lin = left_rect.inner();
        if lin.h > 0 && lin.w > 0 {
            if self.folder_cursor < self.folder_scroll {
                self.folder_scroll = self.folder_cursor;
            } else if self.folder_cursor >= self.folder_scroll + lin.h {
                self.folder_scroll = self.folder_cursor + 1 - lin.h;
            }
            for row in 0..lin.h {
                let idx = self.folder_scroll + row;
                let Some(f) = self.folders.get(idx) else { break };
                let is_sel = self.index_focus == IndexFocus::Folders && idx == self.folder_cursor;
                let is_act = f.name == self.active_folder;
                let st = if is_sel {
                    theme.selected
                } else if is_act {
                    theme.header
                } else {
                    theme.panel
                };
                grid.fill(Rect::new(lin.x, lin.y + row, lin.w, 1), ' ', st);
                let badge = if f.unseen > 0 {
                    format!("[{}]", f.unseen)
                } else {
                    String::new()
                };
                let label = font_clean(&f.name);
                let room = lin.w.saturating_sub(badge.chars().count() + 1);
                grid.text_max(lin.x, lin.y + row, &label, room, st);
                if !badge.is_empty() {
                    let bst = if is_sel { theme.selected } else { theme.marked };
                    grid.text_right(lin.right(), lin.y + row, &badge, bst);
                }
            }
        }

        // Threaded envelopes pane.
        let rin = right_rect.inner();
        self.env_viewport_h = rin.h.max(1);
        if rin.h > 0 && rin.w > 0 {
            if self.threaded.is_empty() {
                grid.text_max(rin.x, rin.y, "(empty folder — press 'c' to compose)", rin.w, theme.dim);
                return;
            }
            if self.selected_thread < self.env_scroll {
                self.env_scroll = self.selected_thread;
            } else if self.selected_thread >= self.env_scroll + rin.h {
                self.env_scroll = self.selected_thread + 1 - rin.h;
            }
            for row in 0..rin.h {
                let t_idx = self.env_scroll + row;
                let Some(ti) = self.threaded.get(t_idx) else { break };
                let env = &self.envelopes[ti.row_idx];
                let is_sel = self.index_focus == IndexFocus::Envelopes && t_idx == self.selected_thread;
                let st = if is_sel {
                    theme.selected
                } else if !env.seen {
                    theme.marked
                } else {
                    theme.panel
                };
                grid.fill(Rect::new(rin.x, rin.y + row, rin.w, 1), ' ', st);
                let indent = if ti.depth == 0 {
                    String::new()
                } else {
                    format!("{}└─> ", "  ".repeat(ti.depth - 1))
                };
                let subj = if env.subject.is_empty() {
                    "(no subject)"
                } else {
                    env.subject.as_str()
                };
                let line = format!(
                    "{} {:>4}  {}{} — {}",
                    env.flags_tag(),
                    env.uid,
                    indent,
                    font_clean(&env.from),
                    font_clean(subj),
                );
                grid.text_max(rin.x, rin.y + row, &line, rin.w, st);
            }
        }
    }

    fn draw_reader(&mut self, grid: &mut Grid, theme: &Theme, w: usize, body_h: usize) {
        let rect = Rect::new(0, 1, w, body_h);
        let title = match &self.reader {
            Some(m) => format!("Message UID {} ({})", m.uid, font_clean(&m.folder)),
            None => String::from("Message"),
        };
        grid.frame_titled(rect, Line::Single, &title, theme.header, theme.header);
        let inner = rect.inner();
        self.reader_viewport_h = inner.h.max(1);
        self.reader_wrap_w = inner.w.max(24);
        let Some(ref msg) = self.reader else { return };
        let lines = self.build_reader_lines(msg, self.reader_wrap_w);
        let max_scroll = lines.len().saturating_sub(self.reader_viewport_h);
        if self.reader_scroll > max_scroll {
            self.reader_scroll = max_scroll;
        }
        let search_lower = (!self.search_query.is_empty()).then(|| self.search_query.to_ascii_lowercase());
        for row in 0..inner.h {
            let Some(line) = lines.get(self.reader_scroll + row) else {
                break;
            };
            let is_hit = search_lower
                .as_ref()
                .is_some_and(|q| line.to_ascii_lowercase().contains(q));
            let st = if is_hit { theme.marked } else { theme.panel };
            grid.text_max(inner.x, inner.y + row, line, inner.w, st);
        }
    }

    fn draw_compose(&mut self, grid: &mut Grid, theme: &Theme, w: usize, body_h: usize) -> Option<(usize, usize)> {
        let rect = Rect::new(0, 1, w, body_h);
        let is_reply = self
            .compose
            .as_ref()
            .is_some_and(|d| d.in_reply_to.is_some());
        let title = if is_reply { "Reply" } else { "Compose Mail" };
        grid.frame_titled(rect, Line::Single, title, theme.header, theme.header);
        let inner = rect.inner();
        let Some(ref draft) = self.compose else { return None };
        if inner.h < 6 || inner.w < 20 {
            return None;
        }

        let fields = [
            ("To:      ", draft.to.as_str()),
            ("Cc:      ", draft.cc.as_str()),
            ("Subject: ", draft.subject.as_str()),
            ("Attach:  ", draft.attach_path.as_str()),
        ];
        let mut cursor = None;
        for (idx, (label, val)) in fields.iter().enumerate() {
            let y = inner.y + idx;
            let active = self.compose_field == idx;
            let st = if active { theme.input } else { theme.panel };
            grid.fill(Rect::new(inner.x, y, inner.w, 1), ' ', st);
            let clean_val = font_clean(val);
            let avail = inner.w.saturating_sub(label.chars().count() + 1);
            let tail: String = clean_val
                .chars()
                .skip(clean_val.chars().count().saturating_sub(avail))
                .collect();
            let x0 = grid.text_max(inner.x, y, label, inner.w, st);
            let x1 = x0 + grid.text_max(x0, y, &tail, inner.right().saturating_sub(x0), st);
            if active {
                cursor = Some((x1.min(inner.right() - 1), y));
            }
        }

        let sep_y = inner.y + 4;
        grid.hline(inner.x, sep_y, inner.w, Line::Single, theme.frame);

        let body_y = inner.y + 5;
        let body_rows = inner.bottom().saturating_sub(body_y);
        let clean_body = font_clean(&draft.body);
        let raw_lines: Vec<&str> = clean_body.split('\n').collect();
        let mut wrapped_lines: Vec<String> = Vec::new();
        for rl in &raw_lines {
            wrapped_lines.extend(wrap_plain(rl, inner.w.saturating_sub(1).max(16)));
        }
        if self.compose_field == 4 && wrapped_lines.len() > body_rows {
            self.compose_scroll = wrapped_lines.len() - body_rows;
        }
        let max_sc = wrapped_lines.len().saturating_sub(body_rows);
        if self.compose_scroll > max_sc {
            self.compose_scroll = max_sc;
        }
        let bst = if self.compose_field == 4 {
            theme.panel
        } else {
            theme.dim
        };
        for r in 0..body_rows {
            let Some(line) = wrapped_lines.get(self.compose_scroll + r) else {
                break;
            };
            grid.text_max(inner.x, body_y + r, line, inner.w, bst);
        }
        if self.compose_field == 4 && body_rows > 0 {
            let vis_idx = wrapped_lines
                .len()
                .saturating_sub(1)
                .saturating_sub(self.compose_scroll)
                .min(body_rows - 1);
            let last_len = wrapped_lines
                .get(self.compose_scroll + vis_idx)
                .map_or(0, |l| l.chars().count());
            cursor = Some(((inner.x + last_len).min(inner.right() - 1), body_y + vis_idx));
        }
        cursor
    }
}

fn wrap_plain(line: &str, width: usize) -> Vec<String> {
    if line.chars().count() <= width {
        return alloc::vec![String::from(line)];
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut col = 0usize;
    for word in line.split(' ') {
        let wl = word.chars().count();
        if col == 0 {
            if wl <= width {
                cur.push_str(word);
                col = wl;
            } else {
                for ch in word.chars() {
                    cur.push(ch);
                    col += 1;
                    if col >= width {
                        out.push(core::mem::take(&mut cur));
                        col = 0;
                    }
                }
            }
        } else if col + 1 + wl <= width {
            cur.push(' ');
            cur.push_str(word);
            col += 1 + wl;
        } else {
            out.push(core::mem::take(&mut cur));
            col = 0;
            if wl <= width {
                cur.push_str(word);
                col = wl;
            } else {
                for ch in word.chars() {
                    cur.push(ch);
                    col += 1;
                    if col >= width {
                        out.push(core::mem::take(&mut cur));
                        col = 0;
                    }
                }
            }
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}
