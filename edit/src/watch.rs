//! What other programs do with the open files (257-APP-0312): their size and time are looked at now and then. A text without
//! changes of its own is read again, as one step for undo; of one with changes that is said, and a save asks which stays.
use crate::buffer::{Buffer, Refused};
use crate::chooser::same;
use crate::editor::{Dialog, Editor, Then};
use crate::kept::Kept;
use alloc::format;
use alloc::string::String;

/// A file's size and time; none if there is no file.
pub type Stamp = Option<(u32, u32)>;

/// The milliseconds between two looks. A file counts as changed once two of them see the same: until then it is being written.
const LOOK: usize = 1000;

/// How an open file was on the disk; of each none if that was not asked for, or there is nothing of the kind.
#[derive(Default)]
pub struct Watched {
    /// When its text was read or written.
    pub(crate) known: Option<Stamp>,
    /// As another program left it, if the user knows of that.
    pub(crate) told: Option<Stamp>,
    seen: Option<Stamp>, // at the last look, if not as it is known
}

/// What is asked before a text goes: the file was changed by another program, there is one of this name, or what was typed in a
/// large file goes when that is read again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question { Changed, Exists, Loses }

impl Question {
    pub fn buttons(self) -> &'static [&'static str] {
        match self { Question::Changed => &["Write over it", "Read it again", "Cancel"], Question::Exists => &["Write over it", "Cancel"], Question::Loses => &["Read it again", "Cancel"] }
    }
    /// What is said of the file.
    pub fn text(self, path: &str) -> [String; 2] {
        match self {
            Question::Changed => [String::from(path), String::from("was changed by another program since it was read here.")],
            Question::Exists => [String::from(path), String::from("is there already.")],
            Question::Loses => [String::from("What was typed and not saved is lost:"), String::from("Ctrl+U does not bring it back in a large file.")],
        }
    }
}

/// The editor's part: when it looks next, the file to read again, and the one that may be written over.
#[derive(Default)]
pub struct Watcher { next: usize, again: Option<String>, agreed: Option<(String, Stamp)> }

impl Watcher { pub(crate) fn waits(&self) -> bool { self.again.is_some() } }

impl Editor {
    /// Looks at the open files, when there is no key to answer. `stamp` says how a file is, or none if that is not known.
    pub fn watch(&mut self, now: usize, stamp: &mut dyn FnMut(&str) -> Option<Stamp>) -> Kept {
        let mut kept = Kept::default();
        if now < self.watcher.next { kept.sooner(self.watcher.next - now); return kept; }
        self.watcher.next = now + LOOK;
        kept.sooner(LOOK);
        // Nothing changes under an open dialog or a search.
        let free = self.free();
        for index in 0..self.files().len() {
            let file = &mut self.files_mut()[index];
            if file.path.is_empty() { continue; }
            let Some(is) = stamp(&file.path) else { continue };
            let watched = &mut file.watched;
            let known = *watched.known.get_or_insert(is);
            if is == known { (watched.seen, watched.told) = (None, None); continue; }
            if watched.told == Some(is) || watched.seen.replace(is) != Some(is) || !free { continue; }
            watched.told = Some(is);
            let (path, name) = (file.path.clone(), String::from(file.name()));
            kept.shown = true;
            kept.told.push(format!("{} {}", if is.is_some() { "CHANGED BY ANOTHER PROGRAM:" } else { "GONE:" }, path));
            let said = match is {
                _ if file.buffer.windowed() => { file.buffer.lose(); format!("{} was changed by another program: File, Read again", name) }
                None if file.read_only => format!("{} is no longer on the disk", name),
                // The text is only here now.
                None => { file.buffer.unsaved(); format!("{} is no longer on the disk: F2 writes it again", name) }
                Some(_) if file.buffer.modified() => format!("{} was changed by another program: F2 asks which of the two stays", name),
                // Room for its text twice: as it is read, and as it is put in.
                Some((size, _)) if self.spare(2 * size as usize) => { self.watcher.again = Some(path); return kept; }
                Some(_) => format!("{} was changed by another program; there is no memory to read it again", name),
            };
            self.say(false, said);
        }
        kept
    }

    /// The file to be read again and given to `reread`.
    pub fn rereads(&mut self) -> Option<String> { self.watcher.again.take() }

    /// The file `path`, read again; `stamp` is how it was before that.
    pub fn reread(&mut self, path: &str, stamp: Option<Stamp>, read: Result<(Buffer, bool), String>) {
        let Some(index) = self.files().iter().position(|file| same(&file.path, path)) else { return };
        let name = String::from(self.files()[index].name());
        let read = if stamp == Some(None) { Err(format!("{} is no longer on the disk", name)) } else { read };
        let (text, read_only) = match read { Ok(read) => read, Err(why) => return self.say(false, why) };
        let typed = self.files()[index].buffer.modified();
        match self.read_again(index, text, read_only) {
            Err(why) => return self.say(false, String::from(why.text())),
            Ok(None) => {}
            Ok(Some(kept)) => self.say(true, format!("{} was changed by another program and read again{}", name, if !kept { "" } else if typed { "; Ctrl+U brings back what was typed" } else { "; Ctrl+U shows it as it was" })),
        }
        let watched = &mut self.files_mut()[index].watched;
        (watched.known, watched.told, watched.seen) = (stamp, None, None);
    }

    /// Asked for in the menu.
    pub(crate) fn read_file_again(&mut self) {
        let file = self.file();
        if file.path.is_empty() { return self.say(false, String::from("It has no file yet: F2 saves it")); }
        let path = file.path.clone();
        if file.buffer.windowed() && file.buffer.modified() { self.dialog = Some(Dialog::Sure(Question::Loses, path, None, Then::Stay, 1)); return; }
        self.watcher.again = Some(path);
    }

    /// Whether saving under `path`, where a file is as `stamp` says, is asked about first.
    pub fn overwrites(&mut self, path: &str, stamp: Option<Stamp>) -> bool {
        let agreed = self.watcher.agreed.take();
        let Some(is @ Some(_)) = stamp else { return false };
        if agreed.is_some_and(|(name, as_it_was)| same(&name, path) && as_it_was == is) { return false; }
        let question = if !same(&self.file().path, path) { Question::Exists } else if self.file().watched.known.is_some_and(|known| known != is) { Question::Changed } else { return false };
        let then = self.puts_off();
        self.dialog = Some(Dialog::Sure(question, String::from(path), is, then, 0));
        true
    }

    /// What was answered to that: whether the text is to be written now.
    pub(crate) fn sure(&mut self, question: Question, path: String, is: Stamp, chosen: Option<usize>) -> bool {
        match (question, chosen) {
            (Question::Changed | Question::Exists, Some(0)) => { self.watcher.agreed = Some((path, is)); true }
            (Question::Changed, Some(1)) | (Question::Loses, Some(0)) => { self.watcher.again = Some(path); false }
            _ => false,
        }
    }

    /// The active file was written: how it is now is asked for at once.
    pub(crate) fn wrote(&mut self) { self.file_mut().watched = Watched::default(); self.watcher.next = 0; }
}

/// Where `text` differs from what `buffer` has: the bytes from the one place to the other are the last ones of neither.
pub(crate) fn differs(buffer: &Buffer, text: &[u8]) -> Result<Option<(usize, usize)>, Refused> {
    const PART: usize = 4096;
    let (len, mut part) = (buffer.len(), [0; PART]);
    let most = len.min(text.len());
    let (mut start, mut tail) = (0, 0);
    while start < most {
        let n = PART.min(most - start);
        if buffer.read(start, &mut part[..n]) < n { return Err(Refused::Lost); }
        let alike = part[..n].iter().zip(&text[start..]).take_while(|(a, b)| a == b).count();
        start += alike;
        if alike < n { break; }
    }
    if start == len && len == text.len() { return Ok(None); }
    while tail < most - start {
        let n = PART.min(most - start - tail);
        if buffer.read(len - tail - n, &mut part[..n]) < n { return Err(Refused::Lost); }
        let alike = part[..n].iter().rev().zip(text[..text.len() - tail].iter().rev()).take_while(|(a, b)| a == b).count();
        tail += alike;
        if alike < n { break; }
    }
    Ok(Some((start, len - tail)))
}
