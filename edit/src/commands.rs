//! What the menus' items are called in the settings, and the keys the user gives them (257-APP-0316).
use crate::abi::{event_mods, KEY_BACKSPACE, KEY_CHAR, KEY_DELETE, KEY_DOWN, KEY_END, KEY_ENTER, KEY_ESC, KEY_F1, KEY_HOME, KEY_INSERT, KEY_LEFT, KEY_PAGE_DOWN, KEY_PAGE_UP, KEY_RIGHT, KEY_TAB, KEY_UP, MOD_ALT, MOD_CTRL, MOD_SHIFT};
use crate::keys::{event, Code, Key};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// An item of the menus: which menu, and which item of it.
pub type Command = (usize, usize);

/// Their names in the settings, as the menus have them.
pub const NAMES: [&[&str]; 7] = [
    &["open", "save", "save-as", "read-again", "open-files", "last-files", "not-saved", "versions", "encoding", "close", "quit"],
    &["undo", "redo", "cut", "copy", "paste", "select-all", "capitals", "small-letters", "one-more", "all-alike", "by-lines", "columns"],
    &["indent", "unindent", "comment", "duplicate", "delete-lines", "move-up", "move-down", "join", "sort", "sort-backwards", "unrepeat", "trim", "line-ends"],
    &["find", "find-next", "find-previous", "replace", "go-to-line", "find-in-files", "lines-found", "bracket", "outline", "file-named", "check-spelling"],
    &["split", "other-pane", "next-file", "previous-file", "hex", "wrap", "mark-words"],
    &["record", "play", "play-times", "play-to-end", "keep-macro", "macros"],
    &["tab-width", "overwrite", "syntax", "settings", "keys", "settings-text"],
];

/// All of them, menu after menu.
pub fn all() -> impl Iterator<Item = Command> { NAMES.iter().enumerate().flat_map(|(menu, items)| (0..items.len()).map(move |item| (menu, item))) }
pub fn name(command: Command) -> &'static str { NAMES[command.0][command.1] }
pub fn named(name: &str) -> Option<Command> { all().find(|&command| self::name(command) == name) }

/// What a menu's item says, without its key and with it.
pub fn parts(text: &'static str) -> (&'static str, &'static str) { text.split_once("  ").unwrap_or((text, "")) }

const SPECIAL: [(&str, Code, u16); 15] = [
    ("Enter", Code::Enter, KEY_ENTER), ("Tab", Code::Tab, KEY_TAB), ("Backspace", Code::Backspace, KEY_BACKSPACE), ("Ins", Code::Insert, KEY_INSERT), ("Del", Code::Delete, KEY_DELETE),
    ("Up", Code::Up, KEY_UP), ("Down", Code::Down, KEY_DOWN), ("Left", Code::Left, KEY_LEFT), ("Right", Code::Right, KEY_RIGHT), ("Home", Code::Home, KEY_HOME), ("End", Code::End, KEY_END),
    ("PgUp", Code::PageUp, KEY_PAGE_UP), ("PgDn", Code::PageDown, KEY_PAGE_DOWN), ("Space", Code::Char, KEY_CHAR), ("Esc", Code::Esc, KEY_ESC),
];
const MODS: [(&str, u8); 3] = [("Ctrl+", MOD_CTRL), ("Alt+", MOD_ALT), ("Shift+", MOD_SHIFT)];

/// A key with the modifiers held, a letter's as the US layout has it: what a command can be given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord { pub mods: u8, pub code: u16, letter: char }

impl Chord {
    /// The key pressed, or why it cannot be given to a command.
    pub fn of(key: Key) -> Result<Self, &'static str> { Self::any(key)?.free() }
    /// Any key that the editor knows.
    pub fn any(key: Key) -> Result<Self, &'static str> {
        let mods = event_mods(key.0) & (MOD_CTRL | MOD_ALT | MOD_SHIFT);
        let (code, letter) = match key.code() {
            Code::F(n) => (KEY_F1 + n as u16 - 1, '\0'),
            Code::Char => (KEY_CHAR, key.letter().filter(|c| !c.is_control()).ok_or("This key is not known here")?),
            code => (SPECIAL.iter().find(|one| one.1 == code).ok_or("This key is not known here")?.2, '\0'),
        };
        Ok(Self { mods, code, letter }.plain())
    }
    // A terminal has one code for Ctrl+/ and Ctrl+_.
    fn plain(mut self) -> Self { if self.mods == MOD_CTRL && self.letter == '_' { self.letter = '/'; } self }
    // Typing, moving and selecting stay as they are, and so does the key of the menu.
    fn free(self) -> Result<Self, &'static str> {
        if self.code == KEY_ESC { return Err("Esc closes and leaves: it stays as it is"); }
        if self.mods & (MOD_CTRL | MOD_ALT) != 0 || self.code == KEY_INSERT || (self.mods == MOD_SHIFT && matches!(self.code, KEY_DELETE | KEY_ENTER)) { return Ok(self); }
        if self.function().is_none() { return Err("This key types or moves: take it with Ctrl or Alt"); }
        if self.function() == Some(9) && self.mods == 0 { Err("F9 opens the menu: it stays as it is") } else { Ok(self) }
    }
    /// The number of a function key.
    pub fn function(self) -> Option<usize> { (KEY_F1..KEY_F1 + 12).contains(&self.code).then(|| (self.code - KEY_F1) as usize + 1) }

    pub fn text(self) -> String {
        let mut text = String::new();
        for (name, held) in MODS { if self.mods & held != 0 { text += name; } }
        if let Some(n) = self.function() { return format!("{}F{}", text, n); }
        if self.code == KEY_CHAR && self.letter != ' ' { text.extend(self.letter.to_uppercase()); return text; }
        text + SPECIAL.iter().find(|one| one.2 == self.code).map_or("?", |one| one.0)
    }
    /// The key as an event.
    pub fn key(self) -> Key { Key(event(self.code, if self.code == KEY_CHAR { self.letter as u32 } else { 0 }, self.mods)) }
    pub fn read(text: &str) -> Result<Self, &'static str> { Self::read_any(text)?.free() }
    pub fn read_any(text: &str) -> Result<Self, &'static str> {
        let (mut mods, mut rest) = (0, text.trim());
        while let Some((name, held)) = MODS.iter().find(|(name, _)| rest.len() > name.len() && rest.get(..name.len()).is_some_and(|head| head.eq_ignore_ascii_case(name))) { mods |= held; rest = &rest[name.len()..]; }
        const NOT: &str = "is no key: Ctrl+S, Alt+F5 and Shift+Ins are";
        let mut letters = rest.chars();
        let (code, letter) = match (letters.next(), letters.next()) {
            (Some(one), None) => (KEY_CHAR, Key(event(KEY_CHAR, one as u32, 0)).letter().filter(|c| !c.is_control()).ok_or(NOT)?),
            (Some('f' | 'F'), _) if rest[1..].parse::<u16>().is_ok_and(|n| (1..=12).contains(&n)) => (KEY_F1 + rest[1..].parse::<u16>().unwrap_or(1) - 1, '\0'),
            _ => match SPECIAL.iter().find(|one| one.0.eq_ignore_ascii_case(rest)) {
                Some(("Space", ..)) => (KEY_CHAR, ' '),
                Some(one) => (one.2, '\0'),
                None => return Err(NOT),
            },
        };
        Ok(Self { mods, code, letter }.plain())
    }
}

/// What a key of the user's does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Does { Nothing, Command(Command), Macro(String) }

/// The user's own keys.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keys(Vec<(Chord, Does)>);

impl Keys {
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
    pub fn iter(&self) -> impl Iterator<Item = &(Chord, Does)> { self.0.iter() }
    /// What a key of the user's does; none if the key is not one of them.
    pub fn does(&self, key: Key) -> Option<&Does> {
        if self.0.is_empty() { return None; }
        let chord = Chord::of(key).ok()?;
        self.0.iter().find(|one| one.0 == chord).map(|one| &one.1)
    }
    pub fn put(&mut self, chord: Chord, does: Does) { self.0.retain(|one| one.0 != chord); self.0.push((chord, does)); }
    /// A command has its own key again, a macro none.
    pub fn drop(&mut self, does: &Does) -> bool { let had = self.0.len(); self.0.retain(|one| one.1 != *does); self.0.len() < had }

    /// The key as the menu shows it: the user's, or the command's own if that does nothing else now.
    pub fn of(&self, does: &Does, own: &'static str) -> (String, bool) {
        if let Some((chord, _)) = self.0.iter().rfind(|one| one.1 == *does) { return (chord.text(), true); }
        let taken = Chord::read(own.split(" / ").next().unwrap_or(own)).is_ok_and(|chord| self.0.iter().any(|one| one.0 == chord));
        (String::from(if taken { "" } else { own }), taken)
    }
}
