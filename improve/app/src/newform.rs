//! A new request typed in `improve window` (100003-APP-0202, item 5): its kind, title, text and visibility, checked as
//! `improve new`'s form is (improve/proto's `form::Request::check`), sent only by Submit. Its draft's text, kept on the
//! device when the hub is not reached. No system call: `main.rs` sends it and keeps the draft (tests/improve_host.rs).

use crate::form::{self, Error, Kind, Visibility};
use crate::keys::{Code, Key};
use crate::tui::{Grid, Rect, Theme};
use crate::window::Target;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The draft file's first line; another is refused by its name (MC-12.4).
pub const DRAFT_HEAD: &str = "improve draft 1";

/// A field of the form, in the order Tab goes through them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field { Kind, Title, Text, Visibility, Submit, Drop }

pub const FIELDS: [Field; 6] = [Field::Kind, Field::Title, Field::Text, Field::Visibility, Field::Submit, Field::Drop];

/// What a key did to the form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit { Nothing, Submit, Leave, Drop }

/// The form: a client's ID kept from its first send, so that a draft sent again is filed once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form { pub client_id: String, pub kind: Kind, pub title: String, pub text: String, pub visibility: Visibility, pub field: Field }

impl Form {
    pub fn new(client_id: String) -> Self {
        Self { client_id, kind: Kind::Fault, title: String::new(), text: String::new(), visibility: Visibility::Public, field: Field::Kind }
    }

    /// The request it sends: never about security, never named (those stay `improve new`'s flags).
    pub fn request(&self) -> form::Request {
        form::Request { client_id: self.client_id.clone(), kind: self.kind, title: String::from(self.title.trim()), text: String::from(self.text.trim_end()),
                        visibility: self.visibility, security: false, named: false, attachments: Vec::new() }
    }

    /// Checked as `improve new`'s form is, within the bounds every band shares; a band's own (its links) the hub checks
    /// and says. A refusal names the field to change.
    pub fn check(&self) -> Result<form::Request, (Field, String)> {
        let request = self.request();
        let widest = &crate::trust::BANDS[crate::trust::BANDS.len() - 1];
        request.check(widest).map(|_| request).map_err(|e| said(e))
    }

    /// One key: Tab and the arrows go through the fields, Left and Right change a choice, a title or a text is typed.
    pub fn key(&mut self, key: Key) -> Edit {
        let at = FIELDS.iter().position(|f| *f == self.field).unwrap_or(0);
        let next = FIELDS[(at + 1) % FIELDS.len()];
        let back = FIELDS[(at + FIELDS.len() - 1) % FIELDS.len()];
        match key.code() {
            Code::Esc => return Edit::Leave,
            Code::Tab if key.shift() => self.field = back,
            Code::Tab | Code::Down => self.field = next,
            Code::Up => self.field = back,
            Code::Left => self.turn(false),
            Code::Right => self.turn(true),
            Code::Backspace => { match self.field { Field::Title => { self.title.pop(); } Field::Text => { self.text.pop(); } _ => {} } }
            Code::Enter => match self.field {
                Field::Text => if self.text.len() < form::TEXT_MAX { self.text.push('\n') },
                Field::Submit => return Edit::Submit,
                Field::Drop => return Edit::Drop,
                _ => self.field = next,
            },
            _ => match (self.field, key.text()) {
                (Field::Title, Some(c)) => if self.title.chars().count() < form::TITLE_MAX { self.title.push(c) },
                (Field::Text, Some(c)) => if self.text.len() + c.len_utf8() <= form::TEXT_MAX { self.text.push(c) },
                (Field::Kind | Field::Visibility, Some(' ')) => self.turn(true),
                _ => {}
            },
        }
        Edit::Nothing
    }

    // Left or Right: the next kind or visibility, or between Submit and Drop.
    fn turn(&mut self, forward: bool) {
        let step = if forward { 1 } else { Kind::ALL.len() - 1 };
        match self.field {
            Field::Kind => self.kind = Kind::ALL[(Kind::ALL.iter().position(|k| *k == self.kind).unwrap_or(0) + step) % Kind::ALL.len()],
            Field::Visibility => self.visibility = if self.visibility == Visibility::Public { Visibility::Private } else { Visibility::Public },
            Field::Submit if forward => self.field = Field::Drop,
            Field::Drop if !forward => self.field = Field::Submit,
            _ => {}
        }
    }

    /// The draft's text: a head naming its version, then its fields, then its text whole.
    pub fn draft(&self) -> String {
        format!("{DRAFT_HEAD}\nclient_id {}\nkind {}\nvisibility {}\ntitle {}\n\n{}", self.client_id, self.kind.name(), self.visibility.name(), self.title, self.text)
    }

    /// A draft read back; the text after the blank line is the request's text as it was typed.
    pub fn from_draft(text: &str) -> Result<Form, String> {
        let (head, body) = text.split_once("\n\n").ok_or("a draft with no text after its fields")?;
        let mut lines = head.split('\n');
        match lines.next() {
            Some(DRAFT_HEAD) => {}
            Some(other) => return Err(format!("{other:?} is not a draft this improve reads ({DRAFT_HEAD})")),
            None => return Err("an empty draft".into()),
        }
        let mut form = Form::new(String::new());
        for line in lines {
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            match key {
                "client_id" => form.client_id = String::from(value),
                "kind" => form.kind = Kind::from_name(value).ok_or_else(|| format!("{value:?} is not a kind"))?,
                "visibility" => form.visibility = Visibility::from_name(value).ok_or_else(|| format!("{value:?} is not a visibility"))?,
                "title" => form.title = String::from(value),
                _ => return Err(format!("{key:?} is not a draft's field")),
            }
        }
        form.text = String::from(body);
        Ok(form)
    }

    /// The form drawn in `body`; the cursor, in the title or the text being typed. Each field's rows are a place to tap
    /// in `targets`, and over them a choice's arrows and value, Submit and Drop (100003-APP-0202, item 3).
    pub fn draw(&self, grid: &mut Grid, body: Rect, theme: &Theme, targets: &mut Vec<(Rect, Target)>) -> Option<(usize, usize)> {
        let (x0, w) = (body.x, body.w);
        if w < 8 || body.h < 6 { return None; }
        // A label column, or labels above their values when the window is narrow (a phone upright).
        let narrow = w < 40;
        let label_w = if narrow { 0 } else { 12 };
        let value_x = x0 + 1 + label_w;
        let value_w = w.saturating_sub(label_w + 2).max(1);
        let mut y = body.y;
        let mut cursor = None;
        let style = |f: Field| if self.field == f { theme.selected } else { theme.panel };
        let label = |grid: &mut Grid, y: &mut usize, text: &str, f: Field| {
            grid.text_max(x0 + 1, *y, text, w.saturating_sub(1), if self.field == f { theme.header } else { theme.dim });
            if narrow { *y += 1; }
        };
        // The kind and the visibility: a choice between arrows; a tap on `<` turns it back, on the rest on.
        let choice = |grid: &mut Grid, targets: &mut Vec<(Rect, Target)>, y: usize, value: &str, f: Field| {
            let text = format!("< {value} >");
            let len = text.chars().count().min(value_w);
            grid.fill(Rect::new(value_x, y, len, 1), ' ', style(f));
            grid.text_max(value_x, y, &text, value_w, style(f));
            targets.push((Rect::new(value_x, y, len, 1), Target::Turn(f, true)));
            targets.push((Rect::new(value_x, y, 1, 1), Target::Turn(f, false)));
        };
        // A field's rows, from its label to its value's last.
        let rows = |targets: &mut Vec<(Rect, Target)>, from: usize, to: usize, f: Field| targets.push((Rect::new(x0, from, w, to + 1 - from), Target::Field(f)));
        let from = y;
        label(grid, &mut y, "Kind", Field::Kind);
        rows(targets, from, y, Field::Kind);
        choice(grid, targets, y, self.kind.name(), Field::Kind);
        y += 1;
        let from = y;
        label(grid, &mut y, "Title", Field::Title);
        rows(targets, from, y, Field::Title);
        let shown: String = self.title.chars().skip(self.title.chars().count().saturating_sub(value_w - 1)).collect();
        grid.fill(Rect::new(value_x, y, value_w, 1), ' ', if self.field == Field::Title { theme.input } else { theme.status });
        let end = grid.text_max(value_x, y, &shown, value_w, if self.field == Field::Title { theme.input } else { theme.status });
        if self.field == Field::Title { cursor = Some((value_x + end.min(value_w - 1), y)); }
        y += 1;
        let from = y;
        label(grid, &mut y, "Text", Field::Text);
        // The text's last lines that fit, wrapped to the value's width.
        let rows_left = (body.y + body.h).saturating_sub(y + if narrow { 4 } else { 3 }).max(1);
        let mut wrapped = crate::window::wrap(&self.text, value_w - 1);
        if wrapped.is_empty() { wrapped.push(String::new()); }
        let first = wrapped.len().saturating_sub(rows_left);
        let text_style = if self.field == Field::Text { theme.input } else { theme.status };
        grid.fill(Rect::new(value_x, y, value_w, rows_left), ' ', text_style);
        for (i, line) in wrapped.iter().skip(first).enumerate() {
            let end = grid.text_max(value_x, y + i, line, value_w, text_style);
            if self.field == Field::Text && first + i == wrapped.len() - 1 { cursor = Some((value_x + end.min(value_w - 1), y + i)); }
        }
        y += rows_left;
        rows(targets, from, y - 1, Field::Text);
        let from = y;
        label(grid, &mut y, "Visibility", Field::Visibility);
        rows(targets, from, y, Field::Visibility);
        choice(grid, targets, y, self.visibility.name(), Field::Visibility);
        y += 1;
        if y < body.y + body.h {
            let (submit, drop) = ("[ Submit ]", "[ Drop ]");
            grid.text_max(value_x, y, submit, value_w, style(Field::Submit));
            grid.text_max(value_x + submit.len() + 2, y, drop, value_w.saturating_sub(submit.len() + 2), style(Field::Drop));
            targets.push((Rect::new(value_x, y, submit.len(), 1), Target::Field(Field::Submit)));
            targets.push((Rect::new(value_x + submit.len() + 2, y, drop.len(), 1), Target::Field(Field::Drop)));
        }
        cursor
    }

    /// The keys the bottom row names for the field chosen.
    pub fn keys(&self) -> &'static str {
        match self.field {
            Field::Kind | Field::Visibility => " ←→ change  Tab next  Esc leave, kept",
            Field::Title => " Enter next  Tab next  Esc leave, kept",
            Field::Text => " Enter new line  Tab next  Esc leave, kept",
            Field::Submit => " Enter send it  Tab next  Esc leave, kept",
            Field::Drop => " Enter drop it  Tab next  Esc leave, kept",
        }
    }
}

/// A refusal of the form in words: the field and what to change.
pub fn said(e: Error) -> (Field, String) {
    let field = |name: &str| match name { "title" => Field::Title, "text" => Field::Text, "visibility" => Field::Visibility, "kind" => Field::Kind, _ => Field::Submit };
    match e {
        Error::Empty(f) => (field(f), format!("The {f} is empty: type it first")),
        Error::TooLong(f, most) if f == "text" => (field(f), format!("The text is longer than {most} bytes")),
        Error::TooLong(f, most) => (field(f), format!("The {f} is longer than {most} characters")),
        Error::Control(f) => (field(f), format!("The {f} holds a control character")),
        Error::Value(f) => (field(f), format!("The {f} is not one the hub takes")),
        Error::Links(most) => (Field::Text, format!("More than {most} links in the title and the text")),
        Error::Count(f, most) => (field(f), format!("More than {most} of {f}")),
        Error::Size(f, most) => (field(f), format!("The {f} is larger than {most} bytes")),
    }
}
