//! The spelling of a text (257-APP-0321): which words of it are looked up, those marked as it is drawn, and going through
//! them one after another with what may have been meant.
use crate::document::{Changed, Document};
use crate::editor::{Dialog, Editor};
use crate::keys::{Code, Key};
use crate::spell::{self, Speller};
use crate::tui::syntax::{Kind, Language};
use crate::tui::widgets::{Edit, InputLine, ListState};
use crate::tui::{Style, Theme, CLASSIC};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The words of both languages (third_party/spell).
const RUSSIAN: &[u8] = include_bytes!("../../third_party/spell/ru.words");
const ENGLISH: &[u8] = include_bytes!("../../third_party/spell/en.words");
/// What stands between two blanks and is longer is no text to read, and nothing in it is looked up.
const NEAR: usize = 256;
/// A line is gone through by parts of this many bytes.
const PART: usize = 16 << 10;
/// How much of its line is shown on either side of a word asked about.
const BESIDE: usize = 30;

/// How a word that is not known is drawn: as it would be, on a ground of its own.
pub fn marked(theme: &Theme, style: Style) -> Style { Style::new(style.fg, if theme.panel.bg == CLASSIC.panel.bg { 0x80004A } else { 0x5E2030 }) }

// Whether text of this kind is written to be read: in a program its comments, in Markdown all but code and links.
pub(crate) fn prose(language: Option<&Language>, kind: Kind) -> bool {
    match language { None => true, Some(language) if language.name == "Markdown" => !matches!(kind, Kind::String | Kind::Type), _ => kind == Kind::Comment }
}

/// The words of `text` that are looked up, each with the byte it begins at: not names with digits, `_` or capitals within
/// them, addresses, paths, options and what else is written as programs read it.
pub fn words(text: &[u8], mut each: impl FnMut(usize, &str)) {
    let mut from = 0;
    for piece in text.split(|b| b.is_ascii_whitespace()) {
        let start = from;
        from += piece.len() + 1;
        if piece.len() > NEAR { continue; }
        let Ok(piece) = core::str::from_utf8(piece) else { continue };
        // An address ends the text of a piece; what stands in brackets and quotes is looked at by itself.
        let link = piece.find("://").unwrap_or(piece.len());
        if piece.contains('@') || piece.starts_with("www.") { continue; }
        let mut at = 0;
        while let Some(begin) = piece[at..].find(|c: char| c.is_alphanumeric() || c == '_').map(|i| at + i) {
            // An apostrophe between letters, and what says how a letter is read, are of the word.
            let mut letters = piece[begin..].char_indices().peekable();
            let mut end = piece.len();
            while let Some((i, c)) = letters.next() {
                let within = c.is_alphanumeric() || matches!(c, '_' | '\u{301}' | '\u{AD}') || (matches!(c, '\'' | '’') && letters.peek().is_some_and(|next| next.1.is_alphabetic()));
                if !within { end = begin + i; break; }
            }
            at = end;
            if begin >= link { break; }
            let word = piece[begin..end].trim_matches('_');
            let closed = |c: char| "()[]<>{}\"«»,;".contains(c);
            let part = [piece[..begin].rsplit(closed).next().unwrap_or(""), &piece[begin..end], piece[end..].split(closed).next().unwrap_or("")];
            let some = |what: fn(char) -> bool| part.iter().any(|part| part.contains(what));
            if some(|c| matches!(c, '/' | '\\')) && !some(|c| matches!(c, 'А'..='ё')) { continue; }
            if !word.is_empty() && plain(&piece[..begin], word, &piece[end..]) { each(start + begin + piece[begin..end].find(word).unwrap_or(0), word); }
        }
    }
}

// Whether a word is one of a text, by what it is made of and what stands beside it.
fn plain(before: &str, word: &str, after: &str) -> bool {
    if word.chars().any(|c| c == '_' || c.is_numeric()) { return false; }
    let mut earlier = before.chars().rev();
    let (last, second) = (earlier.next(), earlier.next());
    let mut later = after.chars();
    let (next, then) = (later.next(), later.next());
    // `10-го`, `-rf`; and short for a longer word: `руб.`, `etc.`
    if last == Some('-') && second.is_none_or(|c| !c.is_alphabetic()) { return false; }
    if next == Some('.') && word.chars().count() <= 3 { return false; }
    if !word.is_ascii() { return true; }
    let capitals = |pair: &[u8]| pair[1].is_ascii_uppercase() && pair[0].is_ascii_lowercase();
    let bytes = word.as_bytes();
    if bytes.windows(2).any(capitals) || (bytes.len() > 2 && bytes[..2].iter().all(u8::is_ascii_uppercase) && bytes.iter().any(u8::is_ascii_lowercase)) { return false; }
    let beside = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '/' | '='));
    !last.is_some_and(|c| "#$%&\\/=<~.:+`".contains(c)) && !next.is_some_and(|c| "\\/=(`".contains(c)) && !(matches!(next, Some('.' | ':')) && beside(then))
}

/// The dictionaries, and the words that are passed over until the editor is left.
pub struct Checker { pub(crate) speller: Option<Speller>, skipped: Vec<String> }
impl Default for Checker { fn default() -> Self { Self { speller: Speller::new(RUSSIAN, ENGLISH), skipped: Vec::new() } } }
impl Checker {
    /// The words taken as known beside those of the dictionaries.
    pub(crate) fn own(&mut self, words: &[String]) { if let Some(speller) = &mut self.speller { speller.own = words.iter().chain(&self.skipped).cloned().collect(); } }
}

// Where the going through began, whether it goes on from the text's start, and how many words were changed.
#[derive(Clone, Copy)]
struct Going { began: usize, round: bool, changed: usize }

/// A word that is asked about.
pub struct Asked {
    word: String,
    /// What may have been meant, and what is put in the word's place.
    pub meant: Vec<String>,
    pub list: ListState,
    pub line: InputLine,
    /// The text before it, the word, and the text after it.
    pub around: [String; 3],
    going: Going,
}
/// What a key asks of the word.
pub enum Spelled { Stay, Leave, Change, Skip, /** All like it are passed over. */ Pass, /** It is a word of the user's. */ Own }

impl Asked {
    pub fn key(&mut self, key: Key, height: usize) -> Spelled {
        match key.code() {
            Code::Esc | Code::F(10) => return Spelled::Leave,
            Code::Enter => return Spelled::Change,
            Code::F(1 | 7) => return Spelled::Skip,
            Code::F(8) => return Spelled::Pass,
            Code::F(2) => return Spelled::Own,
            Code::Up | Code::Down | Code::PageUp | Code::PageDown => { self.list.key(key, self.meant.len(), height); self.take(); }
            _ => if self.line.key(key) == Edit::Cancel { return Spelled::Leave; },
        }
        Spelled::Stay
    }
    /// The one chosen goes into the line.
    pub fn take(&mut self) { if let Some(one) = self.meant.get(self.list.selected) { self.line.set(one); } }
}

impl Document {
    /// The words between two places of a line that are not known, whatever they are in its language; those that go on
    /// beyond the places are whole.
    pub(crate) fn unknown(&self, line: usize, from: usize, to: usize, speller: &Speller) -> Vec<(usize, usize)> {
        // From one blank to another; where there is none near enough, what is there is too long to be looked up.
        let blank = |b: &u8| b.is_ascii_whitespace();
        let (low, high) = (from.saturating_sub(NEAR).max(self.buffer.line_start(line)), (to + NEAR).min(self.buffer.line_end(line)));
        let bytes = self.buffer.bytes(low, high);
        let head = bytes[..(from - low).min(bytes.len())].iter().rposition(blank).map_or(0, |i| i + 1);
        let tail = bytes.iter().skip(to - low).position(blank).map_or(bytes.len(), |i| to - low + i);
        let mut found = Vec::new();
        words(&bytes[head..tail.max(head)], |at, word| if !speller.knows(word) { found.push((low + head + at, low + head + at + word.len())); });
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

    // The word, with some of its line before and after it.
    fn around(&self, from: usize, to: usize) -> [String; 3] {
        let line = self.buffer.line_of(from);
        let text = |from: usize, to: usize| String::from_utf8_lossy(&self.buffer.bytes(from, to)).replace(|c: char| c.is_control(), " ");
        let (before, after) = (text(self.buffer.line_start(line).max(from.saturating_sub(4 * BESIDE)), from), text(to, self.buffer.line_end(line).min(to + 4 * BESIDE)));
        let count = before.chars().count();
        [before.chars().skip(count.saturating_sub(BESIDE)).collect(), text(from, to), after.chars().take(BESIDE).collect()]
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
            let around = file.around(from, to);
            let word = around[1].clone();
            let mut asked = Asked { meant: speller.suggest(&word), list: ListState::default(), line: InputLine::new(), around, going, word };
            asked.line.set(&asked.word);
            asked.take();
            self.dialog = Some(Dialog::Spelling(asked));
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
    pub(crate) fn spelled(&mut self, asked: &Asked, done: Spelled) {
        let mut going = asked.going;
        let file = self.file();
        // The file may have been read again meanwhile.
        let Some((from, to)) = file.selection().filter(|&(from, to)| file.buffer.bytes(from, to) == asked.word.as_bytes()) else { let at = file.cursor; return self.next_word(at, Going { began: going.began.min(file.buffer.len()), ..going }) };
        let mut at = to;
        match done {
            Spelled::Stay | Spelled::Leave => return,
            Spelled::Skip => {}
            Spelled::Change => {
                let new = String::from(asked.line.as_str());
                if new != asked.word {
                    if let Err(why) = self.changed(new.len(), |file| file.respell(from, to, &new)) { return self.say(false, String::from(why.text())); }
                    going.changed += 1;
                    if going.round { going.began = going.began + new.len() - (to - from); }
                    at = from + new.len();
                }
            }
            Spelled::Pass => { self.checker.skipped.push(small(&asked.word)); self.checker.own(&self.settings.words); }
            Spelled::Own => {
                self.settings.words.push(small(&asked.word));
                if !self.settings.fit() { self.settings.words.pop(); return self.say(false, String::from("The settings would be too long with it")); }
                self.set_changed();
            }
        }
        self.next_word(at, going);
    }
}

/// A word as those of the user's are kept.
pub(crate) fn small(word: &str) -> String { spell::plain(word).to_lowercase() }
