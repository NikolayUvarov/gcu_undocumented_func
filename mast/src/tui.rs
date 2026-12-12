//! Pure `no_std` + `alloc` full-screen `mind::tui` interface for `mast` (`254-COM-0013`,
//! `issues/254-mastodon-text-client.md` §3):
//! - Feed sidebar / tabs (`1` Home, `2` Local, `3` Federated, `4` Notifications, `5` Bookmarks, `6` Favourites, `/`
//!   Search);
//! - Scrollable post list with Content Warnings (`spoiler_text`) **folded until `Enter`** (`[CW: … — Enter to unfold]`),
//!   opening the full **Thread Context** (`ancestors` -> focal post -> `descendants`) on the next `Enter` (or `t`),
//!   `b` boost, `f` favourite, `k` bookmark, `d` download media into granted scope, `n` next `Link` page, `u` refresh;
//! - Built-in Compose / Reply screen (`c` / `r`) with live character counter (`<used> / <max_characters>`), visibility
//!   cycle (`public`/`unlisted`/`private`/`direct`), CW field, media attachment + alt text, and single-submit
//!   `Idempotency-Key` lock (`MC-6.6`).

use crate::keys::{Code, Key};
use crate::mastodon::{
    self, effective_char_count, Notification, SearchResults, Status, StatusContext, TimelineFeed, Visibility,
    DEFAULT_MAX_CHARS,
};
use crate::tui::{Grid, Line, Rect, Theme};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const BODY_MAX_BYTES: usize = 32_768;
const INPUT_MAX_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedTab {
    Home,
    Local,
    Federated,
    Notifications,
    Bookmarks,
    Favourites,
    Search,
}

impl FeedTab {
    pub const ALL_SIDEBAR: [FeedTab; 6] = [
        Self::Home,
        Self::Local,
        Self::Federated,
        Self::Notifications,
        Self::Bookmarks,
        Self::Favourites,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "1 Home",
            Self::Local => "2 Local",
            Self::Federated => "3 Federated",
            Self::Notifications => "4 Notifs",
            Self::Bookmarks => "5 Bookmarks",
            Self::Favourites => "6 Favs",
            Self::Search => "/ Search",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "Home Timeline",
            Self::Local => "Local Timeline",
            Self::Federated => "Federated Timeline",
            Self::Notifications => "Notifications",
            Self::Bookmarks => "Bookmarks",
            Self::Favourites => "Favourites",
            Self::Search => "Search Results",
        }
    }

    pub fn timeline_feed(self) -> Option<TimelineFeed> {
        match self {
            Self::Home => Some(TimelineFeed::Home),
            Self::Local => Some(TimelineFeed::Local),
            Self::Federated => Some(TimelineFeed::Federated),
            Self::Bookmarks => Some(TimelineFeed::Bookmarks),
            Self::Favourites => Some(TimelineFeed::Favourites),
            Self::Notifications | Self::Search => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneFocus {
    Sidebar,
    Feed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposeField {
    Visibility,
    Cw,
    MediaPath,
    AltText,
    Body,
}

impl ComposeField {
    pub fn next(self) -> Self {
        match self {
            Self::Visibility => Self::Cw,
            Self::Cw => Self::MediaPath,
            Self::MediaPath => Self::AltText,
            Self::AltText => Self::Body,
            Self::Body => Self::Visibility,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::Visibility => Self::Body,
            Self::Cw => Self::Visibility,
            Self::MediaPath => Self::Cw,
            Self::AltText => Self::MediaPath,
            Self::Body => Self::AltText,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposeDraft {
    pub visibility: Visibility,
    pub cw: String,
    pub media_path: String,
    pub alt_text: String,
    pub body: String,
    pub in_reply_to_id: Option<String>,
    pub reply_label: Option<String>,
    pub idempotency_key: String,
    pub submitting: bool,
    pub focus: ComposeField,
}

impl ComposeDraft {
    pub fn new(idempotency_key: String) -> Self {
        Self {
            visibility: Visibility::Public,
            cw: String::new(),
            media_path: String::new(),
            alt_text: String::new(),
            body: String::new(),
            in_reply_to_id: None,
            reply_label: None,
            idempotency_key,
            submitting: false,
            focus: ComposeField::Body,
        }
    }

    pub fn reply(target: &Status, idempotency_key: String) -> Self {
        let t = target.display_target();
        let mention = format!("{} ", t.account.handle());
        let vis = match t.visibility {
            Visibility::Public => Visibility::Public,
            other => other,
        };
        Self {
            visibility: vis,
            cw: t.spoiler_text.clone(),
            media_path: String::new(),
            alt_text: String::new(),
            body: mention,
            in_reply_to_id: Some(t.id.clone()),
            reply_label: Some(format!("Reply to [{}] {}", t.id, t.account.handle())),
            idempotency_key,
            submitting: false,
            focus: ComposeField::Body,
        }
    }

    pub fn used_chars(&self) -> usize {
        let cw_opt = (!self.cw.trim().is_empty()).then_some(self.cw.trim());
        effective_char_count(&self.body, cw_opt)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadViewState {
    pub items: Vec<Status>,
    pub focal_index: usize,
    pub selected: usize,
    pub scroll_top: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptKind {
    Search,
    DownloadMedia { url: String, default_name: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScreenMode {
    Feed,
    Thread(ThreadViewState),
    Compose(ComposeDraft),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MastAction {
    None,
    Quit,
    SwitchTab(FeedTab),
    Refresh,
    NextPage,
    OpenThread(String),
    ToggleBoost { status_id: String, undo: bool },
    ToggleFav { status_id: String, undo: bool },
    ToggleBookmark { status_id: String, undo: bool },
    Search(String),
    DownloadMedia { url: String, dest_path: String },
    SubmitPost(ComposeDraft),
}

pub struct MastScreen {
    pub account_label: String,
    pub max_characters: usize,
    pub tab: FeedTab,
    pub focus: PaneFocus,
    pub mode: ScreenMode,
    pub statuses: Vec<Status>,
    pub notifications: Vec<Notification>,
    pub search_summary: Option<String>,
    pub next_max_id: Option<String>,
    pub unread_notifs: usize,
    pub selected: usize,
    pub scroll_top: usize,
    pub unfolded_cws: Vec<String>,
    pub prompt: Option<(PromptKind, String)>,
    pub status_line: String,
    next_key_seq: u64,
}

impl MastScreen {
    pub fn new(account_label: String, max_characters: usize) -> Self {
        Self {
            account_label,
            max_characters: if max_characters == 0 {
                DEFAULT_MAX_CHARS
            } else {
                max_characters
            },
            tab: FeedTab::Home,
            focus: PaneFocus::Feed,
            mode: ScreenMode::Feed,
            statuses: Vec::new(),
            notifications: Vec::new(),
            search_summary: None,
            next_max_id: None,
            unread_notifs: 0,
            selected: 0,
            scroll_top: 0,
            unfolded_cws: Vec::new(),
            prompt: None,
            status_line: String::from("Ready"),
            next_key_seq: 1,
        }
    }

    pub fn make_draft_key(&mut self, seed: u64) -> String {
        let seq = self.next_key_seq;
        self.next_key_seq = self.next_key_seq.wrapping_add(1);
        format!("mast-tui-{seed:016x}-{seq:08x}")
    }

    pub fn is_cw_unfolded(&self, status_id: &str) -> bool {
        self.unfolded_cws.iter().any(|id| id == status_id)
    }

    pub fn set_statuses(&mut self, items: Vec<Status>, next_max_id: Option<String>, keep_selection: bool) {
        let prev_id = if keep_selection {
            self.statuses.get(self.selected).map(|s| s.id.clone())
        } else {
            None
        };
        self.statuses = items;
        self.next_max_id = next_max_id;
        if let Some(pid) = prev_id {
            if let Some(pos) = self.statuses.iter().position(|s| s.id == pid) {
                self.selected = pos;
                return;
            }
        }
        self.selected = 0;
        self.scroll_top = 0;
    }

    pub fn prepend_live_status(&mut self, st: Status) {
        if self.statuses.iter().any(|existing| existing.id == st.id) {
            return;
        }
        self.statuses.insert(0, st);
        if self.selected > 0 {
            self.selected += 1;
        }
    }

    pub fn apply_updated_status(&mut self, updated: Status) {
        let target_id = updated.display_target().id.clone();
        for item in &mut self.statuses {
            if item.id == updated.id || item.display_target().id == target_id {
                if item.reblog.is_some() && updated.reblog.is_none() {
                    item.reblog = Some(alloc::boxed::Box::new(updated.clone()));
                } else {
                    *item = updated.clone();
                }
            }
        }
        if let ScreenMode::Thread(th) = &mut self.mode {
            for item in &mut th.items {
                if item.id == updated.id || item.display_target().id == target_id {
                    *item = updated.clone();
                }
            }
        }
    }

    pub fn remove_deleted_status(&mut self, status_id: &str) {
        self.statuses
            .retain(|s| s.id != status_id && s.display_target().id != status_id);
        if self.selected >= self.statuses.len() && !self.statuses.is_empty() {
            self.selected = self.statuses.len() - 1;
        }
        if let ScreenMode::Thread(th) = &mut self.mode {
            th.items
                .retain(|s| s.id != status_id && s.display_target().id != status_id);
            if th.items.is_empty() {
                self.mode = ScreenMode::Feed;
            } else if th.selected >= th.items.len() {
                th.selected = th.items.len() - 1;
            }
        }
    }

    pub fn set_notifications(&mut self, items: Vec<Notification>, next_max_id: Option<String>) {
        self.notifications = items;
        self.next_max_id = next_max_id;
        self.unread_notifs = 0;
        self.selected = 0;
        self.scroll_top = 0;
    }

    pub fn set_search_results(&mut self, query: &str, results: SearchResults) {
        self.tab = FeedTab::Search;
        let mut summary = format!(
            "Query \"{}\" -> {} accounts, {} tags, {} posts",
            mastodon::sanitize_inline_field(query, true),
            results.accounts.len(),
            results.hashtags.len(),
            results.statuses.len()
        );
        if !results.accounts.is_empty() {
            summary.push_str(" | Accts: ");
            for (i, a) in results.accounts.iter().take(3).enumerate() {
                if i > 0 {
                    summary.push_str(", ");
                }
                summary.push_str(&a.handle());
            }
        }
        if !results.hashtags.is_empty() {
            summary.push_str(" | Tags: ");
            for (i, t) in results.hashtags.iter().take(3).enumerate() {
                if i > 0 {
                    summary.push_str(", ");
                }
                summary.push('#');
                summary.push_str(t);
            }
        }
        self.search_summary = Some(summary);
        self.statuses = results.statuses;
        self.next_max_id = None;
        self.selected = 0;
        self.scroll_top = 0;
        self.mode = ScreenMode::Feed;
    }

    pub fn open_thread_view(&mut self, focal: Status, ctx: StatusContext) {
        let focal_target_id = focal.display_target().id.clone();
        if focal.has_cw() && !self.is_cw_unfolded(&focal_target_id) {
            self.unfolded_cws.push(focal_target_id);
        }
        let mut items = Vec::with_capacity(ctx.ancestors.len() + 1 + ctx.descendants.len());
        items.extend(ctx.ancestors);
        let focal_index = items.len();
        items.push(focal);
        items.extend(ctx.descendants);
        self.mode = ScreenMode::Thread(ThreadViewState {
            items,
            focal_index,
            selected: focal_index,
            scroll_top: 0,
        });
    }

    pub fn release_compose_lock(&mut self) {
        if let ScreenMode::Compose(draft) = &mut self.mode {
            draft.submitting = false;
        }
    }

    pub fn close_compose(&mut self) {
        self.mode = ScreenMode::Feed;
    }

    fn current_status(&self) -> Option<&Status> {
        match &self.mode {
            ScreenMode::Thread(th) => th.items.get(th.selected),
            ScreenMode::Feed => {
                if self.tab == FeedTab::Notifications {
                    self.notifications
                        .get(self.selected)
                        .and_then(|n| n.status.as_ref())
                } else {
                    self.statuses.get(self.selected)
                }
            }
            ScreenMode::Compose(_) => None,
        }
    }

    fn item_count(&self) -> usize {
        match &self.mode {
            ScreenMode::Thread(th) => th.items.len(),
            ScreenMode::Feed => {
                if self.tab == FeedTab::Notifications {
                    self.notifications.len()
                } else {
                    self.statuses.len()
                }
            }
            ScreenMode::Compose(_) => 0,
        }
    }

    pub fn key(&mut self, key: Key, seed: u64) -> MastAction {
        if self.prompt.is_some() {
            return self.handle_prompt_key(key);
        }
        if matches!(self.mode, ScreenMode::Compose(_)) {
            return self.handle_compose_key(key);
        }

        let code = key.code();
        if code == Code::Esc {
            if matches!(self.mode, ScreenMode::Thread(_)) {
                self.mode = ScreenMode::Feed;
                self.status_line = String::from("Returned to timeline");
                return MastAction::None;
            }
            return MastAction::Quit;
        }
        if code == Code::Tab && matches!(self.mode, ScreenMode::Feed) {
            self.focus = match self.focus {
                PaneFocus::Feed => PaneFocus::Sidebar,
                PaneFocus::Sidebar => PaneFocus::Feed,
            };
            return MastAction::None;
        }

        if self.focus == PaneFocus::Sidebar && matches!(self.mode, ScreenMode::Feed) {
            let cur_idx = FeedTab::ALL_SIDEBAR
                .iter()
                .position(|&t| t == self.tab)
                .unwrap_or(0);
            match code {
                Code::Up => {
                    let next = if cur_idx == 0 {
                        FeedTab::ALL_SIDEBAR.len() - 1
                    } else {
                        cur_idx - 1
                    };
                    let tab = FeedTab::ALL_SIDEBAR[next];
                    self.tab = tab;
                    return MastAction::SwitchTab(tab);
                }
                Code::Down => {
                    let next = (cur_idx + 1) % FeedTab::ALL_SIDEBAR.len();
                    let tab = FeedTab::ALL_SIDEBAR[next];
                    self.tab = tab;
                    return MastAction::SwitchTab(tab);
                }
                Code::Enter | Code::Right => {
                    self.focus = PaneFocus::Feed;
                    return MastAction::None;
                }
                _ => {}
            }
        }

        match code {
            Code::Up => {
                self.move_selection(-1);
                return MastAction::None;
            }
            Code::Down => {
                self.move_selection(1);
                return MastAction::None;
            }
            Code::PageUp => {
                self.move_selection(-5);
                return MastAction::None;
            }
            Code::PageDown => {
                self.move_selection(5);
                return MastAction::None;
            }
            Code::Home => {
                self.set_selection(0);
                return MastAction::None;
            }
            Code::End => {
                let n = self.item_count();
                if n > 0 {
                    self.set_selection(n - 1);
                }
                return MastAction::None;
            }
            Code::Backspace if matches!(self.mode, ScreenMode::Thread(_)) => {
                self.mode = ScreenMode::Feed;
                self.status_line = String::from("Returned to timeline");
                return MastAction::None;
            }
            Code::Enter => {
                if let Some(st) = self.current_status() {
                    let target = st.display_target();
                    let tid = target.id.clone();
                    if !target.spoiler_text.is_empty() && !self.is_cw_unfolded(&tid) {
                        self.unfolded_cws.push(tid);
                        self.status_line =
                            String::from("Content Warning unfolded (press Enter again for thread)");
                        return MastAction::None;
                    }
                    if matches!(self.mode, ScreenMode::Feed) {
                        return MastAction::OpenThread(tid);
                    }
                }
                return MastAction::None;
            }
            _ => {}
        }

        if let Some(ch) = key.latin() {
            match ch {
                'q' | 'Q' => {
                    if matches!(self.mode, ScreenMode::Thread(_)) {
                        self.mode = ScreenMode::Feed;
                        return MastAction::None;
                    }
                    return MastAction::Quit;
                }
                '1' => return self.switch_to(FeedTab::Home),
                '2' => return self.switch_to(FeedTab::Local),
                '3' => return self.switch_to(FeedTab::Federated),
                '4' => return self.switch_to(FeedTab::Notifications),
                '5' => return self.switch_to(FeedTab::Bookmarks),
                '6' => return self.switch_to(FeedTab::Favourites),
                '/' => {
                    self.prompt = Some((PromptKind::Search, String::new()));
                    return MastAction::None;
                }
                'u' | 'U' => return MastAction::Refresh,
                'n' | 'N' if matches!(self.mode, ScreenMode::Feed) => return MastAction::NextPage,
                'w' | 'W' => {
                    if let Some(st) = self.current_status() {
                        let target = st.display_target();
                        if !target.spoiler_text.is_empty() {
                            let tid = target.id.clone();
                            if let Some(pos) = self.unfolded_cws.iter().position(|x| x == &tid) {
                                self.unfolded_cws.remove(pos);
                                self.status_line = String::from("Content Warning folded");
                            } else {
                                self.unfolded_cws.push(tid);
                                self.status_line = String::from("Content Warning unfolded");
                            }
                        }
                    }
                    return MastAction::None;
                }
                't' | 'T' => {
                    if let Some(st) = self.current_status() {
                        return MastAction::OpenThread(st.display_target().id.clone());
                    }
                }
                'b' | 'B' => {
                    if let Some(st) = self.current_status() {
                        let t = st.display_target();
                        return MastAction::ToggleBoost {
                            status_id: t.id.clone(),
                            undo: t.reblogged,
                        };
                    }
                }
                'f' | 'F' => {
                    if let Some(st) = self.current_status() {
                        let t = st.display_target();
                        return MastAction::ToggleFav {
                            status_id: t.id.clone(),
                            undo: t.favourited,
                        };
                    }
                }
                'k' | 'K' => {
                    if let Some(st) = self.current_status() {
                        let t = st.display_target();
                        return MastAction::ToggleBookmark {
                            status_id: t.id.clone(),
                            undo: t.bookmarked,
                        };
                    }
                }
                'd' | 'D' => {
                    if let Some(st) = self.current_status() {
                        let t = st.display_target();
                        if let Some(m) = t.media_attachments.first() {
                            if let Some(u) = m.download_url() {
                                let def_name = format!("ram:{}", m.default_filename());
                                self.prompt = Some((
                                    PromptKind::DownloadMedia {
                                        url: String::from(u),
                                        default_name: def_name.clone(),
                                    },
                                    def_name,
                                ));
                            } else {
                                self.status_line = String::from("Media attachment is still processing on server");
                            }
                        } else {
                            self.status_line = String::from("Selected post has no media attachments");
                        }
                    }
                }
                'c' | 'C' => {
                    let idem = self.make_draft_key(seed);
                    self.mode = ScreenMode::Compose(ComposeDraft::new(idem));
                    return MastAction::None;
                }
                'r' | 'R' => {
                    if let Some(st) = self.current_status().cloned() {
                        let idem = self.make_draft_key(seed);
                        self.mode = ScreenMode::Compose(ComposeDraft::reply(&st, idem));
                    }
                    return MastAction::None;
                }
                _ => {}
            }
        }
        MastAction::None
    }

    fn switch_to(&mut self, tab: FeedTab) -> MastAction {
        self.mode = ScreenMode::Feed;
        self.tab = tab;
        self.focus = PaneFocus::Feed;
        MastAction::SwitchTab(tab)
    }

    fn move_selection(&mut self, delta: isize) {
        let count = self.item_count();
        if count == 0 {
            return;
        }
        let cur = match &self.mode {
            ScreenMode::Thread(th) => th.selected,
            _ => self.selected,
        };
        let next = if delta < 0 {
            cur.saturating_sub((-delta) as usize)
        } else {
            (cur + delta as usize).min(count - 1)
        };
        self.set_selection(next);
    }

    fn set_selection(&mut self, idx: usize) {
        match &mut self.mode {
            ScreenMode::Thread(th) => th.selected = idx,
            _ => self.selected = idx,
        }
    }

    fn handle_prompt_key(&mut self, key: Key) -> MastAction {
        let Some((kind, mut buf)) = self.prompt.take() else {
            return MastAction::None;
        };
        match key.code() {
            Code::Esc => {
                self.status_line = String::from("Cancelled");
                MastAction::None
            }
            Code::Backspace => {
                buf.pop();
                self.prompt = Some((kind, buf));
                MastAction::None
            }
            Code::Enter => {
                let val = String::from(buf.trim());
                if val.is_empty() {
                    self.status_line = String::from("Empty input cancelled");
                    return MastAction::None;
                }
                match kind {
                    PromptKind::Search => MastAction::Search(val),
                    PromptKind::DownloadMedia { url, .. } => {
                        MastAction::DownloadMedia { url, dest_path: val }
                    }
                }
            }
            _ => {
                if let Some(ch) = key.text() {
                    if buf.len() + ch.len_utf8() <= INPUT_MAX_BYTES {
                        buf.push(ch);
                    }
                }
                self.prompt = Some((kind, buf));
                MastAction::None
            }
        }
    }

    fn handle_compose_key(&mut self, key: Key) -> MastAction {
        let max_chars = self.max_characters;
        let ScreenMode::Compose(draft) = &mut self.mode else {
            return MastAction::None;
        };

        if key.code() == Code::Esc {
            self.mode = ScreenMode::Feed;
            self.status_line = String::from("Compose discarded");
            return MastAction::None;
        }

        // Single-submit Idempotency-Key lock (`MC-6.6`): Ctrl+S or F2 submits once.
        if key.is_ctrl('s') || key.code() == Code::F(2) {
            if draft.submitting {
                self.status_line = String::from("Post submission already in flight (MC-6.6)");
                return MastAction::None;
            }
            let used = draft.used_chars();
            if used == 0 && draft.media_path.trim().is_empty() {
                self.status_line = String::from("Cannot publish empty post without media");
                return MastAction::None;
            }
            if used > max_chars {
                self.status_line = format!(
                    "Post exceeds instance character limit ({used}/{max_chars})"
                );
                return MastAction::None;
            }
            draft.submitting = true;
            return MastAction::SubmitPost(draft.clone());
        }

        if key.code() == Code::Tab {
            draft.focus = if key.shift() {
                draft.focus.prev()
            } else {
                draft.focus.next()
            };
            return MastAction::None;
        }

        match draft.focus {
            ComposeField::Visibility => match key.code() {
                Code::Enter | Code::Right | Code::Left => {
                    draft.visibility = draft.visibility.next();
                }
                Code::Down => draft.focus = ComposeField::Cw,
                _ => {
                    if key.text() == Some(' ') {
                        draft.visibility = draft.visibility.next();
                    }
                }
            },
            ComposeField::Cw => {
                edit_single_line(&mut draft.cw, key, ComposeField::Visibility, ComposeField::MediaPath, &mut draft.focus);
            }
            ComposeField::MediaPath => {
                edit_single_line(&mut draft.media_path, key, ComposeField::Cw, ComposeField::AltText, &mut draft.focus);
            }
            ComposeField::AltText => {
                edit_single_line(&mut draft.alt_text, key, ComposeField::MediaPath, ComposeField::Body, &mut draft.focus);
            }
            ComposeField::Body => match key.code() {
                Code::Backspace => {
                    draft.body.pop();
                }
                Code::Enter => {
                    if draft.body.len() < BODY_MAX_BYTES {
                        draft.body.push('\n');
                    }
                }
                Code::Up if !draft.body.contains('\n') => {
                    draft.focus = ComposeField::AltText;
                }
                _ => {
                    if key.is_ctrl('n') {
                        if draft.body.len() < BODY_MAX_BYTES {
                            draft.body.push('\n');
                        }
                    } else if let Some(ch) = key.text() {
                        if draft.body.len() + ch.len_utf8() <= BODY_MAX_BYTES {
                            draft.body.push(ch);
                        }
                    }
                }
            },
        }
        MastAction::None
    }

    // ========================================================================
    // Grid Rendering (`mind::tui::Grid`)
    // ========================================================================

    pub fn draw(&mut self, grid: &mut Grid<'_>, theme: &Theme) -> Option<(usize, usize)> {
        grid.clear(theme.panel);
        if grid.cols < 20 || grid.rows < 6 {
            grid.text_max(0, 0, "mast: window too small", grid.cols, theme.error);
            return None;
        }

        // Top header bar (row 0).
        let top_bar = format!(
            " mast · {} · TLS 1.3 (NO E2EE, MC-12.3) ",
            mastodon::sanitize_inline_field(&self.account_label, true)
        );
        grid.text_padded(0, 0, &top_bar, grid.cols, theme.menu);

        // Bottom key-hint bar (row rows-1) and status line (row rows-2).
        let status_row = grid.rows - 2;
        let hint_row = grid.rows - 1;

        let cursor = match &self.mode {
            ScreenMode::Compose(_) => {
                let area = Rect::new(0, 1, grid.cols, grid.rows.saturating_sub(3));
                self.draw_compose(grid, area, theme)
            }
            ScreenMode::Thread(_) => {
                let area = Rect::new(0, 1, grid.cols, grid.rows.saturating_sub(3));
                self.draw_thread(grid, area, theme);
                None
            }
            ScreenMode::Feed => {
                let area = Rect::new(0, 1, grid.cols, grid.rows.saturating_sub(3));
                self.draw_feed_layout(grid, area, theme);
                None
            }
        };

        if let Some((pkind, pbuf)) = &self.prompt {
            let label = match pkind {
                PromptKind::Search => "Search (/api/v2/search): ",
                PromptKind::DownloadMedia { .. } => "Save media to path: ",
            };
            let line = format!("{label}{pbuf}");
            grid.text_padded(0, status_row, &line, grid.cols, theme.input);
            grid.text_padded(
                0,
                hint_row,
                " Enter: confirm | Esc: cancel",
                grid.cols,
                theme.status,
            );
            let cx = (label.chars().count() + pbuf.chars().count()).min(grid.cols.saturating_sub(1));
            return Some((cx, status_row));
        }

        grid.text_padded(
            0,
            status_row,
            &format!(" {}", mastodon::sanitize_inline_field(&self.status_line, true)),
            grid.cols,
            theme.header,
        );

        let hints = match &self.mode {
            ScreenMode::Compose(_) => {
                " Tab:field | Space:vis | Ctrl+S/F2:publish (MC-6.6) | Esc:cancel"
            }
            ScreenMode::Thread(_) => {
                " Up/Dn:move | Enter/w:CW | r:reply | b:boost | f:fav | k:bkmk | d:dl | Esc:back"
            }
            ScreenMode::Feed => {
                " 1-6:feed | Enter:CW/thread | c:post | r:reply | b:boost f:fav k:bkmk d:dl n:next /:find q:quit"
            }
        };
        grid.text_padded(0, hint_row, hints, grid.cols, theme.status);
        cursor
    }

    fn draw_feed_layout(&mut self, grid: &mut Grid<'_>, area: Rect, theme: &Theme) {
        let show_sidebar = area.w >= 72;
        let main_rect = if show_sidebar {
            let side_w = 18usize;
            let side_rect = Rect::new(area.x, area.y, side_w, area.h);
            let side_frame = if self.focus == PaneFocus::Sidebar {
                theme.header
            } else {
                theme.frame
            };
            grid.frame_titled(side_rect, Line::Single, " Feeds ", side_frame, theme.header);
            let inner = side_rect.inner();
            for (idx, &t) in FeedTab::ALL_SIDEBAR.iter().enumerate() {
                if idx >= inner.h {
                    break;
                }
                let mut label = String::from(t.label());
                if t == FeedTab::Notifications && self.unread_notifs > 0 {
                    label.push_str(&format!(" [{}]", self.unread_notifs));
                }
                let st = if t == self.tab {
                    theme.selected
                } else {
                    theme.panel
                };
                grid.text_padded(inner.x, inner.y + idx, &label, inner.w, st);
            }
            if FeedTab::ALL_SIDEBAR.len() < inner.h && self.tab == FeedTab::Search {
                grid.text_padded(
                    inner.x,
                    inner.y + FeedTab::ALL_SIDEBAR.len(),
                    FeedTab::Search.label(),
                    inner.w,
                    theme.selected,
                );
            }
            Rect::new(area.x + side_w, area.y, area.w - side_w, area.h)
        } else {
            area
        };

        let page_suffix = if self.next_max_id.is_some() {
            " (n: next page) "
        } else {
            " "
        };
        let title = format!(" {}{}", self.tab.title(), page_suffix);
        let frame_style = if self.focus == PaneFocus::Feed {
            theme.header
        } else {
            theme.frame
        };
        grid.frame_titled(main_rect, Line::Single, &title, frame_style, theme.header);
        let mut inner = main_rect.inner();
        if inner.w < 4 || inner.h < 1 {
            return;
        }

        if self.tab == FeedTab::Search {
            if let Some(sum) = &self.search_summary {
                grid.text_padded(inner.x, inner.y, sum, inner.w, theme.accent);
                inner.y += 1;
                inner.h = inner.h.saturating_sub(1);
            }
        }

        if self.tab == FeedTab::Notifications {
            let rendered = render_notifications_lines(&self.notifications, inner.w, self.selected);
            draw_scrolled_blocks(grid, inner, &rendered.0, rendered.1, &mut self.scroll_top, theme);
        } else {
            let rendered = render_statuses_lines(
                &self.statuses,
                &self.unfolded_cws,
                inner.w,
                self.selected,
                None,
            );
            draw_scrolled_blocks(grid, inner, &rendered.0, rendered.1, &mut self.scroll_top, theme);
        }
    }

    fn draw_thread(&mut self, grid: &mut Grid<'_>, area: Rect, theme: &Theme) {
        grid.frame_titled(
            area,
            Line::Single,
            " Thread Context (Esc: back to feed) ",
            theme.header,
            theme.header,
        );
        let inner = area.inner();
        if inner.w < 4 || inner.h < 1 {
            return;
        }
        let ScreenMode::Thread(th) = &mut self.mode else {
            return;
        };
        let rendered = render_statuses_lines(
            &th.items,
            &self.unfolded_cws,
            inner.w,
            th.selected,
            Some(th.focal_index),
        );
        draw_scrolled_blocks(grid, inner, &rendered.0, rendered.1, &mut th.scroll_top, theme);
    }

    fn draw_compose(
        &self,
        grid: &mut Grid<'_>,
        area: Rect,
        theme: &Theme,
    ) -> Option<(usize, usize)> {
        let ScreenMode::Compose(draft) = &self.mode else {
            return None;
        };
        let used = draft.used_chars();
        let max_c = self.max_characters;
        let title = format!(
            " Compose Post — {used}/{max_c} chars{} ",
            if draft.submitting { " [SENDING…]" } else { "" }
        );
        let border_style = if used > max_c {
            theme.error
        } else {
            theme.dialog_frame
        };
        grid.frame_titled(area, Line::Double, &title, border_style, border_style);
        let inner = area.inner();
        if inner.w < 10 || inner.h < 5 {
            return None;
        }

        let mut y = inner.y;
        let mut cursor = None;

        if let Some(rep) = &draft.reply_label {
            grid.text_padded(
                inner.x,
                y,
                &mastodon::sanitize_inline_field(rep, true),
                inner.w,
                theme.accent,
            );
            y += 1;
        }

        // Field 1: Visibility
        let vis_note = if draft.visibility == Visibility::Direct {
            " (mentioned-only; NOT E2EE, server-readable)"
        } else {
            ""
        };
        let vis_line = format!("Visibility: [{}]{}", draft.visibility.as_str(), vis_note);
        let vis_style = if draft.focus == ComposeField::Visibility {
            theme.selected
        } else {
            theme.panel
        };
        grid.text_padded(inner.x, y, &vis_line, inner.w, vis_style);
        y += 1;

        // Field 2: CW
        let cw_style = if draft.focus == ComposeField::Cw {
            theme.input
        } else {
            theme.panel
        };
        let cw_prefix = "CW/Spoiler: ";
        let cw_disp = mastodon::sanitize_inline_field(&draft.cw, true);
        grid.text_padded(inner.x, y, &format!("{cw_prefix}{cw_disp}"), inner.w, cw_style);
        if draft.focus == ComposeField::Cw {
            cursor = Some(((inner.x + cw_prefix.len() + cw_disp.chars().count()).min(inner.right() - 1), y));
        }
        y += 1;

        // Field 3: Media path
        let mp_style = if draft.focus == ComposeField::MediaPath {
            theme.input
        } else {
            theme.panel
        };
        let mp_prefix = "Media file: ";
        grid.text_padded(
            inner.x,
            y,
            &format!("{mp_prefix}{}", draft.media_path),
            inner.w,
            mp_style,
        );
        if draft.focus == ComposeField::MediaPath {
            cursor = Some(((inner.x + mp_prefix.len() + draft.media_path.chars().count()).min(inner.right() - 1), y));
        }
        y += 1;

        // Field 4: Alt text
        let alt_style = if draft.focus == ComposeField::AltText {
            theme.input
        } else {
            theme.panel
        };
        let alt_prefix = "Media alt : ";
        let alt_disp = mastodon::sanitize_inline_field(&draft.alt_text, true);
        grid.text_padded(inner.x, y, &format!("{alt_prefix}{alt_disp}"), inner.w, alt_style);
        if draft.focus == ComposeField::AltText {
            cursor = Some(((inner.x + alt_prefix.len() + alt_disp.chars().count()).min(inner.right() - 1), y));
        }
        y += 1;

        if y < inner.bottom() {
            grid.fill(Rect::new(inner.x, y, inner.w, 1), '─', theme.frame);
            y += 1;
        }

        // Field 5: Multi-line body
        let body_h = inner.bottom().saturating_sub(y);
        if body_h > 0 {
            let body_style = if draft.focus == ComposeField::Body {
                theme.directory
            } else {
                theme.panel
            };
            let wrapped = wrap_text(&mastodon::sanitize_console_text(&draft.body, true), inner.w.max(1));
            let skip = wrapped.len().saturating_sub(body_h);
            for (row_idx, line) in wrapped.iter().skip(skip).enumerate() {
                grid.text_padded(inner.x, y + row_idx, line, inner.w, body_style);
            }
            if draft.focus == ComposeField::Body {
                let last_row = wrapped.len().saturating_sub(1).saturating_sub(skip);
                let last_len = wrapped.last().map_or(0, |l| l.chars().count());
                let cx = (inner.x + last_len).min(inner.right() - 1);
                let cy = (y + last_row).min(inner.bottom() - 1);
                cursor = Some((cx, cy));
            }
        }
        cursor
    }
}

fn edit_single_line(
    buf: &mut String,
    key: Key,
    up_field: ComposeField,
    down_field: ComposeField,
    focus: &mut ComposeField,
) {
    match key.code() {
        Code::Backspace => {
            buf.pop();
        }
        Code::Up => *focus = up_field,
        Code::Down | Code::Enter => *focus = down_field,
        _ => {
            if let Some(ch) = key.text() {
                if buf.len() + ch.len_utf8() <= INPUT_MAX_BYTES {
                    buf.push(ch);
                }
            }
        }
    }
}

#[derive(Clone)]
struct RenderedLine {
    text: String,
    selected: bool,
    accent: bool,
    dim: bool,
}

fn render_statuses_lines(
    statuses: &[Status],
    unfolded_cws: &[String],
    width: usize,
    selected_idx: usize,
    focal_idx: Option<usize>,
) -> (Vec<RenderedLine>, Option<(usize, usize)>) {
    let w = width.max(10);
    let mut lines = Vec::new();
    if statuses.is_empty() {
        lines.push(RenderedLine {
            text: String::from("  (no posts in this view)"),
            selected: false,
            accent: false,
            dim: true,
        });
        return (lines, None);
    }

    let mut sel_range = None;
    for (idx, st) in statuses.iter().enumerate() {
        let is_sel = idx == selected_idx;
        let start_line = lines.len();

        if st.reblog.is_some() {
            lines.push(RenderedLine {
                text: format!(
                    " {} boosted by {}",
                    if is_sel { ">" } else { " " },
                    st.account.header_label()
                ),
                selected: is_sel,
                accent: false,
                dim: true,
            });
        }

        let target = st.display_target();
        let prefix = match focal_idx {
            Some(fi) if fi == idx => "*FOCAL* ",
            Some(fi) if idx < fi => "anc | ",
            Some(_) => "rep | ",
            None => "",
        };
        let marker = if is_sel { ">" } else { " " };
        let edited = if target.edited_at.is_some() { " (ed)" } else { "" };
        lines.push(RenderedLine {
            text: format!(
                "{marker} {prefix}{} · {}{} [{}]",
                target.account.header_label(),
                target.short_timestamp(),
                edited,
                target.visibility.short_badge()
            ),
            selected: is_sel,
            accent: true,
            dim: false,
        });

        let cw_folded = !target.spoiler_text.is_empty()
            && !unfolded_cws.iter().any(|id| id == &target.id);
        if !target.spoiler_text.is_empty() {
            let hint = if cw_folded {
                "Enter to unfold"
            } else {
                "unfolded — w to fold, Enter for thread"
            };
            lines.push(RenderedLine {
                text: format!("  [CW: {} — {hint}]", target.spoiler_text),
                selected: is_sel,
                accent: true,
                dim: false,
            });
        }

        if !cw_folded {
            for wrapped in wrap_text(&target.content_text, w.saturating_sub(3)) {
                lines.push(RenderedLine {
                    text: format!("  {wrapped}"),
                    selected: is_sel,
                    accent: false,
                    dim: false,
                });
            }
            for media in &target.media_attachments {
                lines.push(RenderedLine {
                    text: format!("  {}", media.placeholder()),
                    selected: is_sel,
                    accent: true,
                    dim: false,
                });
            }
            if let Some(poll) = &target.poll {
                for pl in poll.format_lines() {
                    lines.push(RenderedLine {
                        text: pl,
                        selected: is_sel,
                        accent: false,
                        dim: false,
                    });
                }
            }
        }

        let b_flag = if target.reblogged { "[B*]" } else { "b" };
        let f_flag = if target.favourited { "[F*]" } else { "f" };
        let k_flag = if target.bookmarked { " [K*]" } else { "" };
        lines.push(RenderedLine {
            text: format!(
                "  #{} · rep:{} {}:{} {}:{}{}",
                target.id,
                target.replies_count,
                b_flag,
                target.reblogs_count,
                f_flag,
                target.favourites_count,
                k_flag
            ),
            selected: is_sel,
            accent: false,
            dim: true,
        });

        let end_line = lines.len();
        if is_sel {
            sel_range = Some((start_line, end_line));
        }

        lines.push(RenderedLine {
            text: String::new(),
            selected: false,
            accent: false,
            dim: true,
        });
    }

    (lines, sel_range)
}

fn render_notifications_lines(
    notifs: &[Notification],
    width: usize,
    selected_idx: usize,
) -> (Vec<RenderedLine>, Option<(usize, usize)>) {
    let w = width.max(10);
    let mut lines = Vec::new();
    if notifs.is_empty() {
        lines.push(RenderedLine {
            text: String::from("  (no notifications)"),
            selected: false,
            accent: false,
            dim: true,
        });
        return (lines, None);
    }
    let mut sel_range = None;
    for (idx, n) in notifs.iter().enumerate() {
        let is_sel = idx == selected_idx;
        let start = lines.len();
        let mult = if n.notifications_count > 1 {
            format!(" (+{} more)", n.notifications_count - 1)
        } else {
            String::new()
        };
        lines.push(RenderedLine {
            text: format!(
                "{} [{}] {} · {}{} ({})",
                if is_sel { ">" } else { " " },
                n.id,
                n.kind,
                n.account.header_label(),
                mult,
                mastodon::short_iso_timestamp(&n.created_at)
            ),
            selected: is_sel,
            accent: true,
            dim: false,
        });
        if let Some(st) = &n.status {
            let summary = if !st.spoiler_text.is_empty() {
                format!("[CW: {}]", st.spoiler_text)
            } else {
                st.content_text.clone()
            };
            for wl in wrap_text(&summary, w.saturating_sub(4)).into_iter().take(2) {
                lines.push(RenderedLine {
                    text: format!("   {wl}"),
                    selected: is_sel,
                    accent: false,
                    dim: false,
                });
            }
        }
        let end = lines.len();
        if is_sel {
            sel_range = Some((start, end));
        }
    }
    (lines, sel_range)
}

fn draw_scrolled_blocks(
    grid: &mut Grid<'_>,
    area: Rect,
    lines: &[RenderedLine],
    sel_range: Option<(usize, usize)>,
    scroll_top: &mut usize,
    theme: &Theme,
) {
    if area.h == 0 {
        return;
    }
    if let Some((start, end)) = sel_range {
        if start < *scroll_top {
            *scroll_top = start;
        } else if end > *scroll_top + area.h {
            *scroll_top = end.saturating_sub(area.h).min(start);
        }
    }
    if *scroll_top >= lines.len() {
        *scroll_top = 0;
    }
    for row in 0..area.h {
        let idx = *scroll_top + row;
        if let Some(line) = lines.get(idx) {
            let st = if line.selected {
                theme.selected
            } else if line.accent {
                theme.accent
            } else if line.dim {
                theme.dim
            } else {
                theme.panel
            };
            grid.text_padded(area.x, area.y + row, &line.text, area.w, st);
        } else {
            grid.text_padded(area.x, area.y + row, "", area.w, theme.panel);
        }
    }
}

pub fn wrap_text(text: &str, max_cols: usize) -> Vec<String> {
    let width = max_cols.max(4);
    let mut out = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut cur = String::new();
        let mut cur_len = 0usize;
        for word in raw_line.split(' ') {
            let wlen = word.chars().count();
            if cur_len == 0 {
                if wlen <= width {
                    cur.push_str(word);
                    cur_len = wlen;
                } else {
                    for ch in word.chars() {
                        cur.push(ch);
                        cur_len += 1;
                        if cur_len == width {
                            out.push(core::mem::take(&mut cur));
                            cur_len = 0;
                        }
                    }
                }
            } else if cur_len + 1 + wlen <= width {
                cur.push(' ');
                cur.push_str(word);
                cur_len += 1 + wlen;
            } else {
                out.push(core::mem::take(&mut cur));
                cur_len = 0;
                if wlen <= width {
                    cur.push_str(word);
                    cur_len = wlen;
                } else {
                    for ch in word.chars() {
                        cur.push(ch);
                        cur_len += 1;
                        if cur_len == width {
                            out.push(core::mem::take(&mut cur));
                            cur_len = 0;
                        }
                    }
                }
            }
        }
        if !cur.is_empty() || out.is_empty() {
            out.push(cur);
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}
