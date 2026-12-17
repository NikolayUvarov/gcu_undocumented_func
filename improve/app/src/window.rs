//! `improve window` (100003-APP-0163): MIND Hub's requests in a text window, drawn by `tui`. The list, a request with
//! its thread, and the user's answers typed on the bottom line. No system call: a key returns what it asks the
//! program to do (`Ask`), which `main.rs` does with the hub (tests/improve_host.rs).

use crate::keys::{Code, Key};
use crate::newform::{Edit, Form};
use crate::tui::{Grid, Rect, Style, Theme};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The most characters typed on the bottom line: the hub's bound on a message's text.
pub const TYPED_MAX: usize = 4000;

/// What waits on a request: the user's answer to a question or a proposal, the user's check, or the admin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waits { Nothing, Question, Proposal, Check, Admin }

impl Waits {
    pub fn said(self) -> &'static str {
        match self { Waits::Nothing => "", Waits::Question => "a question for you", Waits::Proposal => "a proposal for you", Waits::Check => "your check", Waits::Admin => "the admin" }
    }
}

/// A request in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row { pub id: u64, pub state: String, pub title: String, pub waits: Waits }

/// A message of a thread: its number, what it is (`question`, `answer to #2, accepting it`), its author, its text, and
/// whether it waits for the user's answer (`Question` or `Proposal`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Post { pub n: u64, pub said: String, pub author: String, pub text: String, pub open: Waits }

/// A request opened: its title, the line of its kind and state, its text, a note on the release, its thread, and
/// whether its check waits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request { pub id: u64, pub title: String, pub head: String, pub text: String, pub note: Option<String>, pub thread: Vec<Post>, pub check: bool }

impl Request {
    /// The first message that waits for the user's answer of this kind.
    pub fn open(&self, kind: Waits) -> Option<u64> { self.thread.iter().find(|p| p.open == kind).map(|p| p.n) }
}

/// A verdict on the release the machine runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict { Works, Partly, DoesNotWork }

impl Verdict {
    pub fn name(self) -> &'static str { match self { Verdict::Works => "works", Verdict::Partly => "partly", Verdict::DoesNotWork => "does-not-work" } }
}

/// What the line typed at the bottom becomes: a comment, the answer to a question, a proposal corrected or declined,
/// a verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compose { Comment, Answer(u64), Correct(u64), Decline(u64), Verdict(Verdict) }

impl Compose {
    /// The bottom line's label.
    pub fn label(self) -> String {
        match self {
            Compose::Comment => String::from("Comment"),
            Compose::Answer(n) => format!("Answer to #{n}"),
            Compose::Correct(n) => format!("Correction of #{n}"),
            Compose::Decline(n) => format!("Why you decline #{n}"),
            Compose::Verdict(v) => format!("It {}: what you saw", match v { Verdict::Works => "works", Verdict::Partly => "partly works", Verdict::DoesNotWork => "does not work" }),
        }
    }
}

/// What a key asks the program to do: a new request begun (`Begin`, a form with a fresh client's ID), kept as a draft
/// when left (`Keep`), dropped with its draft (`Drop`), or sent (`Submit`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask { Nothing, Quit, List, Open(u64), Send { id: u64, compose: Compose, text: String }, Accept { id: u64, proposal: u64 }, Begin, Keep, Drop, Submit }

/// Where the window is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode { List, Request, Typing { compose: Compose, line: String }, New }

/// The window's state; `form`, a new request being typed, kept while the window is open.
#[derive(Clone, Debug)]
pub struct Window { pub rows: Vec<Row>, pub selected: usize, pub request: Option<Request>, pub scroll: usize, pub mode: Mode, pub status: String, pub form: Option<Form>, page: usize }

impl Default for Window { fn default() -> Self { Self::new() } }

impl Window {
    pub fn new() -> Self { Self { rows: Vec::new(), selected: 0, request: None, scroll: 0, mode: Mode::List, status: String::new(), form: None, page: 10 } }

    /// A new request's form shown: a fresh one, or a draft read back.
    pub fn begin(&mut self, form: Form) {
        self.form = Some(form);
        self.mode = Mode::New;
    }

    /// The list read again: the same request chosen, if it is still there.
    pub fn listed(&mut self, rows: Vec<Row>) {
        let was = self.rows.get(self.selected).map(|r| r.id);
        self.rows = rows;
        self.selected = was.and_then(|id| self.rows.iter().position(|r| r.id == id)).unwrap_or(0).min(self.rows.len().saturating_sub(1));
    }

    /// A request read: shown, at the top when it is another one.
    pub fn opened(&mut self, request: Request) {
        if self.request.as_ref().map(|r| r.id) != Some(request.id) { self.scroll = 0; }
        self.request = Some(request);
        if !matches!(self.mode, Mode::Typing { .. }) { self.mode = Mode::Request; }
    }

    /// What a key asks.
    pub fn key(&mut self, key: Key) -> Ask {
        let page = self.page.max(1);
        match &mut self.mode {
            Mode::List => {
                let last = self.rows.len().saturating_sub(1);
                match key.code() {
                    Code::Up => self.selected = self.selected.saturating_sub(1),
                    Code::Down => self.selected = (self.selected + 1).min(last),
                    Code::PageUp => self.selected = self.selected.saturating_sub(page),
                    Code::PageDown => self.selected = (self.selected + page).min(last),
                    Code::Home => self.selected = 0,
                    Code::End => self.selected = last,
                    Code::Enter => return self.rows.get(self.selected).map_or(Ask::Nothing, |r| Ask::Open(r.id)),
                    Code::Esc | Code::F(10) => return Ask::Quit,
                    Code::F(5) => return Ask::List,
                    _ => match key.text() {
                        Some('q') => return Ask::Quit,
                        Some('g') => return Ask::List,
                        // A new request: the one being typed, as it was left, or a fresh form.
                        Some('n') if self.form.is_some() => { self.mode = Mode::New; self.status = String::from("Your new request, as you left it"); }
                        Some('n') => return Ask::Begin,
                        _ => {}
                    },
                }
                Ask::Nothing
            }
            Mode::New => {
                let Some(form) = self.form.as_mut() else { self.mode = Mode::List; return Ask::Nothing };
                match form.key(key) {
                    Edit::Nothing => Ask::Nothing,
                    Edit::Leave => { self.mode = Mode::List; Ask::Keep }
                    Edit::Drop => { (self.form, self.mode) = (None, Mode::List); self.status = String::from("The new request dropped, and its draft"); Ask::Drop }
                    Edit::Submit => match form.check() {
                        Err((field, why)) => { form.field = field; self.status = why; Ask::Nothing }
                        Ok(_) => { self.status = String::from("Sending the new request…"); Ask::Submit }
                    },
                }
            }
            Mode::Request => {
                let Some(r) = self.request.as_ref() else { self.mode = Mode::List; return Ask::List };
                let id = r.id;
                match key.code() {
                    Code::Up => self.scroll = self.scroll.saturating_sub(1),
                    Code::Down => self.scroll += 1,
                    Code::PageUp => self.scroll = self.scroll.saturating_sub(page),
                    Code::PageDown => self.scroll += page,
                    Code::Home => self.scroll = 0,
                    Code::End => self.scroll = usize::MAX,
                    Code::Esc | Code::F(10) => { self.mode = Mode::List; self.request = None; return Ask::List }
                    Code::F(5) => return Ask::Open(id),
                    _ => {
                        let typed = |compose| Mode::Typing { compose, line: String::new() };
                        match key.text() {
                            Some('g') => return Ask::Open(id),
                            Some('r') => self.mode = typed(Compose::Comment),
                            Some('a') => match r.open(Waits::Question) {
                                Some(n) => self.mode = typed(Compose::Answer(n)),
                                None => self.status = String::from("No question of the agents waits for your answer"),
                            },
                            Some(c @ ('y' | 'c' | 'd')) => match r.open(Waits::Proposal) {
                                Some(n) if c == 'y' => { self.status = format!("Accepting proposal #{n}…"); return Ask::Accept { id, proposal: n } }
                                Some(n) => self.mode = typed(if c == 'c' { Compose::Correct(n) } else { Compose::Decline(n) }),
                                None => self.status = String::from("No proposal of the agents waits for your answer"),
                            },
                            Some(c @ ('1' | '2' | '3')) if r.check => {
                                self.mode = typed(Compose::Verdict(match c { '1' => Verdict::Works, '2' => Verdict::Partly, _ => Verdict::DoesNotWork }));
                            }
                            Some('1' | '2' | '3') => self.status = String::from("Its check does not wait: the release that carries it is not on this machine yet"),
                            _ => {}
                        }
                    }
                }
                Ask::Nothing
            }
            Mode::Typing { compose, line } => {
                let compose = *compose;
                match key.code() {
                    Code::Esc => { self.mode = Mode::Request; self.status = String::from("Not sent"); Ask::Nothing }
                    Code::Backspace => { line.pop(); Ask::Nothing }
                    Code::Enter => {
                        let text = String::from(line.trim());
                        if text.is_empty() { self.status = String::from("Type the text first, or Esc"); return Ask::Nothing; }
                        let id = self.request.as_ref().map_or(0, |r| r.id);
                        self.mode = Mode::Request;
                        self.status = String::from("Sending…");
                        Ask::Send { id, compose, text }
                    }
                    _ => {
                        if let Some(c) = key.text() { if line.chars().count() < TYPED_MAX { line.push(c); } }
                        Ask::Nothing
                    }
                }
            }
        }
    }

    /// The window drawn into `grid`; the cursor, while a line is typed.
    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
        let area = grid.area();
        let (w, h) = (area.w, area.h);
        grid.clear(theme.panel);
        if w == 0 || h < 4 { return None; }
        self.page = h.saturating_sub(4).max(1);
        let body = Rect::new(0, 1, w, h - 3);
        let head = match &self.request {
            _ if self.mode == Mode::New => String::from(" MIND Hub: a new request"),
            Some(r) if !matches!(self.mode, Mode::List) => format!(" MIND Hub: #{} {}", r.id, r.title),
            _ => format!(" MIND Hub: your requests ({})", self.rows.len()),
        };
        grid.fill(Rect::new(0, 0, w, 1), ' ', theme.header);
        grid.text_max(0, 0, &head, w, theme.header);
        let mut form_cursor = None;
        match (&self.mode, &self.request, &self.form) {
            (Mode::New, _, Some(form)) => form_cursor = form.draw(grid, body, theme),
            (Mode::List | Mode::New, _, _) | (_, None, _) => self.draw_list(grid, body, theme),
            (_, Some(_), _) => self.draw_request(grid, body, theme),
        }
        // The status line, or the line being typed; the keys.
        grid.fill(Rect::new(0, h - 2, w, 1), ' ', theme.status);
        let cursor = if let Mode::Typing { compose, line } = &self.mode {
            let label = format!(" {}: ", compose.label());
            let room = w.saturating_sub(label.chars().count() + 1);
            let shown: String = line.chars().skip(line.chars().count().saturating_sub(room)).collect();
            grid.fill(Rect::new(0, h - 2, w, 1), ' ', theme.input);
            let x = grid.text_max(0, h - 2, &label, w, theme.input);
            let x = x + grid.text_max(x, h - 2, &shown, w.saturating_sub(x), theme.input);
            Some((x.min(w - 1), h - 2))
        } else {
            grid.text_max(0, h - 2, &format!(" {}", self.status), w, theme.status);
            form_cursor
        };
        grid.fill(Rect::new(0, h - 1, w, 1), ' ', theme.fkey_label);
        grid.text_max(0, h - 1, &self.keys(), w, theme.fkey_label);
        cursor
    }

    /// The keys the bottom row names now.
    pub fn keys(&self) -> String {
        match (&self.mode, &self.request) {
            (Mode::New, _) => String::from(self.form.as_ref().map_or("", |f| f.keys())),
            (Mode::Typing { .. }, _) => String::from(" Enter send  Esc drop  Backspace erase"),
            (Mode::Request, Some(r)) => {
                let mut keys = String::from(" r comment");
                if let Some(n) = r.open(Waits::Question) { keys += &format!("  a answer #{n}"); }
                if let Some(n) = r.open(Waits::Proposal) { keys += &format!("  y accept #{n}  c correct  d decline"); }
                if r.check { keys += "  1 works  2 partly  3 does not work"; }
                keys + "  g read again  Esc back"
            }
            _ => String::from(" ↑↓ choose  Enter open  n new  g read again  Esc quit"),
        }
    }

    fn draw_list(&mut self, grid: &mut Grid, body: Rect, theme: &Theme) {
        if self.rows.is_empty() {
            grid.text_max(1, body.y, "No requests yet: n files one.", body.w.saturating_sub(1), theme.dim);
            return;
        }
        let visible = body.h.max(1);
        let first = self.selected.saturating_sub(visible - 1).min(self.rows.len().saturating_sub(visible));
        for (i, row) in self.rows.iter().enumerate().skip(first).take(visible) {
            let y = body.y + i - first;
            let style = if i == self.selected { theme.selected } else { theme.panel };
            if i == self.selected { grid.fill(Rect::new(0, y, body.w, 1), ' ', style); }
            let waits = if row.waits == Waits::Nothing { String::new() } else { format!("  [{}]", row.waits.said()) };
            let line = format!(" #{:<5} {:<15} {}", row.id, row.state, row.title);
            let room = body.w.saturating_sub(waits.chars().count());
            let x = grid.text_max(0, y, &line, room, style);
            if !waits.is_empty() { grid.text_max(x, y, &waits, body.w.saturating_sub(x), if i == self.selected { style } else { theme.marked }); }
        }
    }

    fn draw_request(&mut self, grid: &mut Grid, body: Rect, theme: &Theme) {
        let Some(r) = &self.request else { return };
        let lines = lines(r, body.w.saturating_sub(2), theme);
        let visible = body.h.max(1);
        self.scroll = self.scroll.min(lines.len().saturating_sub(visible));
        for (i, (text, style)) in lines.iter().skip(self.scroll).take(visible).enumerate() {
            grid.text_max(1, body.y + i, text, body.w.saturating_sub(1), *style);
        }
    }
}

/// A request's lines at `width`: its head, its text, the note, then each message, its first line naming it.
pub fn lines(r: &Request, width: usize, theme: &Theme) -> Vec<(String, Style)> {
    let mut out: Vec<(String, Style)> = Vec::new();
    out.push((r.head.clone(), theme.dim));
    out.push((String::new(), theme.panel));
    for l in wrap(&r.text, width) { out.push((l, theme.panel)); }
    if let Some(note) = &r.note {
        out.push((String::new(), theme.panel));
        for l in wrap(note, width) { out.push((l, theme.accent)); }
    }
    for p in &r.thread {
        out.push((String::new(), theme.panel));
        let waits = match p.open { Waits::Question | Waits::Proposal => " (waits for your answer)", _ => "" };
        out.push((format!("#{} {}, {}{waits}", p.n, p.said, p.author), if p.open == Waits::Nothing { theme.header } else { theme.marked }));
        for l in wrap(&p.text, width.saturating_sub(2)) { out.push((format!("  {l}"), theme.panel)); }
    }
    out
}

/// `text` in lines of at most `width` characters: at spaces where it can, a word longer than a line cut.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut count = 0;
        for word in paragraph.split(' ') {
            let mut word: Vec<char> = word.chars().collect();
            // A word that would not fit on a line of its own is cut.
            while word.len() > width {
                if count > 0 { out.push(core::mem::take(&mut line)); count = 0; }
                out.push(word.drain(..width).collect());
            }
            let n = word.len();
            if count > 0 && count + 1 + n > width { out.push(core::mem::take(&mut line)); count = 0; }
            if count > 0 { line.push(' '); count += 1; }
            line.extend(word);
            count += n;
        }
        out.push(line);
    }
    out
}
