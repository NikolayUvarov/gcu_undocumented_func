//! Keys taken down and pressed again (257-APP-0317): a macro. The last one is at hand until the editor is left, others lie
//! under names among the settings. While one is played the program does what its keys ask for, as it does for the user's.
use crate::commands::{self, Chord};
use crate::document::Document;
use crate::editor::{Dialog, Editor, Outcome};
use crate::keys::{event, Code, Key};
use crate::abi::KEY_CHAR;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The most keys of one, and the longest name.
pub const KEYS: usize = 4096;
const NAME: usize = 32;
/// The screen is drawn, and Esc looked for, after so many keys played.
const SLICE: usize = 512;
/// So many changes are made one while it goes on: each takes memory of its own.
const APART: usize = 256;

/// A macro under a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named { pub name: String, pub keys: Vec<Key> }

struct Playing { keys: Vec<Key>, at: usize, /** How many times; none: to the end of the text. */ times: Option<usize>, done: usize, /** Bytes after the cursor when this time began. */ left: usize }

/// The editor's part.
#[derive(Default)]
pub struct Macros {
    recording: Option<Vec<Key>>,
    // How many keys there were before the one that began what is being done: the menu's keys that end it are not its own.
    from: usize,
    pub(crate) last: Vec<Key>,
    playing: Option<Playing>,
    pressing: bool, // one of its keys is being answered
    /** A search went on from the other end of the text. */ pub(crate) round: bool,
}

/// The keys as the settings have them: what is typed between quotes, the others by their names.
pub fn written(keys: &[Key]) -> String {
    let (mut text, mut typed) = (String::new(), false);
    for &key in keys {
        if let Some(c) = key.text() {
            if !typed { if !text.is_empty() { text.push(' '); } text.push('"'); }
            if matches!(c, '"' | '\\') { text.push('\\'); }
            text.push(c);
            typed = true;
            continue;
        }
        if typed { text.push('"'); typed = false; }
        if !text.is_empty() { text.push(' '); }
        text += &Chord::any(key).map_or(String::from("?"), Chord::text);
    }
    if typed { text.push('"'); }
    text
}

/// The keys that a text names; a `#` between them begins a remark.
pub fn read(text: &str) -> Result<Vec<Key>, String> {
    let (mut keys, mut rest) = (Vec::new(), text.trim_start());
    while !rest.is_empty() && !rest.starts_with('#') {
        if let Some(typed) = rest.strip_prefix('"') {
            let (mut end, mut escaped) = (None, false);
            for (at, c) in typed.char_indices() {
                if !escaped && c == '\\' { escaped = true; continue; }
                if !escaped && c == '"' { end = Some(at + 1); break; }
                if c.is_control() { break; }
                keys.push(Key(event(KEY_CHAR, c as u32, 0)));
                escaped = false;
            }
            rest = &typed[end.ok_or("the quotes are not closed")?..];
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let chord = Chord::read_any(&rest[..end]).map_err(|why| format!("{} {}", &rest[..end], why))?;
            keys.push(chord.key());
            rest = &rest[end..];
        }
        if keys.len() > KEYS { return Err(format!("a macro has {} keys at most", KEYS)); }
        rest = rest.trim_start();
    }
    if keys.is_empty() { Err(String::from("a macro is given as `macro name = End \";\" Down`")) } else { Ok(keys) }
}

/// Whether a macro can be called so.
pub fn good(name: &str) -> bool { !name.is_empty() && name.chars().count() <= NAME && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.')) }

fn moves(code: Code) -> bool { matches!(code, Code::Up | Code::Down | Code::Left | Code::Right | Code::PageUp | Code::PageDown) }
fn times(count: usize) -> String { format!("{} time{}", count, if count == 1 { "" } else { "s" }) }

impl Editor {
    pub(crate) fn recording(&self) -> bool { self.macros.recording.is_some() }
    /// Whether `play` is to be called in place of waiting for a key.
    pub fn playing(&self) -> bool { self.macros.playing.is_some() }

    // Something is begun, by a key or with the mouse: what was taken down until now.
    pub(crate) fn begun(&mut self) { if !self.menu.open { self.macros.from = self.macros.recording.as_ref().map_or(0, Vec::len); } }
    // The user pressed `key`.
    pub(crate) fn take_down(&mut self, key: Key) {
        self.begun();
        let Some(keys) = &mut self.macros.recording else { return };
        match key.text() { Some(c) => keys.push(Key(event(KEY_CHAR, c as u32, 0))), None => if let Ok(chord) = Chord::any(key) { keys.push(chord.key()); } }
        if keys.len() > KEYS { keys.pop(); self.record(); self.say(false, format!("The macro has {} keys, which is the most: it ends here", KEYS)); }
    }

    // Begins to take the keys down, or ends that.
    pub(crate) fn record(&mut self) {
        if self.macros.pressing { return self.say(false, String::from("A macro does not make another")); }
        let Some(mut keys) = self.macros.recording.take() else {
            (self.macros.recording, self.macros.from) = (Some(Vec::new()), 0);
            return self.say(true, String::from("Your keys are taken down now; Ctrl+R ends it"));
        };
        // Without those that ended it.
        keys.truncate(self.macros.from);
        if keys.is_empty() { return self.say(false, String::from("No keys were pressed: the macro before stays")); }
        self.say(true, format!("A macro of {} key{}: Ctrl+E plays it", keys.len(), if keys.len() == 1 { "" } else { "s" }));
        self.macros.last = keys;
    }

    // Plays `keys` so many times, or to the end of the text.
    pub(crate) fn begin_to_play(&mut self, keys: Vec<Key>, times: Option<usize>) {
        if self.recording() { return self.say(false, String::from("First end the one being taken down: Ctrl+R")); }
        // One that is played plays no other.
        if self.macros.pressing { return self.say(false, String::from("A macro does not play another")); }
        if keys.is_empty() { return self.say(false, String::from("There is no macro yet: Ctrl+R takes your keys down")); }
        if times == Some(0) { return; }
        self.notice = None;
        for file in self.files_mut() { file.together(true); }
        self.macros.playing = Some(Playing { keys, at: 0, times, done: 0, left: usize::MAX });
    }
    pub(crate) fn play_last(&mut self, times: Option<usize>) { let keys = self.macros.last.clone(); self.begin_to_play(keys, times); }
    pub(crate) fn play_named(&mut self, name: &str) {
        let Some(one) = self.settings.macros.iter().find(|one| one.name == name) else { return self.say(false, format!("There is no macro {}", name)) };
        let keys = one.keys.clone();
        if !self.recording() && !self.macros.pressing { self.macros.last = keys.clone(); }
        self.begin_to_play(keys, Some(1));
    }

    /// Presses the macro's keys until it is over, one of them asks something of the program, or the screen is to be drawn.
    pub fn play(&mut self) -> Outcome {
        let Some(mut playing) = self.macros.playing.take() else { return Outcome::Ignored };
        // What the program did for the last key may have failed.
        if let Some(why) = self.failed() { return self.played(playing, why); }
        if self.questioned() { return self.played(playing, Some(String::from("a question"))); }
        if self.wants() { return self.played(playing, Some(String::from("there is no list of these"))); }
        for pressed in 0..SLICE {
            if playing.at == playing.keys.len() {
                (playing.done, playing.at) = (playing.done + 1, 0);
                for file in self.files_mut() { if file.buffer.apart() > APART { let spots = file.spots(); file.buffer.gather(spots); } }
                let (file, before) = (self.file(), playing.left);
                playing.left = file.buffer.len() - file.cursor;
                match playing.times {
                    Some(times) if playing.done >= times => return self.played(playing, None),
                    Some(_) => {}
                    // Each time has to come nearer to the end, or it would never be there.
                    None if playing.left >= before || (playing.left == 0 && file.buffer.line_start(file.line()) == file.cursor) => return self.played(playing, Some(String::from("the end of the text"))),
                    None => {}
                }
            }
            let key = playing.keys[playing.at];
            playing.at += 1;
            // A step that leads nowhere ends it, as a search does that finds nothing.
            let step = self.dialog.is_none() && !self.menu.open && self.settings.keys.does(key).is_none()
                && moves(key.code());
            let (place, version) = (self.place(), self.file().buffer.version());
            self.macros.round = false;
            // What can be undone is kept within its bounds now and then: that looks through all of it.
            self.macros.pressing = true;
            let outcome = self.press(key, pressed == 0);
            self.macros.pressing = false;
            if let Some(why) = self.failed() { return self.played(playing, why); }
            if playing.times.is_none() && self.macros.round { return self.played(playing, Some(String::from("a search went on from the start"))); }
            if step && self.place() == place && self.file().buffer.version() == version {
                // It did all that it does in that line if only movement is left.
                let whole = playing.keys[playing.at..].iter().all(|key| moves(key.code()) || matches!(key.code(), Code::Home | Code::End));
                playing.done += whole as usize;
                let enough = whole && playing.times.is_some_and(|times| playing.done >= times);
                return self.played(playing, (!enough).then(|| String::from("the end of the text")));
            }
            // Such a question was not there when the keys were taken down.
            if self.questioned() { return self.played(playing, Some(String::from("a question"))); }
            if !matches!(outcome, Outcome::Redraw | Outcome::Ignored) || self.busy() || self.wants() { self.macros.playing = Some(playing); return outcome; }
        }
        if (self.stop)() { return self.played(playing, Some(String::from("Esc"))); }
        self.say(true, format!("Played {}; Esc stops it", times(playing.done)));
        self.macros.playing = Some(playing);
        Outcome::Redraw
    }
    // The user's key while one is played: only Esc is taken.
    pub(crate) fn interrupted(&mut self, key: Key) -> Outcome {
        if key.is_escape() { if let Some(playing) = self.macros.playing.take() { return self.played(playing, Some(String::from("Esc"))); } }
        Outcome::Ignored
    }

    fn questioned(&self) -> bool { matches!(self.dialog, Some(Dialog::Unsaved(..) | Dialog::Sure(..) | Dialog::Kept(..))) }
    /// Whether something asked for waits for `keep`, `opens` or `rereads`: a macro's next key comes after it.
    pub fn wants(&self) -> bool { self.keeper.listing || self.placer.listing || self.placer.waits() || self.versions.waits() || self.watcher.waits() }
    fn place(&self) -> (usize, usize, Option<usize>, usize) { let file = self.file(); (self.shown_index(), file.cursor, file.anchor, file.more.len()) }
    // What a key could not do, if it could not.
    fn failed(&self) -> Option<Option<String>> { self.notice.as_ref().filter(|_| !self.done).map(|why| Some(why.clone())) }

    // It is over: all that it changed is one change of each file.
    fn played(&mut self, playing: Playing, why: Option<String>) -> Outcome {
        for file in self.files_mut() { file.together(false); }
        match (why, playing.times) {
            (None, Some(1)) => {}
            (None, _) => self.say(true, format!("Played {}", times(playing.done))),
            (Some(why), None) => self.say(true, format!("Played {}, until: {}", times(playing.done), why)),
            (Some(why), Some(1)) => self.say(false, format!("The macro stopped at its key {}: {}", playing.at.max(1), why)),
            (Some(why), Some(_)) => self.say(false, format!("The macro stopped after {}: {}", times(playing.done), why)),
        }
        Outcome::Redraw
    }

    // The last macro under a name, in place of one that has it.
    pub(crate) fn keep_macro(&mut self, name: &str) {
        if !good(name) { return self.say(false, format!("A name of letters, digits, - and _, please, {} at most", NAME)); }
        let keys = self.macros.last.clone();
        let before = self.settings.macros.clone();
        match self.settings.macros.iter_mut().find(|one| one.name == name) { Some(one) => one.keys = keys, None => self.settings.macros.push(Named { name: String::from(name), keys }) }
        if !self.settings.fit() { self.settings.macros = before; return self.say(false, String::from("The settings would be too long with it")); }
        self.set_changed();
        self.say(true, format!("Kept as {}: Options, Keys gives it a key", name));
    }
    pub(crate) fn drop_macro(&mut self, at: usize) {
        let name = self.settings.macros.remove(at).name;
        self.settings.keys.drop(&commands::Does::Macro(name));
        self.set_changed();
    }
}

impl Document {
    fn together(&mut self, on: bool) { let spots = self.spots(); self.buffer.together(on, spots); }
}
