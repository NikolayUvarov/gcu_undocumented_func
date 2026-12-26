//! The functions, types, sections and headings of a file as a list to go to one from (257-APP-0319), narrowed by what is typed.
use crate::document::Document;
use crate::keys::{Code, Key};
use crate::tui::names::{Named, C_AHEAD};
use crate::tui::widgets::{Edit, InputLine, ListState};
use alloc::string::String;
use alloc::vec::Vec;

/// The most that are listed of one file.
pub const MOST: usize = 10_000;
/// The bytes of a line that are looked at and shown.
const SHOWN: usize = 200;

/// One of them: its line, how deep it is among the others, and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading { pub line: usize, pub level: usize, pub text: String }

pub struct Outline {
    pub all: Vec<Heading>,
    /// Whether there are more than are listed.
    pub more: bool,
    pub typed: InputLine,
    /// Those that have what is typed, and the one chosen among them.
    pub shown: Vec<usize>,
    pub list: ListState,
}

/// What a key in the list leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To { Stay, Leave, Line(usize) }

// A line as the list has it: without its blanks, the brace it opens and the marks of a heading.
fn shown(line: &[u8], heading: bool) -> String {
    let text = String::from_utf8_lossy(line);
    let mut text = text.trim();
    if heading { text = text.trim_start_matches('#').trim_end_matches('#').trim(); }
    String::from(text.strip_suffix('{').unwrap_or(text).trim_end())
}

impl Document {
    /// The lines that name something, `None` where that cannot be told, and whether there are more.
    pub fn headings(&mut self) -> Option<(Vec<Heading>, bool)> {
        let language = self.syntax.filter(|language| language.has_names())?;
        let (mut found, mut inside): (Vec<Heading>, Vec<usize>) = (Vec::new(), Vec::new());
        let mut head = alloc::vec![0; if language.name == "C" { C_AHEAD } else { SHOWN }];
        for line in 0..self.buffer.line_count() {
            let (start, end) = (self.buffer.line_start(line), self.buffer.line_end(line));
            if start == end { continue; }
            // Of the lines after it C needs some, the others nothing.
            let wanted = head.len().min(if language.name == "C" { self.buffer.len() } else { end } - start);
            let got = self.buffer.read(start, &mut head[..wanted]);
            let text = &head[..got.min(end - start)];
            let indent = text.iter().take_while(|b| b.is_ascii_whitespace()).count();
            let named = language.names(&head[..got]);
            // A line indented less, other than a comment or the end of what brackets hold, ends what is above it.
            let ends = inside.last().is_some_and(|&outer| outer >= indent) && text.get(indent).is_some_and(|b| !b"()[]{}#".contains(b))
                && language.comment_mark().is_none_or(|mark| !text[indent..].starts_with(mark.as_bytes()));
            if (named.is_none() && !ends) || self.begins_quoted(line) { continue; }
            while inside.last().is_some_and(|&outer| outer >= indent) { inside.pop(); }
            let Some(named) = named else { continue };
            if found.len() == MOST { return Some((found, true)); }
            let text = &text[..text.len().min(SHOWN)];
            let level = match named {
                Named::Level(level) => level,
                Named::Indented => { inside.push(indent); inside.len() - 1 }
            };
            let mut text = shown(text, matches!(named, Named::Level(_)) && text[0] == b'#');
            // C names such a type at its end.
            if text.starts_with("typedef") && text.ends_with(char::is_alphabetic) { text += " "; text += &self.type_name(line); }
            found.push(Heading { line, level, text });
        }
        Some((found, false))
    }

    // The name after the brace that ends what begins at a line.
    fn type_name(&self, line: usize) -> String {
        (line + 1..self.buffer.line_count().min(line + 1000)).find_map(|line| {
            let start = self.buffer.line_start(line);
            let bytes = self.buffer.bytes(start, self.buffer.line_end(line).min(start + SHOWN));
            bytes.starts_with(b"}").then(|| String::from(String::from_utf8_lossy(&bytes[1..]).trim().trim_end_matches(';')))
        }).unwrap_or_default()
    }
}

impl Outline {
    /// The list with the one chosen that `line` is in.
    pub fn new(all: Vec<Heading>, more: bool, line: usize) -> Self {
        let selected = all.partition_point(|one| one.line <= line).saturating_sub(1);
        Self { shown: (0..all.len()).collect(), all, more, typed: InputLine::new(), list: ListState { selected, ..ListState::default() } }
    }

    // Only those with what is typed, in any case; the one chosen stays, or the next one after it is.
    fn narrow(&mut self) {
        let typed = self.typed.as_str().trim().to_lowercase();
        let chosen = self.shown.get(self.list.selected).copied().unwrap_or(0);
        self.shown = (0..self.all.len()).filter(|&one| self.all[one].text.to_lowercase().contains(&typed)).collect();
        self.list.selected = self.shown.partition_point(|&one| one < chosen).min(self.shown.len().saturating_sub(1));
    }

    pub fn line(&self) -> Option<usize> { self.shown.get(self.list.selected).map(|&one| self.all[one].line) }

    pub fn key(&mut self, key: Key, height: usize) -> To {
        match key.code() {
            Code::F(10) => To::Leave,
            Code::Up | Code::Down | Code::PageUp | Code::PageDown => { self.list.key(key, self.shown.len(), height); To::Stay }
            _ => match self.typed.key(key) {
                Edit::Submit => self.line().map_or(To::Stay, To::Line),
                Edit::Cancel => To::Leave,
                Edit::Changed => { self.narrow(); To::Stay }
                _ => To::Stay,
            },
        }
    }
}
