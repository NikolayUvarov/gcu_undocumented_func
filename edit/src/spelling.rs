//! The spelling of a text (257-APP-0321): the words of it that are not known, marked as it is drawn, and gone through one
//! after another with what may have been meant. What of a text is looked up, and the dialog, are `mind::spell`'s and
//! `mind::misspelt`'s, shared with `write`.
use crate::document::{Changed, Document};
use crate::editor::{Dialog, Editor};
use crate::misspelt::{Asked, Told, BESIDE};
use crate::spell::{small, words_within, Speller, NEAR};
use crate::tui::syntax::{Kind, Language};
use crate::tui::{Style, Theme, CLASSIC};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A line is gone through by parts of this many bytes.
const PART: usize = 16 << 10;

/// How a word that is not known is drawn: as it would be, on a ground of its own.
pub fn marked(theme: &Theme, style: Style) -> Style { Style::new(style.fg, if theme.panel.bg == CLASSIC.panel.bg { 0x80004A } else { 0x5E2030 }) }

// Whether text of this kind is written to be read: in a program its comments, in Markdown all but code and links.
pub(crate) fn prose(language: Option<&Language>, kind: Kind) -> bool {
    match language { None => true, Some(language) if language.name == "Markdown" => !matches!(kind, Kind::String | Kind::Type), _ => kind == Kind::Comment }
}

/// The dictionaries, and the words that are passed over until the editor is left.
pub struct Checker { pub(crate) speller: Option<Speller>, skipped: Vec<String> }
impl Default for Checker { fn default() -> Self { Self { speller: Speller::both(), skipped: Vec::new() } } }
impl Checker {
    /// The words taken as known beside those of the dictionaries.
    pub(crate) fn own(&mut self, words: &[String]) { if let Some(speller) = &mut self.speller { speller.own = words.iter().chain(&self.skipped).cloned().collect(); } }
}

/// Where the going through began, whether it goes on from the text's start, and how many words were changed.
#[derive(Clone, Copy)]
pub struct Going { began: usize, round: bool, changed: usize }

impl Document {
    /// The words between two places of a line that are not known, whatever they are in its language; those that go on
    /// beyond the places are whole.
    pub(crate) fn unknown(&self, line: usize, from: usize, to: usize, speller: &Speller) -> Vec<(usize, usize)> {
        let (low, high) = (from.saturating_sub(NEAR).max(self.buffer.line_start(line)), (to + NEAR).min(self.buffer.line_end(line)));
        let bytes = self.buffer.bytes(low, high);
        let mut found = Vec::new();
        words_within(&bytes, from - low, to - low, |at, word| if !speller.knows(word) { found.push((low + at, low + at + word.len())); });
        found
    }

    // The first word from `at` on that is not known and begins before `limit`.
    fn next_unknown(&mut self, at: usize, limit: usize, speller: &Speller, stop: &mut dyn FnMut() -> bool) -> Result<Option<(usize, usize)>, ()> {
        let mut at = at;
        let mut line = self.buffer.line_of(at);
        while at < limit {
            let (start, end) = (self.buffer.line_start(line), self.buffer.line_end(line));
            let to = (at + PART).min(end);
            let mut found = if at < to { self.unknown(line, at, to, speller) } else { Vec::new() };
            found.retain(|word| word.0 >= at);
            if !found.is_empty() {
                let kinds = if self.syntax.is_some() { self.kinds(line) } else { Vec::new() };
                if let Some(&word) = found.iter().find(|word| prose(self.syntax, kinds.get(word.0 - start).copied().unwrap_or(Kind::Text))) { return Ok(Some(word).filter(|word| word.0 < limit)); }
            }
            if stop() { return Err(()); }
            if to < end { at = to; continue; }
            line += 1;
            if line >= self.buffer.line_count() { break; }
            at = self.buffer.line_start(line);
        }
        Ok(None)
    }

    // The word, asked about with some of its line before and after it.
    fn asked(&self, from: usize, to: usize, speller: &Speller) -> Asked {
        let line = self.buffer.line_of(from);
        let text = |from: usize, to: usize| String::from_utf8_lossy(&self.buffer.bytes(from, to)).into_owned();
        let (before, word) = (text(self.buffer.line_start(line).max(from.saturating_sub(4 * BESIDE)), from), text(from, to));
        Asked::new(&[before.as_str(), &word, &text(to, self.buffer.line_end(line).min(to + 4 * BESIDE))].concat(), before.len(), before.len() + word.len(), speller)
    }

    fn respell(&mut self, from: usize, to: usize, new: &str) -> Changed {
        self.writable()?;
        self.alone();
        self.buffer.replace(from, to, new.as_bytes())?;
        self.go(from + new.len());
        Ok(())
    }
}

impl Editor {
    /// Goes through the words that are not known, from the one at the cursor on.
    pub(crate) fn check_spelling(&mut self) {
        let file = self.file();
        if file.hex.is_some() { return self.say(false, String::from("The bytes are shown: Shift+F4 shows the text")); }
        let cursor = file.selection().map_or(file.cursor, |range| range.0);
        let mut at = cursor;
        while at > 0 && cursor - at < NEAR && file.buffer.byte(at - 1).is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'\'' | 0x80..)) { at -= 1; }
        self.next_word(at, Going { began: at, round: false, changed: 0 });
    }

    // The next word from `at` on; past the text's end those from its start to where it began.
    fn next_word(&mut self, at: usize, mut going: Going) {
        let mut stop = self.stop;
        let Some(speller) = self.checker.speller.take() else { return self.say(false, String::from("The dictionaries cannot be read")) };
        let file = self.file_mut();
        let mut found = file.next_unknown(at, if going.round { going.began } else { file.buffer.len() }, &speller, &mut stop);
        if found == Ok(None) && !going.round && going.began > 0 { going.round = true; found = file.next_unknown(0, going.began, &speller, &mut stop); }
        if let Ok(Some((from, to))) = found {
            file.select(from, to);
            self.dialog = Some(Dialog::Spelling(file.asked(from, to, &speller), going));
        }
        self.checker.speller = Some(speller);
        match found {
            Err(()) => self.say(false, String::from("Stopped")),
            Ok(None) if going.changed > 0 => self.say(true, format!("All words are gone through, {} changed", going.changed)),
            Ok(None) => self.say(true, String::from("All words are gone through")),
            Ok(Some(_)) => {}
        }
    }

    /// Does what was asked of the word, and goes on to the next.
    pub(crate) fn spelled(&mut self, asked: &Asked, mut going: Going, done: Told) {
        let file = self.file();
        // The file may have been read again meanwhile.
        let Some((from, to)) = file.selection().filter(|&(from, to)| file.buffer.bytes(from, to) == asked.word().as_bytes()) else { let at = file.cursor; return self.next_word(at, Going { began: going.began.min(file.buffer.len()), ..going }) };
        let mut at = to;
        match done {
            Told::Stay | Told::Leave => return,
            Told::Skip => {}
            Told::Change => {
                let new = String::from(asked.new_word());
                if new != asked.word() {
                    if let Err(why) = self.changed(new.len(), |file| file.respell(from, to, &new)) { return self.say(false, String::from(why.text())); }
                    going.changed += 1;
                    if going.round { going.began = going.began + new.len() - (to - from); }
                    at = from + new.len();
                }
            }
            Told::Pass => { self.checker.skipped.push(small(asked.word())); self.checker.own(&self.settings.words); }
            Told::Own => {
                self.settings.words.push(small(asked.word()));
                if !self.settings.fit() { self.settings.words.pop(); return self.say(false, String::from("The settings would be too long with it")); }
                self.set_changed();
            }
        }
        self.next_word(at, going);
    }
}
