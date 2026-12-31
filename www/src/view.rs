//! Pure `no_std` full-screen `mind::tui` state machine for MIND Core's `www` text browser (`255-COM-0008`).
//! Holds no capabilities and makes no system calls: key events produce typed `BrowserAction` requests for `main.rs`,
//! and `draw` renders directly into a `tui::Grid` (tested on the host in `tests/www_host.rs`).

use crate::font16;
use crate::html::{self, FormFieldKind, HtmlPage, PageItemKind};
use crate::keys::{Code, Key};
use crate::tui::{Grid, Rect, Style, Theme};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const PLAIN_WARN_STYLE: Style = Style::new(0x000000, 0xFFD060);
const INPUT_MAX: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowserAction {
    None,
    Quit,
    Navigate(String),
    SubmitForm {
        form_index: usize,
        submit: Option<(String, String)>,
    },
    Reload,
    Back,
    Forward,
    ToggleCookies,
    AddBookmark,
    OpenBookmarks,
    Save {
        url: String,
        dest_path: String,
    },
    ConfirmPlainHttp(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptKind {
    GoUrl,
    Search,
    EditField {
        form_index: usize,
        field_index: usize,
        label: String,
        is_password: bool,
    },
    Save {
        url: String,
    },
    AskPlainHttp {
        url: String,
    },
    ConfirmQuit,
}

#[derive(Clone, Debug)]
pub struct LoadedDoc {
    pub url: String,
    pub dom: html::ParsedDom,
    pub raw_html: String,
    pub status_code: u16,
    pub content_type: String,
    pub charset_warning: Option<String>,
    pub byte_size: usize,
    pub is_https: bool,
    pub cert_note: String,
}

pub struct BrowserView {
    pub doc: LoadedDoc,
    pub page: HtmlPage,
    pub selected_item: usize,
    pub scroll: usize,
    pub width: usize,
    pub viewport_h: usize,
    pub show_source: bool,
    pub show_info: bool,
    pub cookies_allowed: bool,
    pub pending_cookies: usize,
    pub can_back: bool,
    pub can_forward: bool,
    pub search_query: String,
    pub number_jump: String,
    pub prompt: Option<(PromptKind, String)>,
    pub status: String,
}

/// Sanitizes glyphs absent from MIND Core's 8x16 font (`font16::CODES`) into lossless `<U+XXXX>` tags.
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

impl BrowserView {
    pub fn new(doc: LoadedDoc, width: usize) -> Self {
        let w = width.clamp(24, 240);
        let page = html::layout_dom(&doc.dom, None, w);
        let mut v = Self {
            doc,
            page,
            selected_item: 0,
            scroll: 0,
            width: w,
            viewport_h: 20,
            show_source: false,
            show_info: false,
            cookies_allowed: false,
            pending_cookies: 0,
            can_back: false,
            can_forward: false,
            search_query: String::new(),
            number_jump: String::new(),
            prompt: None,
            status: String::new(),
        };
        v.update_default_status();
        v
    }

    pub fn set_document(&mut self, doc: LoadedDoc) {
        self.page = html::layout_dom(&doc.dom, None, self.width);
        self.doc = doc;
        self.selected_item = 0;
        self.scroll = 0;
        self.show_source = false;
        self.show_info = false;
        self.number_jump.clear();
        self.prompt = None;
        self.update_default_status();
    }

    pub fn ask_plain_http(&mut self, url: String) {
        self.prompt = Some((PromptKind::AskPlainHttp { url }, String::new()));
    }

    pub fn rebuild_layout(&mut self) {
        let forms_snapshot = self.page.forms.clone();
        self.page = html::layout_dom(&self.doc.dom, Some(&forms_snapshot), self.width);
        if self.selected_item >= self.page.items.len() {
            self.selected_item = self.page.items.len().saturating_sub(1);
        }
    }

    fn visible_lines(&self) -> Vec<String> {
        if self.show_source {
            html::wrap_text_lines(&html::sanitize_text(&self.doc.raw_html), self.width)
        } else {
            let mut out = Vec::new();
            if let Some(ref warn) = self.doc.charset_warning {
                out.push(format!("[charset warning: {warn}]"));
                out.push(String::new());
            }
            if self.show_info {
                out.push(format!("=== Page Info ==="));
                out.push(format!("URL:          {}", self.doc.url));
                out.push(format!("Title:        {}", if self.page.title.is_empty() { "(untitled)" } else { &self.page.title }));
                out.push(format!("HTTP Status:  {}", self.doc.status_code));
                out.push(format!("Content-Type: {}", self.doc.content_type));
                out.push(format!("Size:         {} bytes", self.doc.byte_size));
                out.push(format!("Security:     {}", self.doc.cert_note));
                out.push(format!(
                    "Cookies:      {} ({} blocked/pending)",
                    if self.cookies_allowed { "ALLOWED for this host" } else { "OFF (press 'c' to allow)" },
                    self.pending_cookies
                ));
                if let Some(target) = self.selected_target_summary() {
                    out.push(format!("Selected:     {target}"));
                }
                out.push(format!("================="));
                out.push(String::new());
            }
            out.extend(self.page.lines.iter().cloned());
            out
        }
    }

    fn header_offset_lines(&self) -> usize {
        if self.show_source {
            0
        } else {
            (if self.doc.charset_warning.is_some() { 2 } else { 0 }) + (if self.show_info { 12 } else { 0 })
        }
    }

    pub fn selected_target_summary(&self) -> Option<String> {
        let item = self.page.items.get(self.selected_item)?;
        match &item.kind {
            PageItemKind::Link { href, .. } => {
                let resolved = html::resolve_url(&self.doc.url, href).unwrap_or_else(|_| href.clone());
                Some(format!("[{}] -> {}", item.index, resolved))
            }
            PageItemKind::FormField {
                form_index,
                field_index,
            } => {
                let f = self.page.forms.get(*form_index)?.fields.get(*field_index)?;
                Some(format!("[{}] form field '{}' (Enter to edit/toggle)", item.index, f.name))
            }
            PageItemKind::FormSubmit { form_index, submit_value, .. } => {
                let fm = self.page.forms.get(*form_index)?;
                let m = if fm.method == html::FormMethod::Post { "POST" } else { "GET" };
                let act = if fm.action.is_empty() {
                    self.doc.url.clone()
                } else {
                    html::resolve_url(&self.doc.url, &fm.action).unwrap_or_else(|_| fm.action.clone())
                };
                Some(format!("[{}] submit '{}' ({m} {act})", item.index, submit_value))
            }
        }
    }

    pub fn update_default_status(&mut self) {
        if self.pending_cookies > 0 && !self.cookies_allowed {
            self.status = format!(
                "{} cookie(s) ignored (cookies OFF by default; press 'c' to allow for this host)",
                self.pending_cookies
            );
        } else if let Some(summary) = self.selected_target_summary() {
            self.status = summary;
        } else {
            self.status = format!("HTTP {} ({} B)", self.doc.status_code, self.doc.byte_size);
        }
    }

    fn ensure_selected_visible(&mut self) {
        if let Some(item) = self.page.items.get(self.selected_item) {
            let line = item.line + self.header_offset_lines();
            let vh = self.viewport_h.max(1);
            if line < self.scroll {
                self.scroll = line;
            } else if line >= self.scroll + vh {
                self.scroll = line + 1 - vh;
            }
        }
    }

    pub fn key(&mut self, key: Key) -> BrowserAction {
        if let Some((kind, mut line)) = self.prompt.take() {
            return self.handle_prompt_key(kind, &mut line, key);
        }

        let vh = self.viewport_h.max(1);
        let total_lines = self.visible_lines().len();
        let max_scroll = total_lines.saturating_sub(vh);

        // Digit jump buffer (`12` + `Enter` -> `[12]`).
        if let Some(ch) = key.text() {
            if ch.is_ascii_digit() && !(ch == '0' && self.number_jump.is_empty()) {
                if self.number_jump.len() < 5 {
                    self.number_jump.push(ch);
                    self.status = format!("Jump to #[{}]: press Enter to activate, Esc to cancel", self.number_jump);
                }
                return BrowserAction::None;
            }
        }

        if !self.number_jump.is_empty() {
            match key.code() {
                Code::Backspace => {
                    self.number_jump.pop();
                    if self.number_jump.is_empty() {
                        self.update_default_status();
                    } else {
                        self.status = format!("Jump to #[{}]: press Enter to activate, Esc to cancel", self.number_jump);
                    }
                    return BrowserAction::None;
                }
                Code::Esc => {
                    self.number_jump.clear();
                    self.update_default_status();
                    return BrowserAction::None;
                }
                Code::Enter => {
                    let num_s = core::mem::take(&mut self.number_jump);
                    if let Ok(n) = num_s.parse::<usize>() {
                        if n >= 1 && n <= self.page.items.len() {
                            self.selected_item = n - 1;
                            self.ensure_selected_visible();
                            return self.activate_selected();
                        }
                    }
                    self.status = format!("No item #[{num_s}] on page");
                    return BrowserAction::None;
                }
                _ => {
                    self.number_jump.clear();
                }
            }
        }

        match key.code() {
            Code::F(10) => return BrowserAction::Quit,
            Code::F(5) => return BrowserAction::Reload,
            Code::Up => {
                if !self.show_source && !self.page.items.is_empty() && self.selected_item > 0 {
                    self.selected_item -= 1;
                    self.ensure_selected_visible();
                    self.update_default_status();
                } else {
                    self.scroll = self.scroll.saturating_sub(1);
                }
            }
            Code::Down => {
                if !self.show_source && !self.page.items.is_empty() && self.selected_item + 1 < self.page.items.len() {
                    self.selected_item += 1;
                    self.ensure_selected_visible();
                    self.update_default_status();
                } else {
                    self.scroll = (self.scroll + 1).min(max_scroll);
                }
            }
            Code::Tab => {
                if !self.page.items.is_empty() {
                    if key.shift() {
                        self.selected_item = if self.selected_item == 0 {
                            self.page.items.len() - 1
                        } else {
                            self.selected_item - 1
                        };
                    } else {
                        self.selected_item = (self.selected_item + 1) % self.page.items.len();
                    }
                    self.ensure_selected_visible();
                    self.update_default_status();
                }
            }
            Code::PageUp => self.scroll = self.scroll.saturating_sub(vh),
            Code::PageDown => self.scroll = (self.scroll + vh).min(max_scroll),
            Code::Home => self.scroll = 0,
            Code::End => self.scroll = max_scroll,
            Code::Left => return BrowserAction::Back,
            Code::Right => return BrowserAction::Forward,
            Code::Enter => {
                if !self.show_source {
                    return self.activate_selected();
                }
            }
            Code::Esc => {
                if self.show_info || self.show_source {
                    self.show_info = false;
                    self.show_source = false;
                    self.update_default_status();
                } else {
                    self.prompt = Some((PromptKind::ConfirmQuit, String::new()));
                }
            }
            _ => {
                if let Some(ch) = key.latin().or_else(|| key.text()) {
                    match ch {
                        ' ' => self.scroll = (self.scroll + vh).min(max_scroll),
                        'g' | 'G' => {
                            let seed = if self.doc.url.starts_with("about:") {
                                String::from("https://")
                            } else {
                                self.doc.url.clone()
                            };
                            self.prompt = Some((PromptKind::GoUrl, seed));
                        }
                        '/' => {
                            self.prompt = Some((PromptKind::Search, self.search_query.clone()));
                        }
                        'n' => self.jump_search(true),
                        'N' => self.jump_search(false),
                        'u' | '=' => {
                            self.show_info = !self.show_info;
                            self.scroll = 0;
                            self.update_default_status();
                        }
                        '\\' => {
                            self.show_source = !self.show_source;
                            self.scroll = 0;
                            self.status = if self.show_source {
                                String::from("Showing raw HTML source (press '\\' for rendered view)")
                            } else {
                                String::from("Showing rendered text view")
                            };
                        }
                        'c' | 'C' => return BrowserAction::ToggleCookies,
                        'b' => return BrowserAction::AddBookmark,
                        'B' => return BrowserAction::OpenBookmarks,
                        'r' | 'R' => return BrowserAction::Reload,
                        'd' | 'D' => {
                            let target_url = self
                                .page
                                .items
                                .get(self.selected_item)
                                .and_then(|it| match &it.kind {
                                    PageItemKind::Link { href, .. } => html::resolve_url(&self.doc.url, href).ok(),
                                    _ => None,
                                })
                                .unwrap_or_else(|| self.doc.url.clone());
                            let base = default_download_name(&target_url);
                            self.prompt = Some((PromptKind::Save { url: target_url }, format!("ram:{base}")));
                        }
                        'q' => {
                            self.prompt = Some((PromptKind::ConfirmQuit, String::new()));
                        }
                        'Q' => return BrowserAction::Quit,
                        _ => {}
                    }
                }
            }
        }
        BrowserAction::None
    }

    fn handle_prompt_key(&mut self, kind: PromptKind, line: &mut String, key: Key) -> BrowserAction {
        match &kind {
            PromptKind::ConfirmQuit => {
                match key.code() {
                    Code::Enter => return BrowserAction::Quit,
                    Code::Esc => {
                        self.update_default_status();
                        return BrowserAction::None;
                    }
                    _ => match key.latin().or_else(|| key.text()) {
                        Some('y' | 'Y' | 'q' | 'Q') => return BrowserAction::Quit,
                        Some('n' | 'N') => {
                            self.update_default_status();
                            return BrowserAction::None;
                        }
                        _ => {}
                    },
                }
                self.prompt = Some((kind, String::new()));
                return BrowserAction::None;
            }
            PromptKind::AskPlainHttp { url } => {
                match key.code() {
                    Code::Esc => {
                        self.status = String::from("Plain HTTP navigation cancelled");
                        return BrowserAction::None;
                    }
                    _ => match key.latin().or_else(|| key.text()) {
                        Some('y' | 'Y') => return BrowserAction::ConfirmPlainHttp(url.clone()),
                        Some('n' | 'N') => {
                            self.status = String::from("Plain HTTP navigation refused");
                            return BrowserAction::None;
                        }
                        _ => {}
                    },
                }
                self.prompt = Some((kind, String::new()));
                return BrowserAction::None;
            }
            _ => {}
        }

        match key.code() {
            Code::Esc => {
                self.update_default_status();
                BrowserAction::None
            }
            Code::Backspace => {
                line.pop();
                self.prompt = Some((kind, core::mem::take(line)));
                BrowserAction::None
            }
            Code::Enter => {
                let value = core::mem::take(line);
                match kind {
                    PromptKind::GoUrl => {
                        let t = value.trim();
                        if t.is_empty() {
                            self.update_default_status();
                            return BrowserAction::None;
                        }
                        let target = if t.contains(':') {
                            String::from(t)
                        } else {
                            format!("https://{t}")
                        };
                        BrowserAction::Navigate(target)
                    }
                    PromptKind::Search => {
                        self.search_query = String::from(value.trim());
                        if !self.search_query.is_empty() {
                            self.jump_search(true);
                        }
                        BrowserAction::None
                    }
                    PromptKind::EditField {
                        form_index,
                        field_index,
                        ..
                    } => {
                        if let Some(field) = self
                            .page
                            .forms
                            .get_mut(form_index)
                            .and_then(|fm| fm.fields.get_mut(field_index))
                        {
                            field.value = value;
                            self.rebuild_layout();
                            self.update_default_status();
                        }
                        BrowserAction::None
                    }
                    PromptKind::Save { url } => {
                        let dest = String::from(value.trim());
                        if dest.is_empty() {
                            self.update_default_status();
                            BrowserAction::None
                        } else {
                            BrowserAction::Save { url, dest_path: dest }
                        }
                    }
                    PromptKind::AskPlainHttp { .. } | PromptKind::ConfirmQuit => unreachable!(),
                }
            }
            _ => {
                if let Some(ch) = key.text() {
                    if line.chars().count() < INPUT_MAX {
                        line.push(ch);
                    }
                }
                self.prompt = Some((kind, core::mem::take(line)));
                BrowserAction::None
            }
        }
    }

    fn activate_selected(&mut self) -> BrowserAction {
        let Some(item) = self.page.items.get(self.selected_item).cloned() else {
            return BrowserAction::None;
        };
        match item.kind {
            PageItemKind::Link { href, .. } => match html::resolve_url(&self.doc.url, &href) {
                Ok(resolved) => {
                    if resolved.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("mailto:")) {
                        self.status = format!("mailto address (shown, not followed): {resolved}");
                        BrowserAction::None
                    } else {
                        BrowserAction::Navigate(resolved)
                    }
                }
                Err(why) => {
                    self.status = format!("Cannot open link: {why}");
                    BrowserAction::None
                }
            },
            PageItemKind::FormField {
                form_index,
                field_index,
            } => {
                let mut open_prompt: Option<(PromptKind, String)> = None;
                let mut changed = false;
                if let Some(fm) = self.page.forms.get_mut(form_index) {
                    let radio_group = fm.fields.get(field_index).and_then(|f| {
                        matches!(f.kind, FormFieldKind::Radio { .. }).then(|| f.name.clone())
                    });
                    if let Some(group_name) = radio_group {
                        for (idx, rf) in fm.fields.iter_mut().enumerate() {
                            if rf.name == group_name {
                                if let FormFieldKind::Radio { checked } = &mut rf.kind {
                                    *checked = idx == field_index;
                                }
                            }
                        }
                        changed = true;
                    } else if let Some(field) = fm.fields.get_mut(field_index) {
                        match &mut field.kind {
                            FormFieldKind::Checkbox { checked } => {
                                *checked = !*checked;
                                changed = true;
                            }
                            FormFieldKind::Select { options, selected } => {
                                if !options.is_empty() {
                                    *selected = (*selected + 1) % options.len();
                                    field.value = options[*selected].0.clone();
                                    changed = true;
                                }
                            }
                            FormFieldKind::Password => {
                                open_prompt = Some((
                                    PromptKind::EditField {
                                        form_index,
                                        field_index,
                                        label: field.name.clone(),
                                        is_password: true,
                                    },
                                    field.value.clone(),
                                ));
                            }
                            FormFieldKind::Text | FormFieldKind::Textarea | FormFieldKind::File => {
                                open_prompt = Some((
                                    PromptKind::EditField {
                                        form_index,
                                        field_index,
                                        label: field.name.clone(),
                                        is_password: false,
                                    },
                                    field.value.clone(),
                                ));
                            }
                            FormFieldKind::Hidden | FormFieldKind::Radio { .. } => {}
                        }
                    }
                }
                if changed {
                    self.rebuild_layout();
                    self.update_default_status();
                }
                if let Some(p) = open_prompt {
                    self.prompt = Some(p);
                }
                BrowserAction::None
            }
            PageItemKind::FormSubmit {
                form_index,
                submit_name,
                submit_value,
            } => BrowserAction::SubmitForm {
                form_index,
                submit: submit_name.map(|n| (n, submit_value)),
            },
        }
    }

    fn jump_search(&mut self, forward: bool) {
        if self.search_query.is_empty() {
            self.status = String::from("Press '/' to enter search text first");
            return;
        }
        let needle = self.search_query.to_ascii_lowercase();
        let lines = self.visible_lines();
        if lines.is_empty() {
            return;
        }
        let count = lines.len();
        for step in 1..=count {
            let idx = if forward {
                (self.scroll + step) % count
            } else {
                (self.scroll + count - (step % count)) % count
            };
            if lines[idx].to_ascii_lowercase().contains(&needle) {
                self.scroll = idx;
                self.status = format!("Match for '{}' on line {}", self.search_query, idx + 1);
                return;
            }
        }
        self.status = format!("No match for '{}'", self.search_query);
    }

    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
        let area = grid.area();
        let (w, h) = (area.w, area.h);
        grid.clear(theme.panel);
        if w < 10 || h < 4 {
            return None;
        }
        if self.width != w.saturating_sub(2).max(24) {
            self.width = w.saturating_sub(2).max(24);
            self.rebuild_layout();
        }
        self.viewport_h = h - 3;

        // Top bar: page title / URL + TLS vs PLAIN HTTP warning badge.
        let is_plain_http = !self.doc.is_https && self.doc.url.starts_with("http://");
        let top_style = if is_plain_http { PLAIN_WARN_STYLE } else { theme.header };
        grid.fill(Rect::new(0, 0, w, 1), ' ', top_style);
        let badge = if is_plain_http {
            " [PLAIN HTTP - UNENCRYPTED] "
        } else if self.doc.is_https {
            if self.cookies_allowed {
                " [HTTPS | Cookies:ON] "
            } else {
                " [HTTPS] "
            }
        } else {
            " [LOCAL] "
        };
        let title_str = if !self.page.title.is_empty() {
            format!(" www: {} ({})", font_clean(&self.page.title), self.doc.url)
        } else {
            format!(" www: {}", font_clean(&self.doc.url))
        };
        let room = w.saturating_sub(badge.chars().count());
        grid.text_max(0, 0, &title_str, room, top_style);
        grid.text_right(w, 0, badge, top_style);

        // Body lines.
        let lines = self.visible_lines();
        let max_scroll = lines.len().saturating_sub(self.viewport_h);
        if self.scroll > max_scroll {
            self.scroll = max_scroll;
        }
        let selected_marker = (!self.show_source && !self.page.items.is_empty())
            .then(|| format!("[{}]", self.page.items[self.selected_item].index));
        let search_lower = (!self.search_query.is_empty()).then(|| self.search_query.to_ascii_lowercase());

        for row in 0..self.viewport_h {
            let line_idx = self.scroll + row;
            let Some(raw_line) = lines.get(line_idx) else { break };
            let clean_line = font_clean(raw_line);
            let is_match = search_lower
                .as_ref()
                .is_some_and(|q| clean_line.to_ascii_lowercase().contains(q));
            let base_style = if is_match { theme.marked } else { theme.panel };
            grid.text_max(1, 1 + row, &clean_line, w.saturating_sub(1), base_style);

            // Highlight selected `[N]` marker on its line.
            if let Some(ref marker) = selected_marker {
                if let Some(byte_pos) = clean_line.find(marker) {
                    let col_start = 1 + clean_line[..byte_pos].chars().count();
                    let m_len = marker.chars().count();
                    if col_start + m_len <= w {
                        grid.text_max(col_start, 1 + row, marker, m_len, theme.selected);
                    }
                }
            }
        }

        // Row h - 2: status bar or interactive prompt.
        let mut cursor = None;
        if let Some((ref kind, ref line)) = self.prompt {
            grid.fill(Rect::new(0, h - 2, w, 1), ' ', theme.input);
            match kind {
                PromptKind::ConfirmQuit => {
                    grid.text_max(0, h - 2, " Quit www? (y/Enter yes, n/Esc stay)", w, theme.input);
                }
                PromptKind::AskPlainHttp { url } => {
                    let msg = format!(" Plain HTTP to {} is NOT encrypted! Load once? (y/n)", font_clean(url));
                    grid.fill(Rect::new(0, h - 2, w, 1), ' ', PLAIN_WARN_STYLE);
                    grid.text_max(0, h - 2, &msg, w, PLAIN_WARN_STYLE);
                }
                _ => {
                    let (prefix, shown_val) = match kind {
                        PromptKind::GoUrl => (String::from(" URL: "), font_clean(line)),
                        PromptKind::Search => (String::from(" Find: "), font_clean(line)),
                        PromptKind::Save { .. } => (String::from(" Save to (ram: or data/): "), font_clean(line)),
                        PromptKind::EditField {
                            label,
                            is_password: true,
                            ..
                        } => (
                            format!(" Password {label}: "),
                            core::iter::repeat('*').take(line.chars().count()).collect(),
                        ),
                        PromptKind::EditField {
                            label,
                            is_password: false,
                            ..
                        } => (format!(" Field {label}: "), font_clean(line)),
                        PromptKind::ConfirmQuit | PromptKind::AskPlainHttp { .. } => unreachable!(),
                    };
                    let p_cols = prefix.chars().count();
                    let avail = w.saturating_sub(p_cols + 1);
                    let tail: String = shown_val
                        .chars()
                        .skip(shown_val.chars().count().saturating_sub(avail))
                        .collect();
                    let x0 = grid.text_max(0, h - 2, &prefix, w, theme.input);
                    let x1 = x0 + grid.text_max(x0, h - 2, &tail, w.saturating_sub(x0), theme.input);
                    cursor = Some((x1.min(w - 1), h - 2));
                }
            }
        } else {
            grid.fill(Rect::new(0, h - 2, w, 1), ' ', theme.status);
            let clean_status = font_clean(&self.status);
            grid.text_max(0, h - 2, &format!(" {clean_status}"), w, theme.status);
        }

        // Row h - 1: key hint bar.
        grid.fill(Rect::new(0, h - 1, w, 1), ' ', theme.fkey_label);
        let hints = if self.prompt.is_some() {
            " Enter confirm  Esc cancel  Backspace erase"
        } else {
            " ↑↓ link  Enter open  0-9# jump  ←/→ hist  g URL  / find  = info  \\ src  c cookies  b bmark  d save  q quit"
        };
        grid.text_max(0, h - 1, hints, w, theme.fkey_label);
        cursor
    }
}

pub fn default_download_name(url: &str) -> String {
    let no_query = url.split('?').next().unwrap_or(url).trim_end_matches('/');
    let last = no_query.rsplit(['/', ':']).next().unwrap_or("");
    let clean: String = last
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(48)
        .collect();
    let clean = clean.trim_start_matches('.');
    if clean.is_empty() || !clean.contains('.') {
        String::from("page.html")
    } else {
        String::from(clean)
    }
}
