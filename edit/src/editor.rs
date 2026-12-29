//! The editor: its open files in one pane or two, keys (docs/tools §4.2), dialogs and drawing. It does no I/O: files and
//! directories are asked of the program with an `Outcome`, which reports back with `saved`, `open`, `listed` or `refused`.
use crate::abi::{KEY_DELETE, KEY_DOWN, KEY_ENTER, KEY_ESC, KEY_F1, KEY_UP, MOD_ALT, MOD_CTRL, MOD_SHIFT, POINTER_LEFT, KEY_RIGHT};
use crate::buffer::{Buffer, Refused, Spot, LIMIT};
use crate::charset::{self, Charset};
use crate::cursors::MOST;
use crate::chooser::{parent, same, Chooser, Chosen, Entry};
use crate::commands::{self, Does};
use crate::document::{Changed, Document};
use crate::across::{Across, Files, State};
use crate::find::{self, Asking, Finder, Purpose, Query, Told, ANSWERS};
use crate::forms::{preview, Form, Lacking, PLAIN};
use crate::hex::Move;
use crate::macros::{self, Macros};
use crate::named::{self, Named};
use crate::outline::{Outline, To};
use crate::kept::{when, Answer, Keeper, Offer};
use crate::keys::{self, Code, Key};
use crate::places::{last_run, within, Place, Placer};
use crate::regex::{Regex, Replacement};
use crate::settings::{Setter, Settings, ROWS};
use crate::spelling::{Asked, Checker, Spelled};
use crate::tui::widgets::{dialog, fkey_at, fkey_bar, buttons_key, input_dialog, message, Buttons, Edit, InputLine, KeyBars, ListState, MenuAction, MenuBar};
use crate::tui::{Grid, Rect, Style, Theme, DARK};
use crate::versions::{Version, Versions, Wish};
use crate::watch::{Question, Stamp, Watcher};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The most memory the open files may take together, their tables of lines counted.
pub const TOGETHER: usize = 32 << 20;
/// The most memory the files may take with what can be undone in them; past it the longest history is given up.
const HISTORY: usize = 64 << 20;
const SLACK: usize = 4 << 20;
/// How many searches the dialog remembers.
const EARLIER: usize = 20;

/// What a key asks of the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome { Redraw, Ignored, Quit,
    /// The text of the active file, to be written under this name.
    Save(String),
    /// This file read and given to `open`, or the names in this directory given to `listed`.
    Open(String), List(String),
    /// The files a line may name, the likeliest first: the program says by `sought` which one is there.
    Seek(Vec<Named>),
    /// With the system clipboard (000-APP-0032): the text copied, for the program to give it; the editor kept it too.
    Copy(Vec<u8>),
    /// With the system clipboard: the program pastes its text with `paste_text`, or the editor's own with `paste`.
    Paste }

/// What follows once a changed file was saved or given up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then { Stay, Close, Quit }

pub enum Dialog { Find(Finder), Ask(Asking), Goto(InputLine), SaveAs(InputLine, Then), Unsaved(usize, Then), Help, Files(ListState), Choose(Chooser), /** The lines a search across files found. */ Found,
                  /** A text that was not saved, and the button chosen; all there are (257-APP-0311). */ Kept(Offer, usize), NotSaved(Vec<Offer>, ListState),
                  /** The files of last time (257-APP-0313). */ Places(Vec<Place>, ListState),
                  /** What saves wrote over in the file shown (257-APP-0315). */ Versions(Vec<Version>, ListState),
                  /** The settings, and the keys with one waited for (257-APP-0316). */ Settings(usize), Keys(ListState, bool),
                  /** How many times a macro is played, the name for it, and those that have one (257-APP-0317). */ Times(InputLine), Name(InputLine), Macros(ListState),
                  /** The functions, types and headings of the file shown (257-APP-0319). */ Outline(Outline),
                  /** A word that is not in the dictionaries (257-APP-0321). */ Spelling(Asked),
                  /** The encodings and the text in each (257-APP-0322); a character that the file's one lacks, what is saved and then done, and the
                  button chosen. */ Encoding(ListState, Vec<u8>), Lacking(Lacking, String, Then, usize),
                  /** Asked before a text goes (257-APP-0312): the file, how it is on the disk, and the button chosen. */ Sure(Question, String, Stamp, Then, usize) }

// Where in a file: what the search across files found in a line, or a line and a character of it from 1, if they are said.
enum Goes { Found(usize), Place(Option<(usize, usize)>) }

/// How the panes lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split { None, Beside, Below }

const TITLES: [&str; 7] = ["File", "Edit", "Lines", "Search", "View", "Macro", "Options"];
const FILE_ITEMS: [&str; 11] = ["Open  F3", "Save  F2", "Save as  Shift+F2", "Read again", "Open files  F4", "Files of last time", "Texts not saved", "Earlier versions", "Encoding", "Close  F8", "Quit  F10"];
const EDIT_ITEMS: [&str; 12] = ["Undo  Ctrl+U", "Redo  Ctrl+Y", "Cut  Ctrl+X", "Copy  Ctrl+C", "Paste  Ctrl+V", "Select all  Ctrl+A", "Capital letters", "Small letters",
                                "One more place like this  Ctrl+N", "All places like this", "Each line selected apart  Ctrl+L", "Columns  Ctrl+Shift+Up / Down"];
const LINE_ITEMS: [&str; 13] = ["Indent  Tab", "Take indentation away  Shift+Tab", "Comment / no comment  Ctrl+/", "Duplicate  Ctrl+D", "Delete  Ctrl+K", "Move up  Ctrl+Up", "Move down  Ctrl+Down",
                                "Join  Ctrl+J", "Sort", "Sort backwards", "Drop repeated ones", "Drop blanks at the ends", "Line ends: CRLF / LF"];
const SEARCH_ITEMS: [&str; 11] = ["Find  F7", "Find next  Shift+F7", "Find previous  Alt+F7", "Replace  Ctrl+F7", "Go to line  Alt+F8", "Find in files  Shift+F3", "Lines found in files  Alt+F3", "The bracket's pair  Ctrl+]",
                                  "Functions and headings  Ctrl+F8", "Open the file named here  Shift+F8", "Check the spelling  Shift+F1"];
const VIEW_ITEMS: [&str; 7] = ["Two panes: beside, below, one  F5", "Other pane  F6", "Next file  Ctrl+PgDn", "Previous file  Ctrl+PgUp", "Bytes in hex / text  Shift+F4", "Long lines wrapped / cut", "Unknown words marked / not"];
const MACRO_ITEMS: [&str; 6] = ["Take keys down / end  Ctrl+R", "Play the last one  Ctrl+E", "Play it many times", "Play it to the end of the text", "Keep it under a name", "Macros kept"];
const OPTION_ITEMS: [&str; 6] = ["Tab width 4 / 8", "Insert / overwrite  Ins", "Syntax colours on / off", "Settings", "Keys", "Settings as a text"];
const ITEMS: [&[&str]; 7] = [&FILE_ITEMS, &EDIT_ITEMS, &LINE_ITEMS, &SEARCH_ITEMS, &VIEW_ITEMS, &MACRO_ITEMS, &OPTION_ITEMS];
const KEYS: KeyBars<'static> = KeyBars { plain: ["Help", "Save", "Open", "Files", "Split", "Pane", "Search", "Close", "Menu", "Quit"], shift: ["Spelling", "Save as", "In files", "Hex", "", "", "Next", "Named", "", ""],
                                         ctrl: ["", "", "", "", "", "", "Replace", "Outline", "", ""], alt: ["", "", "Found", "", "", "", "Previous", "Go to", "", ""] };
const HELP: [&str; 20] = [
    "Arrows, Home/End, PgUp/PgDn; Ctrl+Home/End: text; Ctrl+←/→: words",
    "Shift + movement selects; Ctrl+A: all; Ctrl+C/X/V: copy, cut, paste",
    "Ctrl+U or Alt+Backspace: undo; Ctrl+Y: redo; Ins: overwrite",
    "Tab, Shift+Tab: the selected lines' indentation; Ctrl+/: comments",
    "Ctrl+D: duplicate lines; Ctrl+K: delete; Ctrl+↑/↓: move; Ctrl+J: join",
    "Ctrl+Shift+↑/↓: columns, then Shift + arrows; Esc: one cursor again",
    "Ctrl+N: one more place like the one selected; Ctrl+L: lines apart",
    "Ctrl+]: the bracket's pair; the menu Lines: sort, drop repeated ones",
    "F3: open another file; F4: the open files; Ctrl+PgDn/PgUp: next, previous",
    "F5: two panes beside each other, one below the other, one; F6: other pane",
    "F2: save; Shift+F2: save as; F8: close the file; F10 or Esc: quit",
    "F7: find; Shift+F7: next; Alt+F7: previous; Ctrl+F7: replace",
    "Both: regular expressions, words, capitals; Alt+F8: line; Ctrl+F8: outline",
    "Shift+F3: find in files; Alt+F3: what it found; Shift+F8: open what is named",
    "Shift+F4: the bytes in hex, or the text; there Tab: digits or characters",
    "F9: menu (Options: settings, your own keys); F1: this; Shift+F1: spelling",
    "Ctrl+R: take the next keys down as a macro, end that; Ctrl+E: play it",
    "Files are opened from the first one's directory and those in it.",
    "Encodings, line ends and invalid UTF-8 are kept; menus File, Lines change them.",
    "A text not saved is kept, and offered when its file is opened again (F9).",
];

// What is said of a file that is not a text, or that is not read into memory.
fn unlike(file: &Document) -> Option<String> {
    if file.hex.is_some() { return Some(String::from("Not a text: its bytes are shown. Shift+F4 shows it as a text")); }
    let text = &file.buffer;
    if text.form().charset != Charset::Utf8 { return Some(format!("Read as {}, and saved so: File, Encoding changes it", text.form().name())); }
    text.windowed().then(|| format!("A large file ({} MiB): read from the disk as it is needed, without colours", text.len() >> 20))
}

// The digit of a key: on the Russian layout the keys of A to F too.
fn digit(c: char) -> Option<u8> {
    const RUSSIAN: [char; 6] = ['ф', 'и', 'с', 'в', 'у', 'а'];
    c.to_digit(16).map(|digit| digit as u8).or(RUSSIAN.iter().position(|&own| c.to_lowercase().eq([own])).map(|at| at as u8 + 10))
}

// The place that `text` says among `len` bytes: an offset in hexadecimal, one from the cursor `at` with a sign, or a part.
fn offset(text: &str, at: usize, len: usize) -> Option<usize> {
    let text = text.trim();
    if let Some(part) = text.strip_suffix('%') { return Some((len as u64 * part.trim().parse::<u64>().ok().filter(|&part| part <= 100)? / 100) as usize); }
    let (sign, text) = match text.strip_prefix('+') { Some(rest) => (1, rest), None => match text.strip_prefix('-') { Some(rest) => (-1, rest), None => (0, text) } };
    let digits = text.strip_prefix("0x").or(text.strip_prefix("0X")).unwrap_or(text);
    if digits.starts_with('+') { return None; }
    let by = usize::from_str_radix(digits, 16).ok()?;
    Some(match sign { 0 => by, 1 => at.saturating_add(by), _ => at.saturating_sub(by) }.min(len))
}

pub struct Editor {
    files: Vec<Document>,
    // The file each pane shows, the pane the keys go to, and where each pane's text was last drawn.
    panes: [usize; 2],
    active: usize,
    pub split: Split,
    areas: [Rect; 2],
    /// The directory the program may open files in, as `parent` names one.
    pub root: String,
    pub overwrite: bool,
    /// Among the bytes the keys put new ones in: they write over what is there unless this is asked for.
    pub insert: bool,
    pub settings: Settings,
    pub(crate) setter: Setter,
    pub(crate) checker: Checker,
    pub(crate) macros: Macros,
    clipboard: Vec<u8>,
    // What the system clipboard has instead of the last copy, which it did not take.
    stale: Option<Vec<u8>>,
    columns: bool, // the copy is a block of columns: its lines go under one another
    /// Whether the program holds the system clipboard (000-APP-0032): copies and pastes go through it then.
    pub system: bool,
    pub menu: MenuBar<'static>,
    pub dialog: Option<Dialog>,
    pub notice: Option<String>,
    /// Whether the notice says what was done (shown green: saved, replaced) rather than a problem (red).
    pub done: bool,
    // The searches made, the last one last; what was put in place of the last one.
    earlier: Vec<Query>,
    with: String,
    // The search across files, the last one's names and directory, and the line to go to in a file asked for.
    across: Option<Across>,
    names: String,
    within: Option<String>,
    going: Option<(String, Goes)>,
    /// Asked now and then in a long search: whether the user gave it up.
    pub stop: fn() -> bool,
    // The screen last drawn; where a dialog's list is on it; the tabs, each from a column to one before another.
    size: (usize, usize),
    rows: Rect,
    foot: Buttons, // the open dialog's, as they were drawn
    tabs: Vec<(usize, usize, usize)>,
    /// The modifiers held (MOD_*, `mind::input::modifiers`): the key bar shows what the keys do with them.
    pub modifiers: u8,
    buttons: u8, // the mouse buttons held at the last pointer event
    dragging: bool, // the button went down in the text: moving selects
    from: Option<(usize, usize)>, // with Ctrl held: the line and the column of a block of columns
    // What follows the save asked for.
    then: Then,
    /// What is kept of the texts for a crash.
    pub(crate) keeper: Keeper,
    /// Where the files were left.
    pub(crate) placer: Placer,
    pub(crate) versions: Versions,
    /// What is done with files that other programs change.
    pub(crate) watcher: Watcher,
}

impl Editor {
    /// A read-only file says so at once (and READ-ONLY stays in the status line).
    pub fn new(text: impl Into<Buffer>, path: &str, read_only: bool) -> Self {
        let file = Document::new(text, path, read_only);
        let unlike = unlike(&file);
        Self { files: alloc::vec![file], panes: [0; 2], active: 0, split: Split::None, areas: [Rect::new(0, 1, 80, 20); 2], root: String::from(parent(path)), overwrite: false, insert: false, settings: Settings::default(), setter: Setter::default(), checker: Checker::default(), macros: Macros::default(),
               clipboard: Vec::new(), stale: None, columns: false, system: false, menu: MenuBar::new(&TITLES, &ITEMS), dialog: None, done: !read_only, notice: if read_only { Some(String::from(Refused::ReadOnly.text())) } else { unlike }, earlier: Vec::new(), with: String::new(), across: None, names: String::new(), within: None, going: None, stop: || false,
               size: (80, 22), rows: Rect::default(), foot: Buttons::default(), tabs: Vec::new(), modifiers: 0, buttons: 0, dragging: false, from: None, then: Then::Stay, keeper: Keeper::default(), placer: Placer::default(), versions: Versions::default(), watcher: Watcher::default() }
    }

    /// The file the keys go to.
    pub fn file(&self) -> &Document { &self.files[self.panes[self.active]] }
    pub fn file_mut(&mut self) -> &mut Document { &mut self.files[self.panes[self.active]] }
    pub fn files(&self) -> &[Document] { &self.files }
    /// Where its text was last drawn.
    pub(crate) fn area(&self) -> Rect { self.areas[self.active] }
    pub(crate) fn files_mut(&mut self) -> &mut [Document] { &mut self.files }

    pub(crate) fn say(&mut self, done: bool, text: String) { (self.notice, self.done) = (Some(text), done); }
    // What a change could not do is said.
    fn told(&mut self, changed: Changed) { if let Err(why) = changed { self.say(false, String::from(why.text())); } }

    // Room for `more` bytes in the files' memory: the longest histories are given up for it, and that is said.
    pub(crate) fn spare(&mut self, more: usize) -> bool {
        while self.files.iter().map(|file| file.buffer.memory()).sum::<usize>() + more > HISTORY {
            let Some(file) = self.files.iter_mut().max_by_key(|file| file.buffer.history()).filter(|file| file.buffer.history() > 0) else { return false };
            let name = String::from(file.name());
            if !file.buffer.forget() { return false; }
            self.forgotten(&name);
        }
        true
    }
    fn forgotten(&mut self, name: &str) { self.say(false, format!("{}: earlier changes can no longer be undone, their memory was needed", name)); }
    // Makes a change that adds `more` bytes; where memory is short, histories go first.
    pub(crate) fn changed<T>(&mut self, more: usize, mut change: impl FnMut(&mut Document) -> Result<T, Refused>) -> Result<T, Refused> {
        self.file().writable()?;
        if !self.spare(more) { return Err(Refused::NoMemory); }
        self.allow();
        match change(self.file_mut()) {
            Err(Refused::NoMemory) if self.file_mut().buffer.forget() => {
                let name = String::from(self.file().name());
                self.forgotten(&name);
                self.allow();
                change(self.file_mut())
            }
            result => result,
        }
    }
    // A change may take what the files' memory still has, and a little more.
    fn allow(&mut self) { let used = self.files.iter().map(|file| file.buffer.memory()).sum(); self.file_mut().buffer.spare = HISTORY.saturating_sub(used) + SLACK; }

    // Whether both panes show one file: it keeps the other pane's place then.
    pub(crate) fn shown_index(&self) -> usize { self.panes[self.active] }
    fn shared(&self) -> bool { self.split != Split::None && self.panes[0] == self.panes[1] }

    // The active pane shows the file `index`.
    pub(crate) fn show(&mut self, index: usize) {
        if self.panes[self.active] == index { return; }
        // The other pane goes on alone with the file both showed.
        if self.shared() { let file = self.file_mut(); file.alone(); file.turn(); file.share(false); }
        self.panes[self.active] = index;
        if self.shared() { self.file_mut().share(true); }
    }

    fn other_pane(&mut self) {
        if self.split == Split::None { return self.step(1); }
        // Several cursors are of the pane they were made in.
        if self.shared() { let file = self.file_mut(); file.alone(); file.turn(); }
        self.active ^= 1;
    }

    fn set_split(&mut self, split: Split) {
        if self.shared() && split == Split::None { self.file_mut().share(false); }
        let before = core::mem::replace(&mut self.split, split);
        if before == Split::None && split != Split::None { self.panes[self.active ^ 1] = self.panes[self.active]; self.file_mut().share(true); }
    }

    /// An earlier version of the file `path` shown beside it, to be read and copied from.
    pub(crate) fn beside(&mut self, text: Vec<u8>, path: &str, version: &Version) {
        if self.split == Split::None { self.set_split(Split::Beside); }
        let files = self.files.len();
        self.other_pane();
        self.opened(text.into(), "", true);
        if self.files.len() == files && !self.file().path.is_empty() { return; }
        let called = format!("{} of {}", path.rsplit(['/', ':']).next().unwrap_or(""), when(version.at));
        self.file_mut().version_of(path, called);
        self.say(true, format!("As it was on {}: read and copy, F6 goes back to the file, F8 closes this", when(version.at)));
    }

    // The next open file (1), or the one before.
    fn step(&mut self, by: isize) { let count = self.files.len() as isize; self.show((self.panes[self.active] as isize + by).rem_euclid(count) as usize); }

    /// The file `path` read by the program, opened beside those open, or shown if it is one of them.
    pub fn open(&mut self, text: impl Into<Buffer>, path: &str, read_only: bool) {
        self.opened(text.into(), path, read_only);
        self.arrive();
    }
    fn opened(&mut self, text: Buffer, path: &str, read_only: bool) {
        if self.shown(path) { return; }
        let new = text.is_empty();
        let file = Document::new(text, path, read_only);
        if self.files.iter().map(|file| file.buffer.size()).sum::<usize>() + file.buffer.size() > TOGETHER || !self.spare(file.buffer.memory()) {
            return self.say(false, format!("{} not opened: the open files would take more than {} MiB together", file.name(), TOGETHER >> 20));
        }
        // An empty text nobody typed in makes way.
        let at = self.panes[self.active];
        if self.files[at].untouched() {
            if self.shared() { self.file_mut().share(false); }
            let before = core::mem::replace(&mut self.files[at], file);
            self.left(before);
            if self.shared() { self.file_mut().share(true); }
            self.settle_file(at);
        } else { self.add(file); }
        if read_only { self.told(Err(Refused::ReadOnly)); } else if new { self.say(true, format!("{}: a new or empty file", path)); } else if let Some(unlike) = unlike(self.file()) { self.say(true, unlike); }
    }
    // One more file, shown in the pane the keys go to.
    pub(crate) fn add(&mut self, file: Document) { self.files.push(file); self.settle_file(self.files.len() - 1); self.show(self.files.len() - 1); }
    fn settle_file(&mut self, index: usize) { self.files[index].indent = self.settings.indent; }
    // Shows `path` if it is open.
    pub(crate) fn shown(&mut self, path: &str) -> bool {
        let index = self.files.iter().position(|file| !file.path.is_empty() && same(&file.path, path));
        if let Some(index) = index { self.show(index); }
        index.is_some()
    }

    /// The program could not do what was asked.
    pub fn refused(&mut self, why: String) { self.going = None; self.say(false, why); }

    /// The names in the directory `dir`, asked for with `Outcome::List`.
    pub fn listed(&mut self, dir: &str, entries: Vec<Entry>) { self.dialog = Some(Dialog::Choose(Chooser::new(dir, &self.root, entries))); }

    /// The active file was saved (or not) as `path`.
    pub fn saved(&mut self, path: &str, result: Result<usize, String>) -> Outcome {
        let then = core::mem::replace(&mut self.then, Then::Stay);
        match result {
            Ok(bytes) => {
                let file = self.file_mut();
                file.buffer.mark_saved(); file.read_only = false; file.renamed(path);
                self.wrote();
                self.wrote_over(true);
                self.say(true, format!("Saved {} bytes", bytes));
                self.follow(then)
            }
            Err(error) => { self.wrote_over(false); self.stay(); self.say(false, format!("Not saved: {}", error)); Outcome::Redraw }
        }
    }

    pub(crate) fn follow(&mut self, then: Then) -> Outcome { match then { Then::Stay => Outcome::Redraw, Then::Close => self.close(), Then::Quit => self.quit() } }

    // Leaving was put off: no change is given up.
    pub(crate) fn stay(&mut self) { for file in &mut self.files { file.given_up = false; } }

    fn save(&mut self, then: Then) -> Outcome {
        if self.file().settings { return self.take_settings(then); }
        if self.file().path.is_empty() { self.dialog = Some(Dialog::SaveAs(InputLine::new(), then)); return Outcome::Redraw; }
        self.save_as(self.file().path.clone(), then)
    }
    fn save_as(&mut self, path: String, then: Then) -> Outcome {
        // Two texts under one name would write over each other.
        let own = self.panes[self.active];
        if self.files.iter().enumerate().any(|(index, file)| index != own && !file.path.is_empty() && same(&file.path, &path)) {
            self.stay();
            self.say(false, format!("Not saved: {} is open here too", path));
            return Outcome::Redraw;
        }
        self.then = then;
        let (trim, end) = (self.settings.trim, self.settings.end);
        if (trim || end) && self.file().hex.is_none() && !self.file().buffer.windowed() && !self.file().read_only {
            // Not done where memory is short: the text is saved all the same.
            let done = self.changed(2, |file| file.tidy(trim, end));
            self.told(done);
        }
        if let Some(lacking) = self.file().buffer.lacking() { self.dialog = Some(Dialog::Lacking(lacking, path, self.puts_off(), 0)); return Outcome::Redraw; }
        // Its file is replaced: what can be undone must not need the old one.
        if self.file().buffer.lost() { self.stay(); self.told(Err(Refused::Lost)); return Outcome::Redraw; }
        self.allow();
        if !self.file_mut().buffer.keep() { let name = String::from(self.file().name()); self.file_mut().buffer.forget(); self.forgotten(&name); }
        Outcome::Save(path)
    }

    // Closes the active file, or asks first; the last one closes the editor.
    fn close(&mut self) -> Outcome {
        let file = self.file();
        if file.buffer.modified() && !file.given_up { self.dialog = Some(Dialog::Unsaved(0, Then::Close)); return Outcome::Redraw; }
        if self.files.len() == 1 { return Outcome::Quit; }
        let index = self.panes[self.active];
        // Its pane goes with it; alone, it shows the file before.
        let next = if self.split != Split::None && !self.shared() { self.panes[self.active ^ 1] } else { index.checked_sub(1).unwrap_or(1) };
        self.set_split(Split::None);
        let closed = self.files.remove(index);
        self.left(closed);
        self.panes = [next - (next > index) as usize; 2];
        Outcome::Redraw
    }

    // Leaves the editor once no file has changes that are neither saved nor given up.
    fn quit(&mut self) -> Outcome {
        let changed = |file: &Document| file.buffer.modified() && !file.given_up;
        if !changed(self.file()) {
            let Some(index) = self.files.iter().position(changed) else { return Outcome::Quit };
            self.show(index);
        }
        self.dialog = Some(Dialog::Unsaved(0, Then::Quit));
        Outcome::Redraw
    }

    /// Its window was closed (000-APP-0323): as F10, once what is open is put away. A question about what is not saved stays.
    pub fn closes(&mut self) -> Outcome {
        let esc = Key(keys::event(KEY_ESC, 0, 0));
        if self.playing() { self.key(esc); }
        if matches!(self.dialog, Some(Dialog::Unsaved(_, Then::Quit))) { return Outcome::Redraw; }
        // A list in a list goes with the second one.
        for _ in 0..8 { if self.waits() || self.menu.open { self.press(esc, false); } }
        (self.dialog, self.menu.open) = (None, false);
        self.quit()
    }
    /// Whether it waits for an answer.
    pub fn waits(&self) -> bool { self.dialog.is_some() }

    // A text put together from what was kept of it, as a change of the file shown.
    pub(crate) fn restored(&mut self, stretches: &[(u32, u32)], beside: &[u8], cursor: usize, form: Form) -> Changed {
        if !self.spare(beside.len() + 32 * stretches.len()) { return Err(Refused::NoMemory); }
        self.allow();
        let file = self.file_mut();
        file.alone();
        file.buffer.restore(stretches, beside, form)?;
        file.fit_views();
        file.go(cursor.min(file.buffer.len()));
        if file.hex.is_none() { file.settle(); }
        Ok(())
    }

    // The file `index` read again: as one change of its text, or, if it does not fit in memory, in its place. Whether anything is
    // new, and whether it can be undone.
    pub(crate) fn read_again(&mut self, index: usize, text: Buffer, read_only: bool) -> Result<Option<bool>, Refused> {
        if !self.files[index].buffer.windowed() && !text.windowed() {
            if !self.spare(text.len()) { return Err(Refused::NoMemory); }
            let used: usize = self.files.iter().map(|file| file.buffer.memory()).sum();
            let file = &mut self.files[index];
            file.buffer.spare = HISTORY.saturating_sub(used) + SLACK;
            let new = file.reread(&text)?;
            file.buffer.mark_saved();
            file.read_only = read_only;
            return Ok(new.then_some(true));
        }
        let shared = self.shared() && self.panes[0] == index;
        if shared { self.files[index].share(false); }
        let old = &self.files[index];
        let mut new = Document::new(text, &old.path, read_only);
        if old.hex.is_some() != new.hex.is_some() { let _ = new.show_bytes(old.hex.is_some()); }
        new.go(old.cursor.min(new.buffer.len()));
        (new.top, new.left, new.cells, new.row) = (old.top.min(new.buffer.line_count() - 1), old.left, old.cells, old.row);
        if let (Some(hex), Some(old)) = (&mut new.hex, old.hex) { hex.top = old.top; }
        let before = core::mem::replace(&mut self.files[index], new);
        self.left(before);
        if shared { self.files[index].share(true); }
        Ok(Some(false))
    }
    // Nothing is asked, searched or dragged.
    pub(crate) fn free(&self) -> bool { self.dialog.is_none() && !self.menu.open && !self.busy() && !self.dragging }
    // What was to follow a save that is asked about first.
    pub(crate) fn puts_off(&mut self) -> Then { core::mem::replace(&mut self.then, Then::Stay) }

    /// The editor's own copy pasted: without the system clipboard, or where it did not answer.
    pub fn paste(&mut self) {
        let text = core::mem::take(&mut self.clipboard);
        self.put(&text, self.columns);
        self.clipboard = text;
    }

    // Pastes `text` at each cursor; the lines of a block of columns under one another at one cursor.
    fn put(&mut self, text: &[u8], columns: bool) -> bool {
        let (tab, count) = (self.settings.tab, self.file().more.len() + 1);
        let insert = self.insert;
        let pasted = self.changed(text.len() * count, |file| if file.hex.is_some() { file.paste_bytes(text, insert) } else if columns && !file.several() { file.paste_block(text, tab) } else { file.paste(text) });
        self.told(pasted);
        pasted.is_ok()
    }

    /// `text` from the system clipboard pasted, and kept as the editor's own copy (000-APP-0032).
    pub fn paste_text(&mut self, text: &[u8]) {
        if self.stale.as_deref() == Some(text) { return self.paste(); }
        let columns = self.columns && self.clipboard == text;
        if self.put(text, columns) && !text.is_empty() { (self.clipboard, self.columns) = (text.to_vec(), columns); }
    }

    /// The system clipboard did not take what was copied, and has `text`: until it has another one the editor's copy is pasted.
    pub fn copied_here(&mut self, why: String, text: Option<Vec<u8>>) { self.stale = text; self.say(false, why); }

    // Copy, cut and paste, through the system clipboard where the program holds it.
    fn copied(&mut self, cut: bool) -> Outcome {
        let tab = self.settings.tab;
        let file = self.file_mut();
        let text = match if file.hex.is_some() { file.copied_bytes() } else { file.selected(tab) } { Ok(text) => text, Err(why) => { self.told(Err(why)); return Outcome::Redraw; } };
        if text.is_empty() { return Outcome::Redraw; }
        self.columns = self.file().block().is_some() && self.file().several();
        self.stale = None;
        let file = self.file_mut();
        if cut { let gone = file.delete_selection().map(drop); self.told(gone); }
        self.clipboard = text;
        if self.system { Outcome::Copy(self.clipboard.clone()) } else { Outcome::Redraw }
    }
    fn pasted(&mut self) -> Outcome {
        let writable = self.file().writable();
        if self.system && writable.is_ok() { return Outcome::Paste; }
        self.paste();
        Outcome::Redraw
    }

    // The dialog that asks what to find, or also what to put there; a selection of several lines, or of
    // more bytes than a row has, is what it offers to stay in.
    fn asks(&mut self, purpose: Purpose) {
        let file = self.file();
        let selection = file.selection().map(|(start, end)| if file.hex.is_some() { end - start > 16 } else { file.buffer.line_of(start) != file.buffer.line_of(end) });
        // Among the digits it asks for bytes, elsewhere for a text: as the last search of that kind did.
        let (hex, bytes) = (file.hex.is_some(), file.hex.is_some_and(|hex| !hex.letters));
        let last = self.earlier.iter().rfind(|query| query.bytes == bytes).cloned().or(bytes.then(|| Query { bytes, ..Query::default() }));
        let with = if self.earlier.last().is_some_and(|query| query.bytes == bytes) { self.with.as_str() } else { "" };
        let mut finder = Finder::new(purpose, last.as_ref(), with, selection);
        finder.hex = hex;
        self.dialog = Some(Dialog::Find(finder));
    }

    // Selects the next match of the last search, or the one before.
    fn find(&mut self, back: bool) {
        let Some(query) = self.earlier.last().cloned() else { return self.asks(Purpose::Find) };
        let Ok(regex) = query.compile() else { return self.asks(Purpose::Find) };
        let file = self.file();
        let from = file.selection().unwrap_or((file.cursor, file.cursor));
        let mut stop = self.stop;
        match find::find(&regex, &file.buffer, from, back, &mut stop) {
            Ok(Some(((start, end), round))) => {
                let file = self.file_mut();
                file.select(start, end);
                // Bytes found in a text: the characters they are in.
                if file.hex.is_none() && query.bytes { file.settle(); }
                self.macros.round = round;
                if round { self.say(true, String::from(if back { "Found by going on from the end of the text" } else { "Found by going on from the start of the text" })); }
            }
            Ok(None) => self.say(false, format!("Not found: {}", query.text)),
            Err(_) => self.say(false, String::from("The search was stopped")),
        }
    }

    // What the dialog asked for: what cannot be understood stays in it.
    fn begin(&mut self, mut finder: Finder) {
        let query = finder.query();
        if query.text.is_empty() { return; }
        let regex = match query.compile() { Ok(regex) => regex, Err(why) => { finder.wrong_in(false, why); self.dialog = Some(Dialog::Find(finder)); return; } };
        let with = if finder.purpose == Purpose::Replace { finder.replacement(&regex, self.file().line_ending()) } else { Ok(Replacement::literal("")) };
        let with = match with { Ok(with) => with, Err(why) => { finder.wrong_in(true, why); self.dialog = Some(Dialog::Find(finder)); return; } };
        self.earlier.retain(|one| *one != query);
        if self.earlier.len() == EARLIER { self.earlier.remove(0); }
        self.earlier.push(query.clone());
        match finder.purpose {
            Purpose::Find => return self.find(false),
            Purpose::Replace => {}
            Purpose::Across => {
                // `/` and `A:/` are the boot disk's root.
                let within = finder.within().trim_end_matches('/');
                let within = within.strip_prefix("A:").or(within.strip_prefix("a:")).unwrap_or(within).trim_start_matches('/');
                (self.names, self.within) = (String::from(finder.names()), Some(String::from(within)));
                if let Ok(across) = Across::new(query, finder.names(), within) { (self.across, self.dialog) = (Some(across), Some(Dialog::Found)); }
                return;
            }
        }
        self.with = String::from(finder.with());
        if let Err(why) = self.file().writable() { return self.told(Err(why)); }
        let (file, selection) = (self.file(), self.file().selection());
        // All of them in the whole text or in the selection; one by one from the cursor on.
        let (from, to) = selection.filter(|_| finder.selection == Some(true)).unwrap_or((if finder.ask { selection.map_or(file.cursor, |(start, _)| start) } else { 0 }, file.buffer.len()));
        let rest = file.buffer.len() - to;
        if finder.ask { return self.ask(Asking { regex, with, rest, count: 0, button: 0 }, from, true); }
        self.replace_all(&regex, &with, from, rest, 0);
    }

    // The dialog of a search across files: in the last one's directory, or the active file's.
    fn asks_across(&mut self) {
        let within = self.within.as_deref().unwrap_or(if self.file().path.is_empty() { &self.root } else { parent(&self.file().path) });
        self.dialog = Some(Dialog::Find(Finder::across(self.earlier.iter().rfind(|query| !query.bytes), &self.names, if within.is_empty() { "/" } else { within })));
    }

    /// Whether a search across files goes on: while its list is shown.
    pub fn busy(&self) -> bool { matches!(self.dialog, Some(Dialog::Found)) && self.across.as_ref().is_some_and(|across| across.state == State::Running) }
    /// A part of that search: a directory listed, or a part of a file read.
    pub fn work(&mut self, disk: &mut dyn Files) {
        let mut stop = self.stop;
        if let Some(across) = self.across.as_mut().filter(|_| matches!(self.dialog, Some(Dialog::Found))) { across.step(disk, &self.files, &mut stop); }
    }

    fn outline(&mut self) {
        let file = self.file_mut();
        if file.hex.is_some() { return self.say(false, String::from("The bytes are shown: Shift+F4 shows the text")); }
        if file.buffer.windowed() { return self.say(false, String::from("The file is too large for a list of what is in it")); }
        let line = file.line();
        match file.headings() {
            None => self.say(false, String::from("Functions and headings are not known in such a text")),
            Some((all, _)) if all.is_empty() => self.say(true, String::from("There are no functions or headings here")),
            Some((all, more)) => self.dialog = Some(Dialog::Outline(Outline::new(all, more, line))),
        }
    }
    // The cursor to a character of a line from 1, or to its text, with some of the lines above it in sight.
    pub fn go_to(&mut self, line: usize, column: usize) {
        let above = self.areas[self.active].h / 4;
        let file = self.file_mut();
        file.placed = true;
        if file.hex.is_some() { return; }
        let line = line.min(file.buffer.line_count() - 1);
        let (start, end) = (file.buffer.line_start(line), file.buffer.line_end(line));
        let mut at = if column == 0 { crate::lines::blanks(&file.buffer, start, end) } else { start };
        // Lines of megabytes are not gone through character by character.
        for _ in 1..column.min(1 << 20) { if at >= end { break; } at = file.buffer.next(at); }
        file.go(at.min(end));
        (file.top, file.row) = (line.saturating_sub(above), 0);
    }

    // What the line of the cursor names, or what is selected in it.
    fn seek(&mut self) -> Outcome {
        const NEAR: usize = 2048;
        let file = self.file();
        if file.hex.is_some() { self.say(false, String::from("The bytes are shown: Shift+F4 shows the text")); return Outcome::Redraw; }
        let (text, cursor, line) = (&file.buffer, file.cursor, file.line());
        let (start, end) = match file.selection() {
            Some((start, end)) if end - start < NEAR => (start, end),
            _ => (text.line_start(line).max(cursor.saturating_sub(NEAR)), text.line_end(line).min(cursor + NEAR)),
        };
        let before = String::from_utf8_lossy(&text.bytes(start, cursor)).into_owned();
        let around = before.clone() + &String::from_utf8_lossy(&text.bytes(cursor, end));
        let dir = String::from(if file.path.is_empty() { &self.root } else { crate::chooser::parent(&file.path) });
        let places: Vec<Named> = named::named(&around, before.len()).iter().flat_map(|(name, at)| named::places(&dir, name).into_iter().map(|path| (path, *at))).collect();
        if places.is_empty() { self.say(false, String::from("No file is named in this line")); return Outcome::Redraw; }
        Outcome::Seek(places)
    }

    /// Goes to the first of the files that is there, opened if it is not: in the other pane where there is one, so that what
    /// names it stays in sight.
    pub fn sought(&mut self, places: Vec<Named>, there: &mut dyn FnMut(&str) -> bool) -> Outcome {
        let first = places.first().map_or(String::new(), |(path, _)| path.clone());
        let Some((path, at)) = places.into_iter().find(|(path, _)| self.files.iter().any(|file| !file.path.is_empty() && same(&file.path, path)) || there(path)) else {
            self.say(false, format!("No file named in this line is there: not {} either", first));
            return Outcome::Redraw;
        };
        if self.split != Split::None { self.other_pane(); }
        self.going = Some((path.clone(), Goes::Place(at)));
        if self.shown(&path) { self.arrive(); Outcome::Redraw } else { Outcome::Open(path) }
    }

    // The chosen line of the list is gone to, its file opened if it is not.
    fn go(&mut self) -> Outcome {
        let Some(across) = &self.across else { return Outcome::Redraw };
        let Some(place) = across.places.get(across.list.selected) else { self.dialog = Some(Dialog::Found); return Outcome::Redraw };
        let path = across.paths[place.file].clone();
        self.going = Some((path.clone(), Goes::Found(place.line)));
        if self.shown(&path) { self.arrive(); Outcome::Redraw } else { Outcome::Open(path) }
    }
    // In the file gone to: what was found in the line, or the line itself where the file has changed since.
    fn arrive(&mut self) {
        let Some((path, goes)) = self.going.take() else { return };
        if !same(&self.file().path, &path) { return; }
        let line = match goes {
            Goes::Found(line) => line,
            Goes::Place(Some((line, column))) => return self.go_to(line - 1, column),
            Goes::Place(None) => return,
        };
        let Some(across) = &self.across else { return };
        let file = &mut self.files[self.panes[self.active]];
        file.placed = true;
        let at = file.buffer.line_start(line.min(file.buffer.line_count() - 1));
        file.go(at);
        let mut stop = self.stop;
        if let Ok(Some((start, end))) = crate::regex::Search::new(&across.regex).find_in(&file.buffer, at, &mut stop) { if file.buffer.line_of(start) == line { file.select(start, end); } }
    }

    fn replace_all(&mut self, regex: &Regex, with: &Replacement, from: usize, rest: usize, before: usize) {
        let mut stop = self.stop;
        let more = if self.file().buffer.windowed() { 0 } else { self.file().buffer.len() };
        match self.changed(more, |file| file.replace_all(regex, with, from, rest, &mut stop)) {
            Ok(count) => { let also = self.notice.take().map_or(String::new(), |lost| format!(". {}", lost)); self.say(true, format!("Replaced {}{}", before + count, also)); }
            Err(why) => self.told(Err(why)),
        }
    }

    // Shows the next place of a replacement that asks, from `from` on; `first` allows an empty match right there.
    fn ask(&mut self, asking: Asking, from: usize, first: bool) {
        let text = &self.file().buffer;
        let (mut search, mut stop) = (crate::regex::Search::new(&asking.regex), self.stop);
        let found = if first { search.find_in(text, from, &mut stop) } else { search.after_in(text, from, &mut stop) };
        match found {
            Ok(Some((start, end))) if end + asking.rest <= text.len() => { self.file_mut().select(start, end); self.dialog = Some(Dialog::Ask(asking)); }
            Err(_) => self.say(false, String::from("The search was stopped")),
            _ => self.asked(asking.count),
        }
    }
    fn asked(&mut self, count: usize) { self.file_mut().anchor = None; self.say(true, format!("Replaced {}", count)); }

    // An answer at the place shown: yes, no, all from here on, or no more.
    fn answer(&mut self, mut asking: Asking, answer: usize) {
        let file = self.file();
        let (start, end) = file.selection().unwrap_or((file.cursor, file.cursor));
        match answer {
            0 => {
                let mut stop = self.stop;
                match self.changed(0, |file| file.replace_one(&asking.regex, &asking.with, &mut stop)) {
                    Ok(next) => { asking.count += 1; self.ask(asking, next, false); }
                    Err(why) => self.told(Err(why)),
                }
            }
            1 => self.ask(asking, end, false),
            2 => self.replace_all(&asking.regex, &asking.with, start, asking.rest, asking.count),
            _ => self.asked(asking.count),
        }
    }

    pub fn command(&mut self, menu: usize, item: usize) -> Outcome {
        let set = |text: &str| { let mut line = InputLine::new(); line.set(text); line };
        // Lines, words and several cursors are the text's.
        if self.file().hex.is_some() && matches!((menu, item), (1, 6..) | (2, _) | (3, 7)) { self.say(false, String::from("This is done in the text: Shift+F4 shows it")); return Outcome::Redraw; }
        match (menu, item) {
            // Beside the file shown, or where files may be opened.
            (0, 0) => return Outcome::List(String::from(if self.file().path.is_empty() { &self.root } else { parent(&self.file().path) })),
            (0, 1) => return self.save(Then::Stay),
            (0, 2) => self.dialog = Some(Dialog::SaveAs(set(&self.file().path), Then::Stay)),
            (0, 3) => self.read_file_again(),
            (0, 4) => self.dialog = Some(Dialog::Files(ListState { selected: self.panes[self.active], top: 0 })),
            (0, 5) => self.placer.listing = true,
            (0, 6) => self.keeper.listing = true,
            (0, 7) => self.versions.listing = true,
            (0, 8) => self.encoding(),
            (0, 9) => return self.close(),
            (0, _) => return self.quit(),
            (1, 0 | 1) => { let undone = self.file_mut().undo(item == 1); self.told(undone); }
            (1, 2) => return self.copied(true),
            (1, 3) => return self.copied(false),
            (1, 4) => return self.pasted(),
            (1, 5) => { let file = self.file_mut(); let end = file.buffer.len(); file.select(0, end); }
            (1, 6 | 7) => self.case(item == 6),
            (1, 8 | 9) => self.alike(item == 9),
            (1, 10) => {
                if self.file().spots().iter().all(|spot| spot.range().0 == spot.range().1) { self.say(false, String::from("Select some lines first")); }
                else if !self.file_mut().by_lines() { self.most(); }
            }
            (1, _) => self.stretch(1, 0, None),
            (2, _) => self.lines(item),
            (3, 0) => self.asks(Purpose::Find),
            (3, 1) => self.find(false),
            (3, 2) => self.find(true),
            (3, 3) => self.asks(Purpose::Replace),
            (3, 4) => self.dialog = Some(Dialog::Goto(InputLine::new())),
            (3, 6) if self.across.is_some() => self.dialog = Some(Dialog::Found),
            (3, 7) => self.bracket(),
            (3, 8) => self.outline(),
            (3, 9) => return self.seek(),
            (3, 10) => self.check_spelling(),
            (3, _) => self.asks_across(),
            (4, 0) => self.set_split(match self.split { Split::None => Split::Beside, Split::Beside => Split::Below, Split::Below => Split::None }),
            (4, 1) => self.other_pane(),
            (4, 2) => self.step(1),
            (4, 3) => self.step(-1),
            (4, 4) => self.show_bytes(),
            (4, 5) => { self.settings.wrap = !self.settings.wrap; self.set_changed(); }
            (4, _) => { self.settings.spelling = !self.settings.spelling; self.set_changed(); }
            (5, 0) => self.record(),
            (5, 1) => self.play_last(Some(1)),
            (5, 2) => self.dialog = Some(Dialog::Times(InputLine::new())),
            (5, 3) => self.play_last(None),
            (5, 4) if self.macros.last.is_empty() => self.say(false, String::from("There is no macro yet: Ctrl+R takes your keys down")),
            (5, 4) => self.dialog = Some(Dialog::Name(InputLine::new())),
            (5, _) if self.settings.macros.is_empty() => self.say(true, String::from("None yet: \"Keep it under a name\" makes one of the last")),
            (5, _) => self.dialog = Some(Dialog::Macros(ListState::default())),
            (6, 0) => { self.settings.tab = if self.settings.tab == 4 { 8 } else { 4 }; self.set_changed(); }
            (6, 1) if self.file().hex.is_some() => self.insert = !self.insert,
            (6, 1) => self.overwrite = !self.overwrite,
            (6, 2) => { self.settings.colours = !self.settings.colours; self.set_changed(); }
            (6, 3) => self.dialog = Some(Dialog::Settings(0)),
            (6, 4) => self.dialog = Some(Dialog::Keys(ListState::default(), false)),
            _ => self.open_settings(),
        }
        Outcome::Redraw
    }

    // The text or the bytes of its file: in another encoding than UTF-8 those are put in its place.
    fn show_bytes(&mut self) {
        let bytes = self.file().hex.is_none();
        if !self.spare(2 * self.file().buffer.len()) { return self.told(Err(Refused::NoMemory)); }
        self.allow();
        let before = self.file().buffer.form();
        if let Err(why) = self.file_mut().show_bytes(bytes) { return self.told(Err(why)); }
        if before.bytes && self.file().buffer.form().plain() && !before.plain() { self.say(false, format!("These bytes are no longer {}: they are shown as they are", before.name())); }
    }

    fn encoding(&mut self) {
        if self.file().buffer.windowed() { return self.say(false, format!("A file over {} MiB is read as UTF-8 only", LIMIT >> 20)); }
        let own = self.file().buffer.form().charset;
        let selected = charset::ALL.iter().position(|&one| one == own).unwrap_or(0);
        self.dialog = Some(Dialog::Encoding(ListState { selected, top: 0 }, self.file().sample()));
    }
    // The bytes of the file read in this encoding.
    fn read_so(&mut self, charset: Charset) {
        let form = self.file().buffer.form();
        if form.charset == charset && !form.bytes { return self.say(true, format!("It is read as {} already", form.name())); }
        if !self.spare(3 * self.file().buffer.len()) { return self.told(Err(Refused::NoMemory)); }
        self.allow();
        match self.file_mut().read_as(charset) {
            Ok(true) => { let name = self.file().buffer.form().name(); self.say(true, format!("Read as {}; Ctrl+U takes it back", name)); }
            Ok(false) => self.say(false, format!("It is not in {}: some of its bytes are no characters there", charset.name())),
            Err(why) => self.told(Err(why)),
        }
    }
    // The text saved in this encoding from now on, one of pairs of bytes with a mark, as other systems want it.
    fn write_so(&mut self, charset: Charset) {
        let form = self.file().buffer.form();
        if form.charset == charset { return self.say(true, format!("It is saved as {} already", form.name())); }
        self.written(Form { charset, mark: charset.unit() == 2, bytes: false });
    }
    fn turn_mark(&mut self) {
        let form = self.file().buffer.form();
        if form.charset.mark().is_empty() { return self.say(false, format!("There is no BOM in {}", form.charset.name())); }
        self.written(Form { mark: !form.mark, ..form });
    }
    fn written(&mut self, form: Form) {
        if self.file().hex.is_some() { return self.say(false, String::from("This is done in the text: Shift+F4 shows it")); }
        if let Err(why) = self.file_mut().write_as(form) { return self.told(Err(why)); }
        let name = form.name();
        match self.file().buffer.lacking() {
            Some(lacking) => { let line = self.file().buffer.line_of(lacking.at) + 1; self.say(false, format!("{} lacks {} of its characters, the first in line {}", name, lacking.count, line)); }
            None => self.say(true, format!("F2 saves it as {}", name)),
        }
    }

    // The menu Lines (257-APP-0307), for the lines selected or the cursor's.
    fn lines(&mut self, item: usize) {
        let tab = self.settings.tab;
        // The most that is added: the lines worked on twice over, and what is put into them.
        let file = self.file();
        let (first, last) = if item >= 8 { file.rows_or_all() } else { file.rows() };
        // To put lines in another order they have to lie together.
        if matches!(item, 3 | 5..=10) && file.runs().len() > 1 { return self.say(false, String::from("The cursors are in lines apart: this is for lines beside each other")); }
        let long = file.buffer.line_start(last + 1).max(file.buffer.line_end(last)) - file.buffer.line_start(first);
        let more = 2 * long + 16 * (last + 1 - first);
        let said = |count: usize, done: &str, none: &str| if count > 0 { (true, done.replace("{}", &format!("{} line{}", count, if count == 1 { "" } else { "s" }))) } else { (false, String::from(none)) };
        let told = match item {
            0 | 1 => self.changed(more, |file| file.indent(item == 0, tab)).map(|_| None),
            2 => self.changed(more, |file| file.comment()).map(|known| {
                (!known).then(|| (false, self.file().syntax.map_or(String::from("The file's name says no language: its comments are not known"), |language| format!("{} has no comments that go to the end of a line", language.name))))
            }),
            3 => self.changed(more, Document::duplicate).map(|_| None),
            4 => self.changed(0, |file| file.delete_lines(tab)).map(|_| None),
            5 | 6 => self.changed(more, |file| file.shift(item == 6)).map(|_| None),
            7 => self.changed(more, Document::join).map(|_| None),
            8 | 9 => self.changed(more, |file| file.sort(item == 9)).map(|count| Some(said(count.unwrap_or(0), "{} sorted", "The lines are in this order"))),
            10 => self.changed(more, Document::unrepeat).map(|count| Some(said(count, "{} dropped", "No line is repeated"))),
            11 => self.changed(0, Document::trim).map(|count| Some(said(count, "{} trimmed", "No line ends with blanks"))),
            _ => self.changed(self.file().buffer.line_count(), Document::turn_ends).map(|(crlf, count)| Some(said(count, if crlf { "{} changed to CRLF" } else { "{} changed to LF" }, "There is one line, without an end"))),
        };
        match told {
            Ok(Some((done, text))) => self.say(done, text),
            Ok(None) => {}
            Err(why) => self.told(Err(why)),
        }
    }

    fn most(&mut self) { self.say(false, format!("A file has {} cursors at most: Ctrl+F7 changes more places", MOST)); }

    // A block of columns begun at the cursor, or the one there is made longer or wider.
    fn stretch(&mut self, lines: isize, columns: isize, end: Option<bool>) {
        let tab = self.settings.tab;
        if !self.file_mut().stretch(lines, columns, end, tab) { self.most(); }
    }

    // One more place that has what is selected, or all of them, each with a cursor.
    fn alike(&mut self, all: bool) {
        // A copy of the text is searched.
        let long = self.file().buffer.len();
        if !self.spare(long) { return self.told(Err(Refused::NoMemory)); }
        match self.file_mut().alike(all) {
            Ok(Some(0)) => { let word = self.file().selection().is_some(); self.say(false, String::from(if word { "There are no more places like this" } else { "There is no word at the cursor" })); }
            Ok(Some(_)) if all => { let count = self.file().more.len() + 1; self.say(true, format!("{} places", count)); }
            Ok(Some(_)) => {}
            Ok(None) => self.most(),
            Err(why) => self.told(Err(why)),
        }
    }

    fn case(&mut self, capital: bool) {
        let more = self.file().spots().iter().map(|spot| 2 * (spot.range().1 - spot.range().0)).sum();
        match self.changed(more, |file| file.case(capital)) {
            Ok(true) => {}
            Ok(false) => self.say(false, String::from("There is no word at the cursor")),
            Err(why) => self.told(Err(why)),
        }
    }

    // To the bracket that goes with the one at the cursor.
    fn bracket(&mut self) {
        let file = self.file_mut();
        let last = file.buffer.line_count() - 1;
        match file.bracket().map(|at| file.pair(at, 0, last)) {
            Some(Some(at)) => file.go(at),
            Some(None) => self.say(false, String::from("This bracket has no pair")),
            None => self.say(false, String::from("There is no bracket at the cursor")),
        }
    }

    // What the chooser asked for: a directory is listed, a file opened.
    fn chosen(&mut self, chosen: Chosen) -> Outcome {
        match chosen {
            Chosen::List(dir) => Outcome::List(dir),
            Chosen::Open(path) => if self.shown(&path) { Outcome::Redraw } else { Outcome::Open(path) },
            Chosen::Nothing | Chosen::Cancel => Outcome::Redraw,
        }
    }

    fn dialog_key(&mut self, key: Key) -> Outcome {
        let Some(mut dialog) = self.dialog.take() else { return Outcome::Ignored };
        let height = self.rows.h;
        let keep = match &mut dialog {
            Dialog::Help => !matches!(key.code(), Code::Esc | Code::Enter | Code::F(1) | Code::F(10)),
            Dialog::Find(finder) => match finder.key(key, &self.earlier) {
                Told::Nothing => true,
                Told::Cancel => false,
                Told::Go => { if let Dialog::Find(finder) = dialog { self.begin(finder); } return Outcome::Redraw; }
            },
            Dialog::Ask(asking) => {
                let answer = match key.code() {
                    Code::Left => { asking.button = (asking.button + ANSWERS.len() - 1) % ANSWERS.len(); None }
                    Code::Right | Code::Tab => { asking.button = (asking.button + 1) % ANSWERS.len(); None }
                    Code::Enter => Some(asking.button),
                    Code::Esc | Code::F(10) => Some(3),
                    // The letters' keys on the Russian layout too.
                    _ => match key.text().map(|c| c.to_lowercase().next().unwrap_or(c)) { Some('y' | 'н') => Some(0), Some('n' | 'т') => Some(1), Some('a' | 'ф') => Some(2), Some('s' | 'ы') => Some(3), _ => None },
                };
                match answer {
                    Some(answer) => { if let Dialog::Ask(asking) = dialog { self.answer(asking, answer); } return Outcome::Redraw; }
                    None => true,
                }
            }
            Dialog::Goto(line) => match line.key(key) {
                Edit::Submit if self.file().hex.is_some() => {
                    let file = self.file_mut();
                    match offset(line.as_str(), file.cursor, file.buffer.len()) { Some(at) => file.go(at), None => self.say(false, String::from("An offset in hex, please: 1F, 0x1F, +10, -10; or 50%")) }
                    false
                }
                Edit::Submit => {
                    // `12`, or `12:5` with a character of the line.
                    let (line, column) = line.as_str().split_once(':').unwrap_or((line.as_str(), "1"));
                    match (line.trim().parse::<usize>(), column.trim().parse::<usize>()) {
                        (Ok(line), Ok(column)) if line >= 1 && column >= 1 => self.go_to(line - 1, column),
                        _ => self.say(false, String::from("A line number, please")),
                    }
                    false
                }
                Edit::Cancel => false,
                _ => true,
            },
            Dialog::SaveAs(line, then) => match line.key(key) {
                Edit::Submit => {
                    let path = String::from(line.as_str().trim());
                    if path.is_empty() { self.stay(); return Outcome::Redraw; }
                    return self.save_as(path, *then);
                }
                Edit::Cancel => { self.stay(); false }
                _ => true,
            },
            Dialog::Unsaved(selected, then) => {
                let answer = match key.code() {
                    Code::Left => { *selected = (*selected + 2) % 3; None }
                    Code::Right | Code::Tab => { *selected = (*selected + 1) % 3; None }
                    Code::Enter => Some(*selected),
                    Code::Esc => Some(2),
                    _ => None,
                };
                match answer {
                    Some(0) => return self.save(*then),
                    Some(1) => { self.file_mut().given_up = true; return if *then == Then::Close { self.close() } else { self.quit() }; }
                    Some(_) => { self.stay(); false }
                    None => true,
                }
            }
            Dialog::Files(list) => match key.code() {
                Code::Esc | Code::F(4 | 10) => false,
                Code::Enter => { self.show(list.selected); false }
                _ => { list.key(key, self.files.len(), height); true }
            },
            Dialog::Found => {
                let Some(across) = &mut self.across else { return Outcome::Redraw };
                match key.code() {
                    // The first Esc ends the search, the next one closes the list; closed by F3 it goes on when shown again.
                    Code::Esc if across.state == State::Running => { across.state = State::Stopped; true }
                    Code::Esc | Code::F(10) => false,
                    Code::F(3) => { if key.shift() { self.asks_across(); } false }
                    Code::Enter => return self.go(),
                    _ => { across.list.key(key, across.places.len(), height); true }
                }
            }
            Dialog::Kept(offer, selected) => {
                let whole = offer.whole();
                match buttons_key(key, selected, if whole { 3 } else { 2 }) {
                    None => true,
                    Some(chosen) => {
                        let answer = match chosen { Some(0) if whole => Answer::Restore, Some(at) if at == 1 + whole as usize => Answer::Drop, _ => Answer::Later };
                        if let Dialog::Kept(offer, _) = dialog { self.answer_kept(offer, answer); }
                        return Outcome::Redraw;
                    }
                }
            }
            Dialog::Sure(question, _, _, then, selected) => match buttons_key(key, selected, question.buttons().len()) {
                None => true,
                Some(chosen) => {
                    self.stay();
                    let (question, then) = (*question, *then);
                    let Dialog::Sure(_, path, is, ..) = dialog else { return Outcome::Redraw };
                    if self.sure(question, path.clone(), is, chosen) { self.then = then; return Outcome::Save(path); }
                    return Outcome::Redraw;
                }
            },
            Dialog::Encoding(list, _) => match key.code() {
                Code::Esc | Code::F(10) => false,
                Code::Enter => { self.read_so(charset::ALL[list.selected]); false }
                Code::F(2) => { self.write_so(charset::ALL[list.selected]); false }
                Code::F(3) => { self.turn_mark(); false }
                _ => { list.key(key, charset::ALL.len(), height); true }
            },
            Dialog::Lacking(lacking, path, then, selected) => match buttons_key(key, selected, 3) {
                None => true,
                Some(chosen) => {
                    let (at, path, then) = (lacking.at, core::mem::take(path), *then);
                    match chosen {
                        Some(0) => match self.file_mut().write_as(PLAIN) { Ok(()) => return self.save_as(path, then), Err(why) => { self.stay(); self.told(Err(why)); } },
                        Some(1) => { self.stay(); self.file_mut().go(at); }
                        _ => self.stay(),
                    }
                    false
                }
            },
            Dialog::NotSaved(offers, list) => match key.code() {
                Code::Esc | Code::F(10) => false,
                Code::Enter => { let offer = offers.swap_remove(list.selected); return self.take_up(offer); }
                _ => { list.key(key, offers.len(), height); true }
            },
            Dialog::Places(list, state) => match key.code() {
                Code::Esc | Code::F(10) => false,
                Code::Enter | Code::F(4) => { self.open_places(list, state.selected, key.code() == Code::F(4)); false }
                Code::Delete => {
                    self.forget_place(list.remove(state.selected).path);
                    state.selected = state.selected.min(list.len().saturating_sub(1));
                    !list.is_empty()
                }
                _ => { state.key(key, list.len(), height); true }
            },
            Dialog::Versions(versions, list) => match key.code() {
                Code::Esc | Code::F(10) => false,
                Code::Enter => { self.wish(versions.swap_remove(list.selected), Wish::PutBack); false }
                Code::F(3) => { self.wish(versions.swap_remove(list.selected), Wish::Beside); false }
                Code::Delete => {
                    self.wish(versions.remove(list.selected), Wish::Drop);
                    list.selected = list.selected.min(versions.len().saturating_sub(1));
                    !versions.is_empty()
                }
                _ => { list.key(key, versions.len(), height); true }
            },
            Dialog::Settings(row) => { let mut at = *row; let stays = self.settings_key(key, &mut at); *row = at; stays }
            Dialog::Keys(list, waiting) => if core::mem::take(waiting) {
                if key.code() != Code::Esc { self.give_key(list.selected, key); }
                true
            } else {
                match key.code() {
                    Code::Esc | Code::F(10) => false,
                    Code::Enter => { self.notice = None; *waiting = true; true }
                    Code::Delete => { self.own_key_again(list.selected); true }
                    _ => { self.notice = None; list.key(key, self.key_rows().len(), height); true }
                }
            },
            Dialog::Times(line) => match line.key(key) {
                Edit::Submit => {
                    match line.as_str().trim().parse::<usize>() { Ok(times) if (1..=1_000_000).contains(&times) => self.play_last(Some(times)), _ => self.say(false, String::from("A number, please, up to 1000000")) }
                    false
                }
                Edit::Cancel => false,
                _ => true,
            },
            Dialog::Name(line) => match line.key(key) {
                Edit::Submit => { let name = String::from(line.as_str().trim()); self.keep_macro(&name); false }
                Edit::Cancel => false,
                _ => true,
            },
            Dialog::Macros(list) => match key.code() {
                Code::Esc | Code::F(10) => false,
                Code::Enter => { let name = self.settings.macros[list.selected].name.clone(); self.play_named(&name); false }
                Code::Delete => {
                    self.drop_macro(list.selected);
                    list.selected = list.selected.min(self.settings.macros.len().saturating_sub(1));
                    !self.settings.macros.is_empty()
                }
                _ => { list.key(key, self.settings.macros.len(), height); true }
            },
            Dialog::Outline(outline) => match outline.key(key, height) { To::Stay => true, To::Leave => false, To::Line(line) => { self.go_to(line, 0); false } },
            Dialog::Spelling(asked) => match asked.key(key, height) { Spelled::Stay => true, Spelled::Leave => false, done => { self.spelled(asked, done); false } },
            Dialog::Choose(chooser) => match chooser.key(key) { Chosen::Nothing => true, Chosen::Cancel => false, chosen => return self.chosen(chosen) },
        };
        if keep && self.dialog.is_none() { self.dialog = Some(dialog); }
        Outcome::Redraw
    }

    // A text that was not saved, chosen among all: it is offered in its file, which is opened if it is not.
    fn take_up(&mut self, offer: Offer) -> Outcome {
        let path = &offer.head.path;
        if path.is_empty() { if !self.file().untouched() { self.files.push(Document::new(Vec::new(), "", false)); self.show(self.files.len() - 1); } }
        else if !self.shown(path) { return Outcome::Open(path.clone()); }
        self.dialog = Some(Dialog::Kept(offer, 0));
        Outcome::Redraw
    }

    // The key a button of the dialog stands for, or the words at its foot (000-APP-0304).
    fn foot_key(&mut self, x: usize, y: usize) -> Option<Key> {
        let foot = self.foot;
        match self.dialog.as_mut()? {
            Dialog::Ask(asking) => foot.choose(x, y, &mut asking.button),
            Dialog::Unsaved(selected, _) | Dialog::Kept(_, selected) | Dialog::Sure(.., selected) | Dialog::Lacking(.., selected) => foot.choose(x, y, selected),
            Dialog::Found if self.across.as_ref().is_some_and(|across| across.state == State::Running) => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_ESC, 0), (KEY_F1 + 2, MOD_ALT)]),
            Dialog::Found => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_F1 + 2, MOD_SHIFT)]),
            Dialog::Places(..) => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_F1 + 3, 0), (KEY_DELETE, 0), (KEY_ESC, 0)]),
            Dialog::Versions(..) => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_F1 + 2, 0), (KEY_DELETE, 0), (KEY_ESC, 0)]),
            Dialog::Encoding(..) => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_F1 + 1, 0), (KEY_F1 + 2, 0), (KEY_ESC, 0)]),
            Dialog::Keys(_, false) => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_DELETE, 0), (KEY_ESC, 0)]),
            Dialog::Macros(_) => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_DELETE, 0), (KEY_ESC, 0)]),
            Dialog::Outline(_) => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_ESC, 0)]),
            Dialog::Spelling(_) => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_F1 + 6, 0), (KEY_F1 + 7, 0), (KEY_F1 + 1, 0), (KEY_ESC, 0)]),
            Dialog::Settings(_) => foot.keyed(x, y, &[(KEY_ESC, 0), (KEY_RIGHT, 0)]),
            // Read, and closed by a press anywhere.
            Dialog::Help => Some(Key(keys::event(KEY_ESC, 0, 0))),
            _ => foot.answer(x, y),
        }
    }

    // The mouse in a dialog: a press on a button does what its key does, in a list it takes a row, the wheel moves along it.
    fn dialog_pointer(&mut self, x: usize, y: usize, pressed: bool, wheel: i32) -> Outcome {
        if let Some(key) = if pressed { self.foot_key(x, y) } else { None } { return self.dialog_key(key); }
        let (files, rows) = (self.files.len(), self.rows);
        let (list, len) = match &mut self.dialog {
            Some(Dialog::Files(list)) => (list, files),
            Some(Dialog::NotSaved(offers, list)) => (list, offers.len()),
            Some(Dialog::Places(places, list)) => (list, places.len()),
            Some(Dialog::Versions(versions, list)) => (list, versions.len()),
            Some(Dialog::Encoding(list, _)) => (list, charset::ALL.len()),
            Some(Dialog::Keys(list, false)) => (list, commands::all().count() + self.settings.macros.len()),
            Some(Dialog::Macros(list)) => (list, self.settings.macros.len()),
            Some(Dialog::Outline(outline)) => (&mut outline.list, outline.shown.len()),
            Some(Dialog::Spelling(asked)) => (&mut asked.list, asked.meant.len()),
            // A press on a setting turns it.
            Some(Dialog::Settings(row)) => {
                if !pressed || !rows.contains(x, y) { return Outcome::Ignored; }
                *row = (y - rows.y).min(ROWS.len() - 1);
                return self.dialog_key(Key(keys::event(KEY_ENTER, 0, 0)));
            }
            Some(Dialog::Find(finder)) => return if pressed && finder.press(y) { Outcome::Redraw } else { Outcome::Ignored },
            Some(Dialog::Found) => match &mut self.across { Some(across) => { let len = across.places.len(); (&mut across.list, len) } None => return Outcome::Ignored },
            Some(Dialog::Choose(chooser)) => {
                let Some(chosen) = chooser.pointer(x, y, pressed, wheel) else { return Outcome::Ignored };
                if chosen != Chosen::Nothing { self.dialog = None; }
                return self.chosen(chosen);
            }
            _ => return Outcome::Ignored,
        };
        if wheel != 0 && len > 0 {
            let to = (list.selected as i64 + 3 * wheel as i64).clamp(0, len as i64 - 1) as usize;
            list.select(to, len, rows.h);
            if let Some(Dialog::Spelling(asked)) = &mut self.dialog { asked.take(); }
            return Outcome::Redraw;
        }
        let row = list.top + y.saturating_sub(rows.y);
        if !pressed || !rows.contains(x, y) || row >= len { return Outcome::Ignored; }
        list.selected = row;
        match self.dialog.take() {
            Some(Dialog::Found) => self.go(),
            Some(Dialog::NotSaved(mut offers, _)) => self.take_up(offers.swap_remove(row)),
            Some(Dialog::Places(places, _)) => { self.open_places(&places, row, false); Outcome::Redraw }
            Some(Dialog::Versions(mut versions, _)) => { self.wish(versions.swap_remove(row), Wish::Beside); Outcome::Redraw }
            Some(Dialog::Encoding(..)) => { self.read_so(charset::ALL[row]); Outcome::Redraw }
            Some(Dialog::Outline(outline)) => { if let Some(line) = outline.line() { self.go_to(line, 0); } Outcome::Redraw }
            Some(Dialog::Spelling(mut asked)) => { asked.take(); self.spelled(&asked, Spelled::Change); Outcome::Redraw }
            Some(Dialog::Macros(_)) => { let name = self.settings.macros[row].name.clone(); self.play_named(&name); Outcome::Redraw }
            _ => { self.show(row); Outcome::Redraw }
        }
    }

    /// The mouse at cell (x, y) of the screen the editor last drew (issue u013): a button of the key bar does what
    /// its key does (with the modifiers held), an open menu takes clicks and highlights the item under the mouse, a
    /// click in the text puts the cursor there and a drag selects, the wheel moves it three lines a step, a tab shows its
    /// file.
    pub fn pointer(&mut self, x: usize, y: usize, buttons: u8, wheel: i32) -> Outcome {
        let held = buttons & POINTER_LEFT != 0;
        let pressed = held && self.buttons & POINTER_LEFT == 0;
        self.buttons = buttons;
        if self.playing() { return Outcome::Ignored; }
        self.begun();
        self.dragging &= held && !pressed;
        if self.dialog.is_some() { return self.dialog_pointer(x, y, pressed, wheel); }
        if self.menu.open {
            let before = (self.menu.menu, self.menu.item);
            return match self.menu.pointer_as(x, y, 0, pressed, &|menu, item| self.setter.says(menu, item)) {
                Some(MenuAction::Chosen(menu, item)) => self.command(menu, item),
                Some(MenuAction::None) if (self.menu.menu, self.menu.item) == before => Outcome::Ignored,
                _ => Outcome::Redraw,
            };
        }
        let (width, height) = self.size;
        if pressed && y + 1 == height {
            return Key::from_event(keys::event(KEY_F1 + fkey_at(width, x) - 1, 0, self.modifiers)).map_or(Outcome::Ignored, |key| self.key(key));
        }
        if pressed && y == 1 {
            if let Some(&(index, ..)) = self.tabs.iter().find(|&&(_, from, to)| x >= from && x < to) { self.notice = None; self.show(index); return Outcome::Redraw; }
        }
        let tab = self.settings.tab;
        if self.dragging {
            // Past the pane's edge as far as its nearest cell.
            let area = self.areas[self.active];
            let (x, y) = (x.clamp(area.x, area.right().max(area.x + 1) - 1) - area.x, y.clamp(area.y, area.bottom().max(area.y + 1) - 1) - area.y);
            let from = self.from;
            let file = self.file_mut();
            if let Some(from) = from {
                // With Ctrl held when it went down: columns, those past the ends of the lines too.
                let to = file.place_at(x, y, tab);
                if file.block().map_or(from, |block| block.to) == to { return Outcome::Ignored; }
                if !file.select_block(from, to, tab) { self.most(); }
                return Outcome::Redraw;
            }
            let was = file.cursor;
            if file.hex.is_some() { file.press(x, y, true); } else { let at = file.shown_at(x, y, tab); if at != was { file.move_to(at, true); } }
            return if file.cursor == was { Outcome::Ignored } else { Outcome::Redraw };
        }
        let panes = if self.split == Split::None { 1 } else { 2 };
        let Some(pane) = (0..panes).map(|by| self.active ^ by).find(|&pane| self.areas[pane].contains(x, y)) else { return Outcome::Ignored };
        if wheel != 0 {
            // The pane under the mouse moves; the keys stay with theirs.
            let Some(key) = Key::from_event(keys::event(if wheel < 0 { KEY_UP } else { KEY_DOWN }, 0, 0)) else { return Outcome::Ignored };
            let away = pane != self.active;
            if away { self.other_pane(); }
            for _ in 0..3 * wheel.unsigned_abs() { self.press(key, false); }
            if away { self.other_pane(); }
            return Outcome::Redraw;
        }
        if !pressed { return Outcome::Ignored; }
        self.notice = None;
        if pane != self.active { self.other_pane(); }
        let area = self.areas[pane];
        let one_more = self.modifiers & MOD_CTRL != 0;
        let file = self.file_mut();
        if file.hex.is_some() { file.press(x - area.x, y - area.y, false); (self.from, self.dragging) = (None, true); return Outcome::Redraw; }
        let at = file.shown_at(x - area.x, y - area.y, tab);
        let place = file.place_at(x - area.x, y - area.y, tab);
        let room = if one_more { file.add(Spot::at(at)) } else { file.go(at); true };
        if !room { self.most(); }
        self.from = one_more.then_some(place);
        self.dragging = true;
        Outcome::Redraw
    }

    // What a key does among the bytes; none of what it does everywhere.
    fn byte_key(&mut self, key: Key, page: isize) -> Option<Outcome> {
        let (shift, ctrl, insert) = (key.shift(), key.ctrl(), self.insert);
        let file = self.file_mut();
        let letters = file.hex?.letters;
        let to = match key.code() {
            Code::Backspace if key.alt() => return None,
            Code::Up | Code::Down if ctrl => return Some(self.command(2, 5)),
            Code::PageUp | Code::PageDown if ctrl => return None,
            Code::Left => if ctrl { Move::Eight(false) } else { Move::Left },
            Code::Right => if ctrl { Move::Eight(true) } else { Move::Right },
            Code::Up => Move::Rows(-1),
            Code::Down => Move::Rows(1),
            Code::PageUp => Move::Rows(-page),
            Code::PageDown => Move::Rows(page),
            Code::Home | Code::End if ctrl => { let at = if key.code() == Code::Home { 0 } else { file.buffer.len() }; file.move_to(at, shift); return Some(Outcome::Redraw); }
            Code::Home => Move::Home,
            Code::End => Move::End,
            Code::Tab => { if let Some(hex) = &mut file.hex { hex.letters = !letters; } file.begin_byte(); return Some(Outcome::Redraw); }
            Code::Backspace | Code::Delete => {
                let back = key.code() == Code::Backspace;
                let done = if back && !insert && file.selection().is_none() { file.back_byte(false) } else { self.changed(0, |file| if back { file.back_byte(insert) } else { file.delete_byte() }) };
                self.told(done);
                return Some(Outcome::Redraw);
            }
            Code::Enter => return Some(Outcome::Ignored),
            Code::Char if !ctrl => {
                let c = key.text()?;
                let done = if letters {
                    let charset = self.file().buffer.form().charset;
                    let Some((typed, len)) = charset.coder().bytes(c) else { self.say(false, format!("There is no “{}” in {}", c, charset.name())); return Some(Outcome::Redraw) };
                    self.changed(len, |file| file.put_bytes(&typed[..len], insert, true))
                }
                           else if let Some(digit) = digit(c) { self.changed(1, |file| file.type_digit(digit, insert)) }
                           else { self.say(false, String::from("The digits here are 0-9 and A-F: Tab goes to the characters")); return Some(Outcome::Redraw) };
                self.told(done);
                return Some(Outcome::Redraw);
            }
            _ => return None,
        };
        if let Move::Rows(rows) = to {
            if rows.abs() == page && page > 1 { if let Some(hex) = &mut file.hex { hex.page(rows); } }
        }
        file.step(to, shift);
        Some(Outcome::Redraw)
    }

    pub fn key(&mut self, key: Key) -> Outcome {
        if self.playing() { return self.interrupted(key); }
        self.take_down(key);
        self.press(key, true)
    }
    // Does what a key does, of the user's or of a macro; `looks`: after a look at the memory.
    pub(crate) fn press(&mut self, key: Key, looks: bool) -> Outcome {
        if self.dialog.is_some() { return self.dialog_key(key); }
        if self.menu.open {
            // F10 quits from the menu too, as its File menu says ("Quit  F10", issue u013).
            if key.code() == Code::F(10) && !key.shift() && !key.ctrl() && !key.alt() { self.menu.open = false; return self.quit(); }
            if let MenuAction::Chosen(menu, item) = self.menu.key(key) { return self.command(menu, item); }
            return Outcome::Redraw;
        }
        self.notice = None;
        // The user's own keys come first.
        match self.settings.keys.does(key).cloned() {
            Some(Does::Command((menu, item))) => return self.command(menu, item),
            Some(Does::Macro(name)) => { self.play_named(&name); return Outcome::Redraw; }
            Some(Does::Nothing) => return Outcome::Redraw,
            None => {}
        }
        let (shift, ctrl, alt) = (key.shift(), key.ctrl(), key.alt());
        // What the last keys added may be too much to keep everything undoable.
        if looks { self.spare(0); }
        let page = self.areas[self.active].h.max(2) as isize - 1;
        if self.file().hex.is_some() { if let Some(outcome) = self.byte_key(key, page) { return outcome; } }
        let (tab, overwrite) = (self.settings.tab, self.overwrite);
        let file = &mut self.files[self.panes[self.active]];
        // Shift with the arrows goes on with a block of columns.
        let block = shift && !ctrl && !alt && file.block().is_some();
        let mut changed = Ok(());
        match key.code() {
            Code::Up | Code::Down if block || (ctrl && shift) => { self.stretch(if key.code() == Code::Up { -1 } else { 1 }, 0, None); return Outcome::Redraw; }
            Code::PageUp | Code::PageDown if block => { self.stretch(if key.code() == Code::PageUp { -page } else { page }, 0, None); return Outcome::Redraw; }
            Code::Left | Code::Right if block => { self.stretch(0, if key.code() == Code::Left { -1 } else { 1 }, None); return Outcome::Redraw; }
            Code::Home | Code::End if block => { self.stretch(0, 0, Some(key.code() == Code::End)); return Outcome::Redraw; }
            Code::Left if ctrl => file.each(&mut |file| { let at = file.word_left(); file.move_to(at, shift); }),
            Code::Right if ctrl => file.each(&mut |file| { let at = file.word_right(); file.move_to(at, shift); }),
            Code::Left => file.each(&mut |file| { let at = match file.selection() { Some((start, _)) if !shift => start, _ => file.left(file.cursor) }; file.move_to(at, shift); }),
            Code::Right => file.each(&mut |file| { let at = match file.selection() { Some((_, end)) if !shift => end, _ => file.right(file.cursor) }; file.move_to(at, shift); }),
            Code::Up if ctrl => return self.command(2, 5),
            Code::Down if ctrl => return self.command(2, 6),
            Code::Up => file.each(&mut |file| file.vertical(-1, shift, tab)),
            Code::Down => file.each(&mut |file| file.vertical(1, shift, tab)),
            Code::PageUp if ctrl => return self.command(4, 3),
            Code::PageDown if ctrl => return self.command(4, 2),
            Code::PageUp => { file.each(&mut |file| file.vertical(-page, shift, tab)); file.scroll(-page, tab); }
            Code::PageDown => { file.each(&mut |file| file.vertical(page, shift, tab)); file.scroll(page, tab); }
            Code::Home if ctrl => file.each(&mut |file| file.move_to(0, shift)),
            Code::End if ctrl => file.each(&mut |file| { let len = file.buffer.len(); file.move_to(len, shift); }),
            Code::Home => file.each(&mut |file| { let at = file.home(); file.move_to(at, shift); }),
            Code::End => file.each(&mut |file| { let at = file.buffer.line_end(file.line()); file.move_to(at, shift); }),
            Code::Enter => changed = file.newline(),
            Code::Backspace if alt => changed = file.undo(false),
            Code::Backspace => changed = file.backspace(),
            Code::Delete => changed = file.delete(),
            // Selected lines get deeper; within a line a tab takes the selection's place.
            Code::Tab if shift => return self.command(2, 1),
            Code::Tab if file.over_lines() => return self.command(2, 0),
            Code::Tab => changed = file.tab(overwrite, tab),
            Code::Insert => return self.command(6, 1),
            Code::Esc if file.several() => file.alone(),
            Code::Esc if file.anchor.is_some() => file.anchor = None,
            Code::Esc | Code::F(10) => return self.quit(),
            Code::F(1) if shift => return self.command(3, 10),
            Code::F(1) => self.dialog = Some(Dialog::Help),
            Code::F(2) => return self.command(0, if shift { 2 } else { 1 }),
            Code::F(3) => return if shift { self.command(3, 5) } else if alt { self.command(3, 6) } else { self.command(0, 0) },
            Code::F(4) => return if shift { self.command(4, 4) } else { self.command(0, 4) },
            Code::F(5) => return self.command(4, 0),
            Code::F(6) => return self.command(4, 1),
            Code::F(7) => return self.command(3, if ctrl { 3 } else if alt { 2 } else { shift as usize }),
            Code::F(8) => return if alt { self.command(3, 4) } else if ctrl { self.command(3, 8) } else if shift { self.command(3, 9) } else { self.close() },
            Code::F(9) => { self.menu.open = true; self.menu.menu = 0; self.menu.item = 0; }
            Code::Char if ctrl => match key.char().map(|c| c.to_ascii_lowercase()) {
                Some('c') => return self.copied(false),
                Some('x') => return self.copied(true),
                Some('v') => return self.pasted(),
                Some('a') => return self.command(1, 5),
                Some('u') => return self.command(1, 0),
                Some('y') => return self.command(1, 1),
                // A terminal sends Ctrl+/ as Ctrl+_, and Ctrl+J as Enter.
                Some('/' | '_') => return self.command(2, 2),
                Some('d') => return self.command(2, 3),
                Some('k') => return self.command(2, 4),
                Some('j') => return self.command(2, 7),
                Some(']') => return self.command(3, 7),
                Some('n') => return self.command(1, 8),
                Some('l') => return self.command(1, 10),
                Some('r') => return self.command(5, 0),
                Some('e') => return self.command(5, 1),
                _ => return Outcome::Ignored,
            },
            Code::Char => match key.text() { Some(c) => { let mut b = [0u8; 4]; changed = file.type_text(c.encode_utf8(&mut b), overwrite); } None => return Outcome::Ignored },
            _ => return Outcome::Ignored,
        }
        // Once more without what could be undone, if that is where the memory is.
        if changed == Err(Refused::NoMemory) && self.file().buffer.history() > 0 && self.file_mut().buffer.forget() {
            let outcome = self.press(key, looks);
            if self.notice.is_none() { let name = String::from(self.file().name()); self.forgotten(&name); }
            return outcome;
        }
        self.told(changed);
        Outcome::Redraw
    }

    // The open files' names in row 1, as many as fit with the active one among them.
    fn draw_tabs(&mut self, grid: &mut Grid, theme: &Theme) {
        self.tabs.clear();
        if self.files.len() < 2 { return; }
        grid.fill(Rect::new(0, 1, grid.cols, 1), ' ', theme.dim);
        let names: Vec<String> = self.files.iter().map(|file| format!(" {}{} ", file.name(), if file.buffer.modified() { "*" } else { "" })).collect();
        let width = |name: &String| name.chars().count() + 1;
        let own = self.panes[self.active];
        // From the first file that lets the active one be seen whole.
        let mut first = own;
        let mut room = grid.cols.saturating_sub(width(&names[own]));
        while first > 0 && width(&names[first - 1]) <= room { first -= 1; room -= width(&names[first]); }
        let mut x = 0;
        for (index, name) in names.iter().enumerate().skip(first) {
            if x >= grid.cols { break; }
            let used = grid.text(x, 1, name, if index == own { theme.selected } else { theme.panel });
            self.tabs.push((index, x, x + used));
            x += used + 1;
        }
    }

    // The status line of row 0: the active file's name, the place in it and its state.
    fn draw_status(&self, grid: &mut Grid, theme: &Theme) {
        let (w, file) = (grid.cols, self.file());
        grid.fill(Rect::new(0, 0, w, 1), ' ', theme.status);
        // What stands out in the status line for as long as it is so.
        let mark = if self.recording() { "KEYS TAKEN DOWN" } else if file.read_only { "READ-ONLY" } else { match file.watched.told { Some(Some(_)) => "CHANGED ON DISK", Some(None) => "NOT ON DISK", None => "" } };
        let read_only = if mark.is_empty() { String::new() } else { format!("{}  ", mark) };
        let tabs = format!("  TAB {}", self.settings.tab);
        let state = if file.hex.is_some() { format!("{}{}  of {} bytes{}  {}  HEX", read_only, file.byte_text(), file.buffer.len(), if file.buffer.modified() { "  *" } else { "" }, if self.insert { "INS" } else { "OVR" }) } else { format!("{}{}Ln {} Col {}{}{}{}{}  {} {}", read_only, if file.several() { format!("{} cursors  ", file.more.len() + 1) } else { String::new() }, file.line() + 1, file.column_of(file.cursor, self.settings.tab) + 1, if file.buffer.modified() { "  *" } else { "" },
                            if self.overwrite { "  OVR" } else { "  INS" }, if self.settings.tab != 4 { &tabs } else { "" }, file.syntax.filter(|_| self.settings.colours).map_or(String::new(), |l| format!("  {}", l.name)),
                            file.buffer.form().short(), if file.buffer.crlf() { "CRLF" } else { "LF" }) };
        let state_width = state.chars().count() + 1;
        grid.text_right(w, 0, &format!("{} ", state), theme.status);
        if state_width <= w { grid.text_padded(w - state_width, 0, mark, mark.len(), theme.error); }
        grid.text_max(1, 0, file.whole_name(), w.saturating_sub(state_width + 2), theme.status);
    }

    /// Draws the editor; returns the cursor position for the terminal.
    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
        let theme = if self.settings.dark { &DARK } else { theme };
        let (w, h) = (grid.cols, grid.rows);
        self.size = (w, h);
        grid.clear(theme.panel);
        self.draw_tabs(grid, theme);
        let y = 1 + (self.files.len() > 1) as usize;
        let whole = Rect::new(0, y, w, h.saturating_sub(y + 1));
        // Each of two panes has a line of its own above its text.
        let (first, second) = (whole.w.saturating_sub(1).div_ceil(2), whole.h.div_ceil(2));
        let panes = match self.split {
            Split::None => [whole; 2],
            Split::Beside => [Rect::new(0, y, first, whole.h), Rect::new(first + 1, y, whole.w.saturating_sub(first + 1), whole.h)],
            Split::Below => [Rect::new(0, y, w, second), Rect::new(0, y + second, w, whole.h - second)],
        };
        let mut cursor = (0, y);
        let shared = self.shared();
        for by in 0..if self.split == Split::None { 1 } else { 2 } {
            let (pane, active) = (self.active ^ by, by == 0);
            let mut area = panes[pane];
            let file = &mut self.files[self.panes[pane]];
            if shared && !active { file.turn(); }
            if self.split != Split::None {
                let style = if active { theme.status } else { theme.dim };
                grid.fill(Rect::new(area.x, area.y, area.w, area.h.min(1)), '─', style);
                grid.text_max(area.x + 1, area.y, &format!(" {} {}{} ", if file.hex.is_some() { format!("0x{:X}", file.cursor) } else { format!("{}:{}", file.line() + 1, file.column_of(file.cursor, self.settings.tab) + 1) }, file.name(), if file.buffer.modified() { "*" } else { "" }), area.w.saturating_sub(2), style);
                area = Rect::new(area.x, area.y + 1, area.w, area.h.saturating_sub(1));
            }
            self.areas[pane] = area;
            let at = file.draw(grid, area, &self.settings, self.checker.speller.as_ref().filter(|_| self.settings.spelling), active, theme);
            if active { cursor = at; }
            if shared && !active { file.turn(); }
        }
        if self.split == Split::Beside { for row in 0..whole.h { grid.put(first, y + row, '│', theme.dim); } }
        self.draw_status(grid, theme);
        self.draw_keys(grid, h - 1, theme);
        // A notice covers the key bar until the next key, unless a modifier is held to see what the keys do.
        // A text that is no longer known says so as long as it is there.
        let lost = self.file().buffer.lost();
        if lost { grid.text_padded(0, h - 1, Refused::Lost.text(), w, theme.error); }
        else if let Some(notice) = self.notice.as_ref().filter(|_| self.modifiers == 0) { grid.text_padded(0, h - 1, notice, w, if self.done { theme.ok } else { theme.error }); }
        if self.menu.open { self.menu.draw_as(grid, 0, theme, &|menu, item| self.setter.says(menu, item)); }
        self.draw_dialog(grid, theme).unwrap_or(if self.menu.open { None } else { Some(cursor) })
    }

    // What F1 to F10 do with the modifiers held, the user's own keys among them.
    fn draw_keys(&self, grid: &mut Grid, y: usize, theme: &Theme) {
        let mut labels = *KEYS.labels(self.modifiers);
        let held = self.modifiers & (MOD_CTRL | MOD_ALT | MOD_SHIFT);
        for (chord, does) in self.settings.keys.iter() {
            let Some(n) = chord.function().filter(|&n| n <= 10 && chord.mods == held) else { continue };
            labels[n - 1] = match does { Does::Command((menu, item)) => commands::parts(ITEMS[*menu][*item]).0.split(':').next().unwrap_or(""), Does::Macro(name) => name, Does::Nothing => "" };
        }
        fkey_bar(grid, y, &labels, theme);
    }

    // The dialog, if one is open, and where the cursor is in it.
    fn draw_dialog(&mut self, grid: &mut Grid, theme: &Theme) -> Option<Option<(usize, usize)>> {
        let (path, bytes, own) = (self.file().path.clone(), self.file().hex.is_some(), self.file().buffer.form());
        let lacks = if let Some(Dialog::Lacking(lacking, ..)) = &self.dialog { self.file().buffer.line_of(lacking.at) + 1 } else { 0 };
        let rows = |of: usize| of.clamp(1, grid.rows.saturating_sub(8).max(1));
        self.foot = Buttons::default();
        let all: Vec<_> = if matches!(self.dialog, Some(Dialog::Keys(..))) { self.key_rows().iter().map(|does| { let (menu, label, key, other) = self.key_row(does); (menu, String::from(label), key, other) }).collect() } else { Vec::new() };
        Some(match self.dialog.as_mut()? {
            Dialog::Help => { self.foot = message(grid, "edit — keys", &HELP, &["OK"], 0, theme); None }
            Dialog::Find(finder) => { let (cursor, foot) = finder.draw(grid, theme); self.foot = foot; cursor }
            Dialog::Ask(asking) => {
                let y = grid.rows - 1;
                grid.fill(Rect::new(0, y, grid.cols, 1), ' ', theme.status);
                let x = 1 + grid.text(1, y, "Replace this?", theme.status) + 1;
                self.foot = Buttons::draw(grid, x, y, &ANSWERS, Some(asking.button), theme.status, theme.menu_selected);
                None
            }
            Dialog::Goto(line) => { let (cursor, foot) = if bytes { input_dialog(grid, "Go to offset", "In hex; +10, -10 from here; 50%:", line, 40, theme) } else { input_dialog(grid, "Go to line", "Line number:", line, 40, theme) }; self.foot = foot; Some(cursor) }
            Dialog::Times(line) => { let (cursor, foot) = input_dialog(grid, "Play the macro", "How many times:", line, 40, theme); self.foot = foot; Some(cursor) }
            Dialog::Name(line) => { let (cursor, foot) = input_dialog(grid, "Keep the macro", "Its name:", line, 50, theme); self.foot = foot; Some(cursor) }
            Dialog::Outline(outline) => {
                let height = rows(outline.all.len());
                let count = outline.shown.len();
                let title = if count == outline.all.len() && !outline.more { format!("Functions and headings: {}", count) } else { format!("Functions and headings: {} of {}{}", count, outline.all.len(), if outline.more { ", and more" } else { "" }) };
                let inner = dialog(grid, &title, 100, height + 5, theme);
                let column = outline.typed.draw(grid, inner.x + 1, inner.y, inner.w.saturating_sub(2), theme.input);
                self.rows = Rect::new(inner.x, inner.y + 1, inner.w, inner.h.saturating_sub(3).min(height));
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom().saturating_sub(1), inner.w.saturating_sub(2), &["Enter: go there", "Esc: close", "Letters: only those with them"], theme.dialog);
                outline.list.scroll(count, self.rows.h);
                for row in 0..self.rows.h {
                    let index = outline.list.top + row;
                    let text = outline.shown.get(index).map_or(String::new(), |&one| { let one = &outline.all[one]; format!(" {:>6}  {:indent$}{}", one.line + 1, "", one.text, indent = 2 * one.level.min(20)) });
                    grid.text_padded(inner.x, self.rows.y + row, &text, inner.w, if index == outline.list.selected && count > 0 { theme.selected } else { theme.dialog });
                }
                Some((column, inner.y))
            }
            Dialog::Spelling(asked) => {
                let height = rows(asked.meant.len());
                let inner = dialog(grid, "Not in the dictionaries", 76, height + 8, theme);
                let mut x = inner.x + 1;
                for (part, style) in asked.around.iter().zip([theme.dialog, theme.error, theme.dialog]) { x += grid.text_max(x, inner.y, part, inner.right().saturating_sub(x), style); }
                let column = asked.line.draw(grid, inner.x + 1, inner.y + 2, inner.w.saturating_sub(2), theme.input);
                self.rows = Rect::new(inner.x, inner.y + 4, inner.w, inner.h.saturating_sub(6).min(height));
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom().saturating_sub(1), inner.w.saturating_sub(2), &["Enter: change it", "F7: skip", "F8: skip all", "F2: my word", "Esc: close"], theme.dialog);
                asked.list.scroll(asked.meant.len(), self.rows.h);
                for row in 0..self.rows.h {
                    let index = asked.list.top + row;
                    let text = asked.meant.get(index).map_or(String::from(if asked.meant.is_empty() { " Nothing like it is known: write it above" } else { "" }), |one| format!(" {}", one));
                    grid.text_padded(inner.x, self.rows.y + row, &text, inner.w, if index == asked.list.selected && !asked.meant.is_empty() { theme.selected } else { theme.dialog });
                }
                Some((column, inner.y + 2))
            }
            Dialog::Macros(list) => {
                let macros = &self.settings.macros;
                let height = rows(macros.len());
                let inner = dialog(grid, "Macros", 72, height + 4, theme);
                self.rows = Rect::new(inner.x, inner.y, inner.w, inner.h.saturating_sub(2).min(height));
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom().saturating_sub(1), inner.w.saturating_sub(2), &["Enter: play it", "Del: drop it", "Esc: close"], theme.dialog);
                list.scroll(macros.len(), self.rows.h);
                for (row, (index, one)) in macros.iter().enumerate().skip(list.top).take(self.rows.h).enumerate() {
                    grid.text_padded(inner.x, inner.y + row, &format!(" {:<16} {}", one.name, macros::written(&one.keys)), inner.w, if index == list.selected { theme.selected } else { theme.dialog });
                }
                None
            }
            Dialog::SaveAs(line, _) => { let (cursor, foot) = input_dialog(grid, "Save as", "File (ram:..., data/...):", line, 60, theme); self.foot = foot; Some(cursor) }
            Dialog::Unsaved(selected, _) => {
                let question = format!("Save {}?", if path.is_empty() { "it" } else { &path });
                self.foot = message(grid, "edit", &["The text has changed.", &question], &["Save", "Don't save", "Cancel"], *selected, theme);
                None
            }
            Dialog::Kept(offer, selected) => {
                let head = &offer.head;
                let what = format!("{}: {} bytes, {}", if path.is_empty() { "A new text" } else { &path }, head.len, when(head.at));
                let state = if !offer.whole() { "The file has been changed since: it cannot be put together." } else if offer.changed { "The file has been changed since." } else { "It was not saved." };
                let buttons: &[&str] = if offer.whole() { &["Restore", "Later", "Throw away"] } else { &["Later", "Throw away"] };
                self.foot = message(grid, "A text of last time", &[&what, state], buttons, *selected, theme);
                None
            }
            Dialog::Sure(question, path, _, _, selected) => {
                let [first, second] = question.text(path);
                self.foot = message(grid, "edit", &[&first, &second], question.buttons(), *selected, theme);
                None
            }
            Dialog::Encoding(list, sample) => {
                let inner = dialog(grid, "Encoding", 72, charset::ALL.len() + 4, theme);
                self.rows = Rect::new(inner.x, inner.y, inner.w, inner.h.saturating_sub(2).min(charset::ALL.len()));
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom().saturating_sub(1), inner.w.saturating_sub(2), &["Enter: read it so", "F2: save it so", "F3: BOM on / off", "Esc: close"], theme.dialog);
                list.scroll(charset::ALL.len(), self.rows.h);
                for (row, (index, &one)) in charset::ALL.iter().enumerate().skip(list.top).take(self.rows.h).enumerate() {
                    let mark = if one != own.charset { "  " } else if own.mark { "*+" } else { "* " };
                    grid.text_padded(inner.x, inner.y + row, &format!(" {} {:<12}  {}", mark, one.name(), preview(sample, one)), inner.w, if index == list.selected { theme.selected } else { theme.dialog });
                }
                None
            }
            Dialog::Lacking(lacking, _, _, selected) => {
                let what = if lacking.ch == '\u{FFFD}' { String::from("a byte that is no character") } else { format!("“{}” (U+{:04X})", lacking.ch, lacking.ch as u32) };
                let more = if lacking.count > 1 { format!(", and {} more", lacking.count - 1) } else { String::new() };
                self.foot = message(grid, "edit", &[&format!("Line {} has {}{}.", lacks, what, more), &format!("There is no such thing in {}.", own.charset.name())], &["Save as UTF-8", "Go there", "Cancel"], *selected, theme);
                None
            }
            Dialog::NotSaved(offers, list) => {
                let height = rows(offers.len());
                let inner = dialog(grid, "Texts not saved", 72, height + 4, theme);
                self.rows = Rect::new(inner.x, inner.y, inner.w, inner.h.saturating_sub(2).min(height));
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom().saturating_sub(1), inner.w.saturating_sub(2), &["Enter: open it", "Esc: close"], theme.dialog);
                list.scroll(offers.len(), self.rows.h);
                for (row, (index, offer)) in offers.iter().enumerate().skip(list.top).take(self.rows.h).enumerate() {
                    let text = format!(" {}  {}", when(offer.head.at), if offer.head.path.is_empty() { "(new)" } else { &offer.head.path });
                    grid.text_padded(inner.x, inner.y + row, &text, inner.w, if index == list.selected { theme.selected } else { theme.dialog });
                }
                None
            }
            Dialog::Versions(versions, list) => {
                let height = rows(versions.len());
                let inner = dialog(grid, "Earlier versions", 64, height + 4, theme);
                self.rows = Rect::new(inner.x, inner.y, inner.w, inner.h.saturating_sub(2).min(height));
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom().saturating_sub(1), inner.w.saturating_sub(2), &["Enter: put it back", "F3: beside", "Del: drop it", "Esc: close"], theme.dialog);
                list.scroll(versions.len(), self.rows.h);
                for (row, (index, version)) in versions.iter().enumerate().skip(list.top).take(self.rows.h).enumerate() {
                    grid.text_padded(inner.x, inner.y + row, &format!(" {}", version.told()), inner.w, if index == list.selected { theme.selected } else { theme.dialog });
                }
                None
            }
            Dialog::Places(places, list) => {
                let height = rows(places.len());
                let inner = dialog(grid, "Files of last time", 76, height + 4, theme);
                self.rows = Rect::new(inner.x, inner.y, inner.w, inner.h.saturating_sub(2).min(height));
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom().saturating_sub(1), inner.w.saturating_sub(2), &["Enter: open it", "F4: all with *", "Del: forget it", "Esc: close"], theme.dialog);
                list.scroll(places.len(), self.rows.h);
                let run = last_run(places);
                for (row, (index, place)) in places.iter().enumerate().skip(list.top).take(self.rows.h).enumerate() {
                    // Those that cannot be opened from here are dim.
                    let style = if index == list.selected { theme.selected } else if within(&self.root, &place.path) { theme.dialog } else { Style { fg: theme.dim.fg, ..theme.dialog } };
                    grid.text_padded(inner.x, inner.y + row, &format!(" {} {}", if place.run == run { '*' } else { ' ' }, place.told()), inner.w, style);
                }
                None
            }
            Dialog::Settings(row) => {
                let inner = dialog(grid, "Settings", 66, ROWS.len() + 4, theme);
                self.rows = Rect::new(inner.x, inner.y, inner.w, inner.h.saturating_sub(2).min(ROWS.len()));
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom().saturating_sub(1), inner.w.saturating_sub(2), &["Esc: close", "←/→ or a press: another value"], theme.dialog);
                for (index, (_, label, _)) in ROWS.iter().enumerate().take(self.rows.h) {
                    let style = if index == *row { theme.selected } else { theme.dialog };
                    grid.text_padded(inner.x, inner.y + index, &format!(" {}", label), inner.w, style);
                    grid.text_right(inner.right(), inner.y + index, &format!("{} ", self.settings.shown(index)), style);
                }
                None
            }
            Dialog::Keys(list, waiting) => {
                let all = &all;
                let height = rows(all.len());
                let inner = dialog(grid, "Keys", 72, height + 4, theme);
                self.rows = Rect::new(inner.x, inner.y, inner.w, inner.h.saturating_sub(2).min(height));
                let words: &[&str] = if *waiting { &["Press the key for it, or Esc"] } else { &["Enter: another key", "Del: its own again", "Esc: close"] };
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom().saturating_sub(1), inner.w.saturating_sub(2), words, theme.dialog);
                list.scroll(all.len(), self.rows.h);
                for (row, (index, (menu, label, key, other))) in all.iter().enumerate().skip(list.top).take(self.rows.h).enumerate() {
                    let style = if index == list.selected { theme.selected } else { theme.dialog };
                    grid.text_padded(inner.x, inner.y + row, &format!(" {:<8}{}", menu, label), inner.w, style);
                    let key = if *waiting && index == list.selected { String::from("? ") } else { format!("{}{}", key, if *other { " *" } else { "  " }) };
                    grid.text_right(inner.right(), inner.y + row, &key, style);
                }
                None
            }
            Dialog::Files(list) => {
                let height = rows(self.files.len());
                let inner = dialog(grid, "Open files", 64, height + 4, theme);
                self.rows = Rect::new(inner.x, inner.y, inner.w, inner.h.saturating_sub(2).min(height));
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom().saturating_sub(1), inner.w.saturating_sub(2), &["Enter: show it", "Esc: close"], theme.dialog);
                list.scroll(self.files.len(), self.rows.h);
                for (row, (index, file)) in self.files.iter().enumerate().skip(list.top).take(self.rows.h).enumerate() {
                    let text = format!(" {} {}", if file.buffer.modified() { '*' } else { ' ' }, file.whole_name());
                    grid.text_padded(inner.x, inner.y + row, &text, inner.w, if index == list.selected { theme.selected } else { theme.dialog });
                }
                None
            }
            Dialog::Found => {
                let across = self.across.as_mut()?;
                let height = rows(grid.rows);
                let inner = dialog(grid, &format!("Found: {}", across.query.text), grid.cols.saturating_sub(4).min(160), height + 4, theme);
                let width = inner.w.saturating_sub(2);
                let told = if across.state == State::Running { format!("{}. Searching {}", across.told(), across.at()) } else { across.told() };
                grid.text_max(inner.x + 1, inner.y, &told, width, theme.dialog);
                self.rows = Rect::new(inner.x, inner.y + 1, inner.w, inner.h.saturating_sub(2));
                across.list.scroll(across.places.len(), self.rows.h);
                // The paths from the directory searched.
                let skip = if across.root.is_empty() || across.root.ends_with(':') { across.root.len() } else { across.root.len() + 1 };
                for (row, (index, place)) in across.places.iter().enumerate().skip(across.list.top).take(self.rows.h).enumerate() {
                    let (y, chosen) = (self.rows.y + row, index == across.list.selected);
                    let style = if chosen { theme.selected } else { theme.dialog };
                    let path = &across.paths[place.file];
                    grid.text_padded(inner.x, y, &format!(" {}:{}: ", path.get(skip..).unwrap_or(path), place.line + 1), inner.w, style);
                    let start = 1 + path.get(skip..).unwrap_or(path).chars().count() + 1 + (place.line + 1).ilog10() as usize + 1 + 2;
                    for (at, c) in place.text.chars().enumerate().take_while(|(at, _)| start + at < inner.w) {
                        grid.put(inner.x + start + at, y, c, if !chosen && at >= place.found.0 && at < place.found.1 { theme.dialog_frame } else { style });
                    }
                }
                let words = if across.state == State::Running { ["Enter: go there", "Esc: stop", "Alt+F3: later"] } else { ["Enter: go there", "Shift+F3: search again", "Esc: close"] };
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom().saturating_sub(1), width, &words, theme.dialog);
                None
            }
            Dialog::Choose(chooser) => Some(chooser.draw(grid, rows(grid.rows), "No files here: a name makes one", theme)),
        })
    }

    /// One line of state for the log after each key (tests follow it).
    pub fn status(&self) -> String {
        let dialog = match self.dialog { None => "NONE", Some(Dialog::Find(ref finder)) => match finder.purpose { Purpose::Find => "FIND", Purpose::Replace => "REPLACE", Purpose::Across => "ACROSS" }, Some(Dialog::Found) => "FOUND", Some(Dialog::Ask(_)) => "ASK", Some(Dialog::Goto(_)) => "GOTO", Some(Dialog::SaveAs(..)) => "SAVEAS",
                                         Some(Dialog::Unsaved(..)) => "UNSAVED", Some(Dialog::Help) => "HELP", Some(Dialog::Settings(_)) => "SETTINGS", Some(Dialog::Keys(_, false)) => "KEYS", Some(Dialog::Keys(_, true)) => "NEWKEY", Some(Dialog::Times(_)) => "TIMES", Some(Dialog::Name(_)) => "NAME", Some(Dialog::Macros(_)) => "MACROS", Some(Dialog::Outline(_)) => "OUTLINE", Some(Dialog::Spelling(_)) => "SPELLING", Some(Dialog::Files(_)) => "FILES", Some(Dialog::Choose(_)) => "OPEN", Some(Dialog::Kept(..)) => "KEPT", Some(Dialog::NotSaved(..)) => "NOTSAVED", Some(Dialog::Places(..)) => "PLACES", Some(Dialog::Versions(..)) => "VERSIONS",
                                         Some(Dialog::Sure(Question::Changed, ..)) => "CHANGED", Some(Dialog::Encoding(..)) => "ENCODING", Some(Dialog::Lacking(..)) => "LACKING", Some(Dialog::Sure(Question::Exists, ..)) => "EXISTS", Some(Dialog::Sure(Question::Loses, ..)) => "LOSES" };
        let file = self.file();
        let (place, lines) = match file.hex {
            Some(hex) => (format!("HEX={:X} SIDE={}{}", file.cursor, if hex.letters { "CHARS" } else { "DIGITS" }, if file.half() { " HALF=1" } else { "" }), String::new()),
            None => (format!("LINE={} COL={}", file.line() + 1, file.column_of(file.cursor, self.settings.tab) + 1), format!(" LINES={}", file.buffer.line_count())),
        };
        let mut status = format!("{} BYTES={}{} MODIFIED={} DIALOG={} MENU={}", place, file.buffer.len(), lines, file.buffer.modified() as u8, dialog, self.menu.open as u8);
        if let Some(Dialog::Outline(outline)) = &self.dialog { status += &format!(" PLACE={}/{}", (outline.list.selected + 1).min(outline.shown.len()), outline.shown.len()); }
        if let Some(Dialog::Spelling(asked)) = &self.dialog { status += &format!(" WORD={} PLACE={}/{}", asked.around[1], (asked.list.selected + 1).min(asked.meant.len()), asked.meant.len()); }
        if let (Some(Dialog::Found), Some(across)) = (&self.dialog, &self.across) { status += &format!(" PLACE={}/{} SEARCHED={} STATE={}", (across.list.selected + 1).min(across.places.len()), across.places.len(), across.searched, match across.state { State::Running => "RUNNING", State::Done => "DONE", State::Stopped => "STOPPED", State::Full => "FULL" }); }
        if self.recording() { status += " MACRO=RECORDING"; } else if self.playing() { status += " MACRO=PLAYING"; }
        if self.settings.wrap && file.hex.is_none() { status += " WRAP=1"; }
        if file.buffer.form() != PLAIN { let form = file.buffer.form(); status += &format!(" CHARSET={}{}", form.charset.name().replace(' ', ""), if form.mark { "+MARK" } else { "" }); }
        if file.several() { status += &format!(" CURSORS={}", file.more.len() + 1); }
        if file.buffer.windowed() { status += if file.buffer.lost() { " BY=WINDOW LOST=1" } else { " BY=WINDOW" }; }
        if let Some(told) = file.watched.told { status += if told.is_some() { " DISK=CHANGED" } else { " DISK=GONE" }; }
        if self.files.len() > 1 { status += &format!(" FILE={}/{}", self.panes[self.active] + 1, self.files.len()); }
        if self.split != Split::None { status += &format!(" PANE={} {}", self.active + 1, if self.split == Split::Beside { "BESIDE" } else { "BELOW" }); }
        status
    }

    /// Style of `Style` for the tests.
    pub fn style_at(grid: &Grid, x: usize, y: usize) -> Style { grid.get(x, y).style }
}
