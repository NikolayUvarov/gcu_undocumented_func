//! The editor: its open files in one pane or two, keys (docs/tools §4.2), dialogs and drawing. It does no I/O: files and
//! directories are asked of the program with an `Outcome`, which reports back with `saved`, `open`, `listed` or `refused`.
use crate::abi::{KEY_DOWN, KEY_F1, KEY_UP, POINTER_LEFT};
use crate::buffer::Refused;
use crate::document::{join, parent, same, Changed, Document};
use crate::across::{Across, Files, State};
use crate::find::{self, Asking, Finder, Purpose, Query, Told, ANSWERS};
use crate::keys::{self, Code, Key};
use crate::regex::{Regex, Replacement};
use crate::tui::widgets::{dialog, fkey_at, fkey_bar, input_dialog, message, Edit, InputLine, KeyBars, ListState, MenuAction, MenuBar};
use crate::tui::{Grid, Rect, Style, Theme};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The most memory the open files may take together, their tables of lines counted.
pub const TOGETHER: usize = 32 << 20;
/// The most memory the files may take with what can be undone in them; past it the longest history is given up.
const HISTORY: usize = 64 << 20;
/// How many searches the dialog remembers.
const EARLIER: usize = 20;

/// What a key asks of the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome { Redraw, Ignored, Quit,
    /// The text of the active file, to be written under this name.
    Save(String),
    /// This file read and given to `open`, or the names in this directory given to `listed`.
    Open(String), List(String),
    /// With the system clipboard (000-APP-0032): the text copied, for the program to give it; the editor kept it too.
    Copy(Vec<u8>),
    /// With the system clipboard: the program pastes its text with `paste_text`, or the editor's own with `paste`.
    Paste }

/// What follows once a changed file was saved or given up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then { Stay, Close, Quit }

pub enum Dialog { Find(Finder), Ask(Asking), Goto(InputLine), SaveAs(InputLine, Then), Unsaved(usize, Then), Help, Files(ListState), Choose(Chooser), /** The lines a search across files found. */ Found }

/// A name in a directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry { pub name: String, pub dir: bool }

/// The names of a directory to choose a file from, those that hold what was typed.
pub struct Chooser { dir: String, line: InputLine, entries: Vec<Entry>, list: ListState }

impl Chooser {
    // The rows offered: names that begin with what was typed, then those that hold it; and what was typed as a new name.
    fn offered(&self) -> (Vec<&Entry>, Option<&str>) {
        let typed = self.line.as_str().trim();
        let lower = typed.to_lowercase();
        if typed.contains(['/', ':']) { return (Vec::new(), Some(typed)); }
        let mut found: Vec<(bool, &Entry)> = self.entries.iter().filter_map(|entry| entry.name.to_lowercase().find(&lower).map(|at| (at > 0, entry))).filter(|(_, entry)| typed.is_empty() || entry.name != "..").collect();
        // The very name first, then one the volume takes for it.
        let named = |entry: &Entry| same(&join(&self.dir, &entry.name), &join(&self.dir, typed));
        found.sort_by_key(|&(inside, entry)| (entry.name != typed, !named(entry), inside));
        let new = !typed.is_empty() && !found.first().is_some_and(|(_, entry)| named(entry));
        (found.into_iter().map(|(_, entry)| entry).collect(), new.then_some(typed))
    }
}

/// How the panes lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split { None, Beside, Below }

const TITLES: [&str; 5] = ["File", "Edit", "Search", "View", "Options"];
const FILE_ITEMS: [&str; 6] = ["Open  F3", "Save  F2", "Save as  Shift+F2", "Open files  F4", "Close  F8", "Quit  F10"];
const EDIT_ITEMS: [&str; 6] = ["Undo  Ctrl+U", "Redo  Ctrl+Y", "Cut  Ctrl+X", "Copy  Ctrl+C", "Paste  Ctrl+V", "Select all  Ctrl+A"];
const SEARCH_ITEMS: [&str; 7] = ["Find  F7", "Find next  Shift+F7", "Find previous  Alt+F7", "Replace  Ctrl+F7", "Go to line  Alt+F8", "Find in files  Shift+F3", "Lines found in files  Alt+F3"];
const VIEW_ITEMS: [&str; 4] = ["Two panes: beside, below, one  F5", "Other pane  F6", "Next file  Ctrl+PgDn", "Previous file  Ctrl+PgUp"];
const OPTION_ITEMS: [&str; 3] = ["Tab width 4 / 8", "Insert / overwrite  Ins", "Syntax colours on / off"];
const ITEMS: [&[&str]; 5] = [&FILE_ITEMS, &EDIT_ITEMS, &SEARCH_ITEMS, &VIEW_ITEMS, &OPTION_ITEMS];
const KEYS: KeyBars<'static> = KeyBars { plain: ["Help", "Save", "Open", "Files", "Split", "Pane", "Search", "Close", "Menu", "Quit"], shift: ["", "Save as", "In files", "", "", "", "Next", "", "", ""],
                                         ctrl: ["", "", "", "", "", "", "Replace", "", "", ""], alt: ["", "", "Found", "", "", "", "Previous", "Go to", "", ""] };
const HELP: [&str; 13] = [
    "Arrows, Home/End, PgUp/PgDn; Ctrl+Home/End: text; Ctrl+←/→: words",
    "Shift + movement selects; Ctrl+A: all; Ctrl+C/X/V: copy, cut, paste",
    "Ctrl+U or Alt+Backspace: undo; Ctrl+Y: redo; Ins: overwrite",
    "F3: open another file; F4: the open files; Ctrl+PgDn/PgUp: next, previous",
    "F5: two panes beside each other, one below the other, one; F6: other pane",
    "F2: save; Shift+F2: save as; F8: close the file; F10 or Esc: quit",
    "F7: find; Shift+F7: next; Alt+F7: previous; Ctrl+F7: replace",
    "In both: regular expressions, whole words, capitals; Alt+F8: go to line",
    "Shift+F3: find in the files of a directory; Alt+F3: the lines found",
    "F9: menu (Options: tab width, overwrite, syntax colours); F1: these keys",
    "Files are opened from the first one's directory and those in it.",
    "Line endings (LF or CRLF) and invalid UTF-8 are kept as they are.",
    "Saving writes its own name.tmp (name.tmp1, ... if taken), then renames it.",
];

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
    pub tab: usize,
    clipboard: Vec<u8>,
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
    going: Option<(String, usize)>,
    /// Asked now and then in a long search: whether the user gave it up.
    pub stop: fn() -> bool,
    // The screen last drawn; where a dialog's list is on it; the tabs, each from a column to one before another.
    size: (usize, usize),
    rows: Rect,
    buttons_at: [usize; ANSWERS.len() + 1], // the columns the answers begin at when a replacement asks
    tabs: Vec<(usize, usize, usize)>,
    /// The modifiers held (MOD_*, `mind::input::modifiers`): the key bar shows what the keys do with them.
    pub modifiers: u8,
    buttons: u8, // the mouse buttons held at the last pointer event
    dragging: bool, // the button went down in the text: moving selects
    /// Whether a language's colours are shown.
    pub colours: bool,
    // What follows the save asked for.
    then: Then,
}

impl Editor {
    /// A read-only file says so at once (and READ-ONLY stays in the status line).
    pub fn new(text: Vec<u8>, path: &str, read_only: bool) -> Self {
        Self { files: alloc::vec![Document::new(text, path, read_only)], panes: [0; 2], active: 0, split: Split::None, areas: [Rect::new(0, 1, 80, 20); 2], root: String::from(parent(path)), overwrite: false, tab: 4,
               clipboard: Vec::new(), system: false, menu: MenuBar::new(&TITLES, &ITEMS), dialog: None, notice: read_only.then(|| String::from(Refused::ReadOnly.text())), done: false, earlier: Vec::new(), with: String::new(), across: None, names: String::new(), within: None, going: None, stop: || false,
               size: (80, 22), rows: Rect::default(), buttons_at: [0; ANSWERS.len() + 1], tabs: Vec::new(), modifiers: 0, buttons: 0, dragging: false, colours: true, then: Then::Stay }
    }

    /// The file the keys go to.
    pub fn file(&self) -> &Document { &self.files[self.panes[self.active]] }
    pub fn file_mut(&mut self) -> &mut Document { &mut self.files[self.panes[self.active]] }
    pub fn files(&self) -> &[Document] { &self.files }

    fn say(&mut self, done: bool, text: String) { (self.notice, self.done) = (Some(text), done); }
    // What a change could not do is said.
    fn told(&mut self, changed: Changed) { if let Err(why) = changed { self.say(false, String::from(why.text())); } }

    // Room for `more` bytes in the files' memory: the longest histories are given up for it, and that is said.
    fn spare(&mut self, more: usize) -> bool {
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
    fn changed<T>(&mut self, more: usize, mut change: impl FnMut(&mut Document) -> Result<T, Refused>) -> Result<T, Refused> {
        self.file().writable()?;
        if !self.spare(more) { return Err(Refused::NoMemory); }
        match change(self.file_mut()) {
            Err(Refused::NoMemory) if self.file_mut().buffer.forget() => {
                let name = String::from(self.file().name());
                self.forgotten(&name);
                change(self.file_mut())
            }
            result => result,
        }
    }

    // Whether both panes show one file: it keeps the other pane's place then.
    fn shared(&self) -> bool { self.split != Split::None && self.panes[0] == self.panes[1] }

    // The active pane shows the file `index`.
    fn show(&mut self, index: usize) {
        if self.panes[self.active] == index { return; }
        // The other pane goes on alone with the file both showed.
        if self.shared() { let file = self.file_mut(); file.turn(); file.share(false); }
        self.panes[self.active] = index;
        if self.shared() { self.file_mut().share(true); }
    }

    fn other_pane(&mut self) {
        if self.split == Split::None { return self.step(1); }
        if self.shared() { self.file_mut().turn(); }
        self.active ^= 1;
    }

    fn set_split(&mut self, split: Split) {
        if self.shared() && split == Split::None { self.file_mut().share(false); }
        let before = core::mem::replace(&mut self.split, split);
        if before == Split::None && split != Split::None { self.panes[self.active ^ 1] = self.panes[self.active]; self.file_mut().share(true); }
    }

    // The next open file (1), or the one before.
    fn step(&mut self, by: isize) { let count = self.files.len() as isize; self.show((self.panes[self.active] as isize + by).rem_euclid(count) as usize); }

    /// The file `path` read by the program, opened beside those open, or shown if it is one of them.
    pub fn open(&mut self, text: Vec<u8>, path: &str, read_only: bool) {
        self.opened(text, path, read_only);
        self.arrive();
    }
    fn opened(&mut self, text: Vec<u8>, path: &str, read_only: bool) {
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
            self.files[at] = file;
            if self.shared() { self.file_mut().share(true); }
        } else { self.files.push(file); self.show(self.files.len() - 1); }
        if read_only { self.told(Err(Refused::ReadOnly)); } else if new { self.say(true, format!("{}: a new or empty file", path)); }
    }
    // Shows `path` if it is open.
    fn shown(&mut self, path: &str) -> bool {
        let index = self.files.iter().position(|file| !file.path.is_empty() && same(&file.path, path));
        if let Some(index) = index { self.show(index); }
        index.is_some()
    }

    /// The program could not do what was asked.
    pub fn refused(&mut self, why: String) { self.going = None; self.say(false, why); }

    /// The names in the directory `dir`, asked for with `Outcome::List`.
    pub fn listed(&mut self, dir: &str, mut entries: Vec<Entry>) {
        entries.sort_by_key(|entry| (!entry.dir, entry.name.to_lowercase()));
        if !same(dir, &self.root) && !dir.is_empty() && !dir.ends_with(':') { entries.insert(0, Entry { name: String::from(".."), dir: true }); }
        self.dialog = Some(Dialog::Choose(Chooser { dir: String::from(dir), line: InputLine::new(), entries, list: ListState::default() }));
    }

    /// The active file was saved (or not) as `path`.
    pub fn saved(&mut self, path: &str, result: Result<usize, String>) -> Outcome {
        let then = core::mem::replace(&mut self.then, Then::Stay);
        match result {
            Ok(bytes) => {
                let file = self.file_mut();
                file.buffer.mark_saved(); file.read_only = false; file.renamed(path);
                self.say(true, format!("Saved {} bytes", bytes));
                match then { Then::Stay => Outcome::Redraw, Then::Close => self.close(), Then::Quit => self.quit() }
            }
            Err(error) => { self.stay(); self.say(false, format!("Not saved: {}", error)); Outcome::Redraw }
        }
    }

    // Leaving was put off: no change is given up.
    fn stay(&mut self) { for file in &mut self.files { file.given_up = false; } }

    fn save(&mut self, then: Then) -> Outcome {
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
        self.files.remove(index);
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

    /// The editor's own copy pasted: without the system clipboard, or where it did not answer.
    pub fn paste(&mut self) {
        let text = core::mem::take(&mut self.clipboard);
        let pasted = self.changed(text.len(), |file| file.paste(&text));
        self.clipboard = text;
        self.told(pasted);
    }

    /// `text` from the system clipboard pasted, and kept as the editor's own copy (000-APP-0032).
    pub fn paste_text(&mut self, text: &[u8]) {
        let pasted = self.changed(text.len(), |file| file.paste(text));
        if pasted.is_ok() && !text.is_empty() { self.clipboard = text.to_vec(); }
        self.told(pasted);
    }

    // Copy, cut and paste, through the system clipboard where the program holds it.
    fn copied(&mut self, cut: bool) -> Outcome {
        let file = self.file_mut();
        let Some((start, end)) = file.selection() else { return Outcome::Redraw };
        let text = file.buffer.bytes(start, end);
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

    // The dialog that asks what to find, or also what to put there; a selection of several lines is what it offers to stay in.
    fn asks(&mut self, purpose: Purpose) {
        let file = self.file();
        let selection = file.selection().map(|(start, end)| file.buffer.line_of(start) != file.buffer.line_of(end));
        self.dialog = Some(Dialog::Find(Finder::new(purpose, self.earlier.last(), &self.with, selection)));
    }

    // Selects the next match of the last search, or the one before.
    fn find(&mut self, back: bool) {
        let Some(query) = self.earlier.last().cloned() else { return self.asks(Purpose::Find) };
        let Ok(regex) = query.compile() else { return self.asks(Purpose::Find) };
        let file = self.file();
        let from = file.selection().unwrap_or((file.cursor, file.cursor));
        let Some(text) = file.buffer.copied() else { return self.told(Err(Refused::NoMemory)) };
        let mut stop = self.stop;
        match find::find(&regex, &text, from, back, &mut stop) {
            Ok(Some(((start, end), round))) => {
                self.file_mut().select(start, end);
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
        self.dialog = Some(Dialog::Find(Finder::across(self.earlier.last(), &self.names, if within.is_empty() { "/" } else { within })));
    }

    /// Whether a search across files goes on: while its list is shown.
    pub fn busy(&self) -> bool { matches!(self.dialog, Some(Dialog::Found)) && self.across.as_ref().is_some_and(|across| across.state == State::Running) }
    /// A part of that search: a directory listed, or a part of a file read.
    pub fn work(&mut self, disk: &mut dyn Files) {
        let mut stop = self.stop;
        if let Some(across) = self.across.as_mut().filter(|_| matches!(self.dialog, Some(Dialog::Found))) { across.step(disk, &self.files, &mut stop); }
    }

    // The chosen line of the list is gone to, its file opened if it is not.
    fn go(&mut self) -> Outcome {
        let Some(across) = &self.across else { return Outcome::Redraw };
        let Some(place) = across.places.get(across.list.selected) else { self.dialog = Some(Dialog::Found); return Outcome::Redraw };
        let path = across.paths[place.file].clone();
        self.going = Some((path.clone(), place.line));
        if self.shown(&path) { self.arrive(); Outcome::Redraw } else { Outcome::Open(path) }
    }
    // In the file gone to: what was found in the line, or the line itself where the file has changed since.
    fn arrive(&mut self) {
        let (Some((path, line)), Some(across)) = (self.going.take(), &self.across) else { return };
        let file = &mut self.files[self.panes[self.active]];
        if !same(&file.path, &path) { return; }
        let at = file.buffer.line_start(line.min(file.buffer.line_count() - 1));
        file.move_to(at, false);
        let (Some(text), mut stop) = (file.buffer.copied(), self.stop) else { return };
        if let Ok(Some((start, end))) = crate::regex::Search::new(&across.regex).find(&text, at, &mut stop) { if file.buffer.line_of(start) == line { file.select(start, end); } }
    }

    fn replace_all(&mut self, regex: &Regex, with: &Replacement, from: usize, rest: usize, before: usize) {
        let mut stop = self.stop;
        let more = self.file().buffer.len();
        match self.changed(more, |file| file.replace_all(regex, with, from, rest, &mut stop)) {
            Ok(count) => { let also = self.notice.take().map_or(String::new(), |lost| format!(". {}", lost)); self.say(true, format!("Replaced {}{}", before + count, also)); }
            Err(why) => self.told(Err(why)),
        }
    }

    // Shows the next place of a replacement that asks, from `from` on; `first` allows an empty match right there.
    fn ask(&mut self, asking: Asking, from: usize, first: bool) {
        let Some(text) = self.file().buffer.copied() else { return self.told(Err(Refused::NoMemory)) };
        let (mut search, mut stop) = (crate::regex::Search::new(&asking.regex), self.stop);
        let found = if first { search.find(&text, from, &mut stop) } else { search.after(&text, from, &mut stop) };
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

    fn command(&mut self, menu: usize, item: usize) -> Outcome {
        let set = |text: &str| { let mut line = InputLine::new(); line.set(text); line };
        match (menu, item) {
            // Beside the file shown, or where files may be opened.
            (0, 0) => return Outcome::List(String::from(if self.file().path.is_empty() { &self.root } else { parent(&self.file().path) })),
            (0, 1) => return self.save(Then::Stay),
            (0, 2) => self.dialog = Some(Dialog::SaveAs(set(&self.file().path), Then::Stay)),
            (0, 3) => self.dialog = Some(Dialog::Files(ListState { selected: self.panes[self.active], top: 0 })),
            (0, 4) => return self.close(),
            (0, _) => return self.quit(),
            (1, 0 | 1) => { let undone = self.file_mut().undo(item == 1); self.told(undone); }
            (1, 2) => return self.copied(true),
            (1, 3) => return self.copied(false),
            (1, 4) => return self.pasted(),
            (1, _) => { let file = self.file_mut(); let end = file.buffer.len(); file.select(0, end); }
            (2, 0) => self.asks(Purpose::Find),
            (2, 1) => self.find(false),
            (2, 2) => self.find(true),
            (2, 3) => self.asks(Purpose::Replace),
            (2, 4) => self.dialog = Some(Dialog::Goto(InputLine::new())),
            (2, 6) if self.across.is_some() => self.dialog = Some(Dialog::Found),
            (2, _) => self.asks_across(),
            (3, 0) => self.set_split(match self.split { Split::None => Split::Beside, Split::Beside => Split::Below, Split::Below => Split::None }),
            (3, 1) => self.other_pane(),
            (3, 2) => self.step(1),
            (3, _) => self.step(-1),
            (_, 0) => self.tab = if self.tab == 4 { 8 } else { 4 },
            (_, 1) => self.overwrite = !self.overwrite,
            _ => self.colours = !self.colours,
        }
        Outcome::Redraw
    }

    // The row of the chooser's list that was taken: a directory is listed, a file opened.
    fn chosen(&mut self, chooser: &Chooser) -> Outcome {
        let (entries, new) = chooser.offered();
        let path = match (entries.get(chooser.list.selected), new) {
            (Some(entry), _) if entry.name == ".." => return Outcome::List(String::from(parent(&chooser.dir))),
            (Some(entry), _) if entry.dir => return Outcome::List(join(&chooser.dir, &entry.name)),
            (Some(entry), _) => join(&chooser.dir, &entry.name),
            (None, Some(typed)) if typed.trim_end_matches('/') == ".." && !same(&chooser.dir, &self.root) => return Outcome::List(String::from(parent(&chooser.dir))),
            // From the top directory, a path of its own, or one from the directory shown.
            (None, Some(typed)) if typed.starts_with('/') => join(&self.root, typed.trim_start_matches('/')),
            (None, Some(typed)) => if typed.contains(':') || (!self.root.is_empty() && typed.get(..self.root.len() + 1).is_some_and(|head| same(head, &join(&self.root, "")))) { String::from(typed) } else { join(&chooser.dir, typed) },
            (None, None) => return Outcome::Redraw,
        };
        if path.ends_with('/') { return Outcome::List(String::from(path.trim_end_matches('/'))); }
        if self.shown(&path) { Outcome::Redraw } else { Outcome::Open(path) }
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
                Edit::Submit => {
                    match line.as_str().trim().parse::<usize>() {
                        Ok(n) if n >= 1 => { let file = self.file_mut(); let at = file.buffer.line_start(n - 1); file.move_to(at, false); }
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
            Dialog::Choose(chooser) => {
                let (entries, new) = chooser.offered();
                let len = entries.len() + new.is_some() as usize;
                match key.code() {
                    Code::Esc | Code::F(3 | 10) => false,
                    Code::Enter => return self.chosen(chooser),
                    Code::Up | Code::Down | Code::PageUp | Code::PageDown => { chooser.list.key(key, len, height); true }
                    _ => { if chooser.line.key(key) == Edit::Changed { chooser.list = ListState::default(); } true }
                }
            }
        };
        if keep && self.dialog.is_none() { self.dialog = Some(dialog); }
        Outcome::Redraw
    }

    // The mouse in a dialog with a list: a press takes a row, the wheel moves along it. The others take keys only.
    fn dialog_pointer(&mut self, x: usize, y: usize, pressed: bool, wheel: i32) -> Outcome {
        let (files, rows) = (self.files.len(), self.rows);
        let (list, len) = match &mut self.dialog {
            Some(Dialog::Files(list)) => (list, files),
            Some(Dialog::Find(finder)) => return if pressed && finder.press(y) { Outcome::Redraw } else { Outcome::Ignored },
            Some(Dialog::Ask(_)) => {
                let answer = (0..ANSWERS.len()).find(|&i| x >= self.buttons_at[i] && x < self.buttons_at[i + 1]).filter(|_| pressed && y + 1 == self.size.1);
                let Some(answer) = answer else { return Outcome::Ignored };
                if let Some(Dialog::Ask(asking)) = self.dialog.take() { self.answer(asking, answer); }
                return Outcome::Redraw;
            }
            Some(Dialog::Found) => match &mut self.across { Some(across) => { let len = across.places.len(); (&mut across.list, len) } None => return Outcome::Ignored },
            Some(Dialog::Choose(chooser)) => { let len = { let (entries, new) = chooser.offered(); entries.len() + new.is_some() as usize }; (&mut chooser.list, len) }
            _ => return Outcome::Ignored,
        };
        if wheel != 0 && len > 0 {
            let to = (list.selected as i64 + 3 * wheel as i64).clamp(0, len as i64 - 1) as usize;
            list.select(to, len, rows.h);
            return Outcome::Redraw;
        }
        let row = list.top + y.saturating_sub(rows.y);
        if !pressed || !rows.contains(x, y) || row >= len { return Outcome::Ignored; }
        list.selected = row;
        match self.dialog.take() {
            Some(Dialog::Choose(chooser)) => self.chosen(&chooser),
            Some(Dialog::Found) => self.go(),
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
        self.dragging &= held && !pressed;
        if self.dialog.is_some() { return self.dialog_pointer(x, y, pressed, wheel); }
        if self.menu.open {
            let before = (self.menu.menu, self.menu.item);
            return match self.menu.pointer(x, y, 0, pressed) {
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
        let tab = self.tab;
        if self.dragging {
            // Past the pane's edge as far as its nearest cell.
            let area = self.areas[self.active];
            let (x, y) = (x.clamp(area.x, area.right().max(area.x + 1) - 1) - area.x, y.clamp(area.y, area.bottom().max(area.y + 1) - 1) - area.y);
            let file = self.file_mut();
            let at = file.shown_at(x, y, tab);
            if at == file.cursor { return Outcome::Ignored; }
            file.move_to(at, true);
            return Outcome::Redraw;
        }
        let panes = if self.split == Split::None { 1 } else { 2 };
        let Some(pane) = (0..panes).map(|by| self.active ^ by).find(|&pane| self.areas[pane].contains(x, y)) else { return Outcome::Ignored };
        if wheel != 0 {
            // The pane under the mouse moves; the keys stay with theirs.
            let Some(key) = Key::from_event(keys::event(if wheel < 0 { KEY_UP } else { KEY_DOWN }, 0, 0)) else { return Outcome::Ignored };
            let away = pane != self.active;
            if away { self.other_pane(); }
            for _ in 0..3 * wheel.unsigned_abs() { self.key(key); }
            if away { self.other_pane(); }
            return Outcome::Redraw;
        }
        if !pressed { return Outcome::Ignored; }
        self.notice = None;
        if pane != self.active { self.other_pane(); }
        let area = self.areas[pane];
        let file = self.file_mut();
        let at = file.shown_at(x - area.x, y - area.y, tab);
        file.move_to(at, false);
        self.dragging = true;
        Outcome::Redraw
    }

    pub fn key(&mut self, key: Key) -> Outcome {
        if self.dialog.is_some() { return self.dialog_key(key); }
        if self.menu.open {
            // F10 quits from the menu too, as its File menu says ("Quit  F10", issue u013).
            if key.code() == Code::F(10) && !key.shift() && !key.ctrl() && !key.alt() { self.menu.open = false; return self.quit(); }
            if let MenuAction::Chosen(menu, item) = self.menu.key(key) { return self.command(menu, item); }
            return Outcome::Redraw;
        }
        self.notice = None;
        let (shift, ctrl, alt) = (key.shift(), key.ctrl(), key.alt());
        // What the last keys added may be too much to keep everything undoable.
        self.spare(0);
        let page = self.areas[self.active].h.max(2) as isize - 1;
        let (tab, overwrite) = (self.tab, self.overwrite);
        let file = &mut self.files[self.panes[self.active]];
        let mut changed = Ok(());
        match key.code() {
            Code::Left if ctrl => { let at = file.word_left(); file.move_to(at, shift); }
            Code::Right if ctrl => { let at = file.word_right(); file.move_to(at, shift); }
            Code::Left => { let at = match file.selection() { Some((start, _)) if !shift => start, _ => file.left(file.cursor) }; file.move_to(at, shift); }
            Code::Right => { let at = match file.selection() { Some((_, end)) if !shift => end, _ => file.right(file.cursor) }; file.move_to(at, shift); }
            Code::Up => file.vertical(-1, shift, tab),
            Code::Down => file.vertical(1, shift, tab),
            Code::PageUp if ctrl => return self.command(3, 3),
            Code::PageDown if ctrl => return self.command(3, 2),
            Code::PageUp => { file.vertical(-page, shift, tab); file.top = file.top.saturating_sub(page as usize); }
            Code::PageDown => { file.vertical(page, shift, tab); file.top += page as usize; }
            Code::Home if ctrl => file.move_to(0, shift),
            Code::End if ctrl => { let len = file.buffer.len(); file.move_to(len, shift); }
            Code::Home => { let at = file.home(); file.move_to(at, shift); }
            Code::End => { let at = file.buffer.line_end(file.line()); file.move_to(at, shift); }
            Code::Enter => changed = file.newline(),
            Code::Backspace if alt => changed = file.undo(false),
            Code::Backspace => changed = file.backspace(),
            Code::Delete => changed = file.delete(),
            Code::Tab => changed = file.type_text("\t", overwrite),
            Code::Insert => self.overwrite = !self.overwrite,
            Code::Esc if file.anchor.is_some() => file.anchor = None,
            Code::Esc | Code::F(10) => return self.quit(),
            Code::F(1) => self.dialog = Some(Dialog::Help),
            Code::F(2) => return self.command(0, if shift { 2 } else { 1 }),
            Code::F(3) => return if shift { self.command(2, 5) } else if alt { self.command(2, 6) } else { self.command(0, 0) },
            Code::F(4) => return self.command(0, 3),
            Code::F(5) => return self.command(3, 0),
            Code::F(6) => return self.command(3, 1),
            Code::F(7) => return self.command(2, if ctrl { 3 } else if alt { 2 } else { shift as usize }),
            Code::F(8) => return if alt { self.command(2, 4) } else { self.close() },
            Code::F(9) => { self.menu.open = true; self.menu.menu = 0; self.menu.item = 0; }
            Code::Char if ctrl => match key.char().map(|c| c.to_ascii_lowercase()) {
                Some('c') => return self.copied(false),
                Some('x') => return self.copied(true),
                Some('v') => return self.pasted(),
                Some('a') => return self.command(1, 5),
                Some('u') => return self.command(1, 0),
                Some('y') => return self.command(1, 1),
                _ => return Outcome::Ignored,
            },
            Code::Char => match key.text() { Some(c) => { let mut b = [0u8; 4]; changed = file.type_text(c.encode_utf8(&mut b), overwrite); } None => return Outcome::Ignored },
            _ => return Outcome::Ignored,
        }
        // Once more without what could be undone, if that is where the memory is.
        if changed == Err(Refused::NoMemory) && self.file().buffer.history() > 0 && self.file_mut().buffer.forget() {
            let outcome = self.key(key);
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
        let state = format!("{}Ln {} Col {}{}{}{}{}  UTF-8 {}", if file.read_only { "READ-ONLY  " } else { "" }, file.line() + 1, file.column_of(file.cursor, self.tab) + 1, if file.buffer.modified() { "  *" } else { "" },
                            if self.overwrite { "  OVR" } else { "  INS" }, if self.tab == 8 { "  TAB 8" } else { "" }, file.syntax.filter(|_| self.colours).map_or(String::new(), |l| format!("  {}", l.name)),
                            if file.buffer.crlf() { "CRLF" } else { "LF" });
        let state_width = state.chars().count() + 1;
        grid.text_right(w, 0, &format!("{} ", state), theme.status);
        // READ-ONLY stands out in the status line for as long as the file is open.
        if file.read_only && state_width <= w { grid.text_padded(w - state_width, 0, "READ-ONLY", 9, theme.error); }
        grid.text_max(1, 0, if file.path.is_empty() { "(new)" } else { &file.path }, w.saturating_sub(state_width + 2), theme.status);
    }

    /// Draws the editor; returns the cursor position for the terminal.
    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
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
                grid.text_max(area.x + 1, area.y, &format!(" {}:{} {}{} ", file.line() + 1, file.column_of(file.cursor, self.tab) + 1, file.name(), if file.buffer.modified() { "*" } else { "" }), area.w.saturating_sub(2), style);
                area = Rect::new(area.x, area.y + 1, area.w, area.h.saturating_sub(1));
            }
            self.areas[pane] = area;
            let at = file.draw(grid, area, self.tab, self.colours, theme);
            if active { cursor = at; }
            if shared && !active { file.turn(); }
        }
        if self.split == Split::Beside { for row in 0..whole.h { grid.put(first, y + row, '│', theme.dim); } }
        self.draw_status(grid, theme);
        fkey_bar(grid, h - 1, KEYS.labels(self.modifiers), theme);
        // A notice covers the key bar until the next key, unless a modifier is held to see what the keys do.
        if let Some(notice) = self.notice.as_ref().filter(|_| self.modifiers == 0) { grid.text_padded(0, h - 1, notice, w, if self.done { theme.ok } else { theme.error }); }
        if self.menu.open { self.menu.draw(grid, 0, theme); }
        self.draw_dialog(grid, theme).unwrap_or(if self.menu.open { None } else { Some(cursor) })
    }

    // The dialog, if one is open, and where the cursor is in it.
    fn draw_dialog(&mut self, grid: &mut Grid, theme: &Theme) -> Option<Option<(usize, usize)>> {
        let path = self.file().path.clone();
        let rows = |of: usize| of.clamp(1, grid.rows.saturating_sub(8).max(1));
        Some(match self.dialog.as_mut()? {
            Dialog::Help => { message(grid, "edit — keys", &HELP, &["OK"], 0, theme); None }
            Dialog::Find(finder) => finder.draw(grid, theme),
            Dialog::Ask(asking) => {
                let y = grid.rows - 1;
                grid.fill(Rect::new(0, y, grid.cols, 1), ' ', theme.status);
                let mut x = 1 + grid.text(1, y, "Replace this?", theme.status) + 1;
                for (index, name) in ANSWERS.iter().enumerate() {
                    self.buttons_at[index] = x;
                    x += grid.text(x, y, &format!("[ {} ]", name), if index == asking.button { theme.menu_selected } else { theme.status }) + 1;
                }
                self.buttons_at[ANSWERS.len()] = x;
                None
            }
            Dialog::Goto(line) => Some(input_dialog(grid, "Go to line", "Line number:", line, 40, theme)),
            Dialog::SaveAs(line, _) => Some(input_dialog(grid, "Save as", "File (ram:..., data/...):", line, 60, theme)),
            Dialog::Unsaved(selected, _) => {
                let question = format!("Save {}?", if path.is_empty() { "it" } else { &path });
                message(grid, "edit", &["The text has changed.", &question], &["Save", "Don't save", "Cancel"], *selected, theme);
                None
            }
            Dialog::Files(list) => {
                let height = rows(self.files.len());
                let inner = dialog(grid, "Open files", 64, height + 2, theme);
                self.rows = Rect::new(inner.x, inner.y, inner.w, inner.h.min(height));
                list.scroll(self.files.len(), self.rows.h);
                for (row, (index, file)) in self.files.iter().enumerate().skip(list.top).take(self.rows.h).enumerate() {
                    let text = format!(" {} {}", if file.buffer.modified() { '*' } else { ' ' }, if file.path.is_empty() { "(new)" } else { &file.path });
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
                let hint = if across.state == State::Running { "Enter: go there; Esc: stop; Alt+F3: later" } else { "Enter: go there; Shift+F3: search again; Esc: close" };
                grid.text_max(inner.x + 1, inner.bottom().saturating_sub(1), hint, width, theme.dialog);
                None
            }
            Dialog::Choose(chooser) => {
                let height = rows(grid.rows);
                let title = format!("Open: {}", if chooser.dir.is_empty() { "/" } else { &chooser.dir });
                let inner = dialog(grid, &title, 64, height + 4, theme);
                let column = chooser.line.draw(grid, inner.x + 1, inner.y, inner.w.saturating_sub(2), theme.input);
                self.rows = Rect::new(inner.x, inner.y + 2, inner.w, inner.h.saturating_sub(2));
                let (mut list, (entries, new)) = (chooser.list, chooser.offered());
                let len = entries.len() + new.is_some() as usize;
                list.scroll(len, self.rows.h);
                if len == 0 { grid.text_max(inner.x + 1, self.rows.y, "No files here: a name makes one", inner.w.saturating_sub(2), theme.dialog); }
                for index in list.top..len.min(list.top + self.rows.h) {
                    let text = match entries.get(index) { Some(entry) => format!(" {}{}", entry.name, if entry.dir { "/" } else { "" }), None => format!(" {}   (as typed)", new.unwrap_or("")) };
                    grid.text_padded(inner.x, self.rows.y + index - list.top, &text, inner.w, if index == list.selected { theme.selected } else { theme.dialog });
                }
                chooser.list = list;
                Some((column, inner.y))
            }
        })
    }

    /// One line of state for the log after each key (tests follow it).
    pub fn status(&self) -> String {
        let dialog = match self.dialog { None => "NONE", Some(Dialog::Find(ref finder)) => match finder.purpose { Purpose::Find => "FIND", Purpose::Replace => "REPLACE", Purpose::Across => "ACROSS" }, Some(Dialog::Found) => "FOUND", Some(Dialog::Ask(_)) => "ASK", Some(Dialog::Goto(_)) => "GOTO", Some(Dialog::SaveAs(..)) => "SAVEAS",
                                         Some(Dialog::Unsaved(..)) => "UNSAVED", Some(Dialog::Help) => "HELP", Some(Dialog::Files(_)) => "FILES", Some(Dialog::Choose(_)) => "OPEN" };
        let file = self.file();
        let mut status = format!("LINE={} COL={} BYTES={} LINES={} MODIFIED={} DIALOG={} MENU={}", file.line() + 1, file.column_of(file.cursor, self.tab) + 1, file.buffer.len(), file.buffer.line_count(),
                                 file.buffer.modified() as u8, dialog, self.menu.open as u8);
        if let (Some(Dialog::Found), Some(across)) = (&self.dialog, &self.across) { status += &format!(" PLACE={}/{} SEARCHED={} STATE={}", (across.list.selected + 1).min(across.places.len()), across.places.len(), across.searched, match across.state { State::Running => "RUNNING", State::Done => "DONE", State::Stopped => "STOPPED", State::Full => "FULL" }); }
        if self.files.len() > 1 { status += &format!(" FILE={}/{}", self.panes[self.active] + 1, self.files.len()); }
        if self.split != Split::None { status += &format!(" PANE={} {}", self.active + 1, if self.split == Split::Beside { "BESIDE" } else { "BELOW" }); }
        status
    }

    /// Style of `Style` for the tests.
    pub fn style_at(grid: &Grid, x: usize, y: usize) -> Style { grid.get(x, y).style }
}
