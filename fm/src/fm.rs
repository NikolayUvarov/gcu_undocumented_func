//! The file manager: two panels over the boot disk and the RAM disk, the built-in viewer and editor, quick view,
//! information, find, copy/move/mkdir/delete with progress, the menu and the key bar (docs/tools §4.1). The disk is
//! reached through `Disk` (vfs_server in the system, memory in tests).
use crate::panel::{VFS_ENTRY_ARCHIVE, VFS_ENTRY_HIDDEN, VFS_ENTRY_READ_ONLY, VFS_ENTRY_SYSTEM};
use crate::buffer::Buffer;
use crate::chooser::Entry as EditEntry;
use crate::editor::{Editor, Outcome as EditOutcome};
use crate::kept::{Kept, Own};
use crate::origin::Origin;
use crate::abi::{KEY_DOWN, KEY_ENTER, KEY_ESC, KEY_F1, KEY_UP, POINTER_LEFT, POINTER_RIGHT};
use crate::keys::{self, Code, Key};
use crate::panel::{self, display, inside, is_root, join, matches, parent, resolve, same_volume, Entry, Mode, Panel, Sort};
use crate::tui::viewer::{Action, Source, Viewer};
use crate::tui::widgets::{buttons_key, dialog, fkey_at, fkey_bar, input_dialog, message, progress, Buttons, Edit, InputLine, KeyBars, ListState, MenuAction, MenuBar};
use crate::tui::{Grid, Line, Rect, Theme};
use crate::watch::Stamp;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// Why a change failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure { Exists, NotEmpty, Denied, NoSpace, NotFound, Other(String) }

impl Failure {
    pub fn text(&self) -> String {
        match self {
            Failure::Exists => String::from("it already exists"),
            Failure::NotEmpty => String::from("the directory is not empty"),
            Failure::Denied => String::from("denied (only ram:, log: and data/ are writable)"),
            Failure::NoSpace => String::from("the disk is full"),
            Failure::NotFound => String::from("not found"),
            Failure::Other(text) => text.clone(),
        }
    }
}

/// A file being written; dropping it ends the write.
pub trait Sink {
    fn write(&mut self, data: &[u8]) -> Result<(), Failure>;
    /// The last write is done: the block store publishes the object here (300-APP-0038).
    fn finish(&mut self) -> Result<(), Failure> { Ok(()) }
}

/// A mounted volume as the information panel and the volume menu show it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VolumeInfo { pub label: String, pub fat_bits: u8, pub bytes: u64, pub free: u64 }

/// The file system as the file manager sees it. Paths name a volume first (`ram:docs`) or are on the boot disk.
pub trait Disk {
    /// Entries of a directory (`""`, `"ram:"`, `"log:"` and `"models:"` are the roots).
    fn list(&mut self, path: &str) -> Result<Vec<Entry>, String>;
    /// A file to read.
    fn open(&mut self, path: &str) -> Option<Box<dyn Source>>;
    /// A large file that is read while it is edited (257-APP-0309).
    fn window(&mut self, path: &str) -> Option<Box<dyn Origin>> { Some(Box::new(Still(self.open(path)?))) }
    /// How far long work is.
    fn tell(&mut self, _text: &str) {}
    /// Starts a program with arguments; says where it shows itself.
    fn run(&mut self, path: &str, args: &str) -> Result<Started, String>;
    /// Asks the shell to run a script in its window, on its authority, once the user agrees there (000-APP-0067): what
    /// it printed, or why it did not run.
    fn script(&mut self, path: &str) -> Result<String, String>;
    /// Asks the shell to start a portable package in its window, once the user agrees there (105000-APP-0370), or why not.
    fn package(&mut self, path: &str) -> Result<(), String>;
    /// A file to write: an existing one is emptied if `replace`, else `Failure::Exists`.
    fn create(&mut self, path: &str, replace: bool) -> Result<Box<dyn Sink>, Failure>;
    /// Makes a directory and missing parents (an existing one is fine).
    fn mkdir(&mut self, path: &str) -> Result<(), Failure>;
    /// Removes a file or an empty directory.
    fn remove(&mut self, path: &str) -> Result<(), Failure>;
    /// Renames or moves within a volume.
    fn rename(&mut self, from: &str, to: &str) -> Result<(), Failure>;
    /// The file may be changed in place.
    fn writable(&mut self, path: &str) -> bool;
    /// The volume of a path.
    fn volume(&mut self, path: &str) -> Option<VolumeInfo>;
    /// Writes what is cached for the volume of `path` to its medium; an error means it may not be there (175-APP-0036).
    fn flush(&mut self, path: &str) -> Result<(), Failure>;
    /// The store volumes `storefs` serves (311-APP-0135), each as `notes:`; none without its client.
    fn store_volumes(&mut self) -> Vec<String> { Vec::new() }
    /// How a file is on the disk (257-APP-0312), or none if that is not known.
    fn stamp(&mut self, _path: &str) -> Option<Stamp> { None }
    /// Whether fm holds the system clipboard (000-APP-0032); without it the editor keeps its own copy.
    fn clipboard(&mut self) -> bool { false }
    /// A text to the system clipboard: why not, when it did not take it.
    fn copy(&mut self, _text: &[u8]) -> Result<(), String> { Err(String::from("no clipboard")) }
    /// The system clipboard's text: why not, when it gave none.
    fn paste(&mut self) -> Result<Vec<u8>, String> { Err(String::from("no clipboard")) }
}

/// Where a program fm started shows itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A window of its own next to fm's (fm runs in a window of `wm`, issue 099).
    Window,
    /// A screen of its own, in front: fm handed it the focus and gets it back when the program ends (issue 160).
    Front,
    /// A screen of its own, in the background: fm was not in front to hand over the focus (Ctrl+Z, then FG in the shell).
    Screen,
    /// No screen: a console program, its output in its log.
    Console,
    /// A console program in a window of `console` (fm in a window, issue u004): `pid` is console's.
    InConsole,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Started { pub pid: u64, pub place: Place }

impl Started {
    /// What fm says after starting `name`.
    pub fn text(&self, name: &str) -> String {
        let pid = self.pid;
        match self.place {
            Place::Window => format!("Started {} (PID {}) in a window of its own", name, pid),
            Place::Front => format!("Started {} (PID {}): fm comes back when it ends", name, pid),
            Place::Screen => format!("Started {} as PID {} in the background: Ctrl+Z, then FG {} in the shell shows it", name, pid, pid),
            Place::Console => format!("Started {} as PID {}: a console program, LOGS {} in the shell shows what it printed", name, pid, pid),
            Place::InConsole => format!("Started {} in a console window (PID {})", name, pid),
        }
    }
}

// What the editor's search across files reads (257-APP-0287).
struct Searched<'a>(&'a mut dyn Disk);
impl crate::across::Files for Searched<'_> {
    fn list(&mut self, dir: &str) -> Result<Vec<EditEntry>, String> { Ok(self.0.list(dir)?.into_iter().map(|entry| EditEntry { name: entry.name, dir: entry.dir }).collect()) }
    fn open(&mut self, path: &str) -> Result<Box<dyn Source>, String> { self.0.open(path).ok_or_else(|| String::from("cannot be opened")) }
}

// How far the reading or writing of a large text is.
fn told(what: &str, path: &str, done: usize, all: usize) -> String { format!("{} {}: {} %   Esc stops it", what, display(path), done as u64 * 100 / all as u64) }

// A file that stays as it is while it is open.
pub(crate) struct Still(pub Box<dyn Source>);
impl Origin for Still {
    fn size(&self) -> u64 { self.0.size() }
    fn read(&mut self, offset: u64, out: &mut [u8]) -> usize {
        let mut done = 0;
        while done < out.len() { let got = self.0.read(offset + done as u64, &mut out[done..]); if got == 0 { break; } done += got; }
        done
    }
}

/// A boxed source as a `Source`.
pub struct Boxed(pub Box<dyn Source>);
impl Source for Boxed {
    fn size(&self) -> u64 { self.0.size() }
    fn read(&mut self, offset: u64, out: &mut [u8]) -> usize { self.0.read(offset, out) }
}

/// The first bytes of a file, for quick view.
struct Bytes<'a>(&'a [u8]);
impl Source for Bytes<'_> {
    fn size(&self) -> u64 { self.0.len() as u64 }
    fn read(&mut self, offset: u64, out: &mut [u8]) -> usize {
        let start = (offset as usize).min(self.0.len());
        let n = out.len().min(self.0.len() - start);
        out[..n].copy_from_slice(&self.0[start..start + n]);
        n
    }
}

const PREVIEW: usize = 8 * 1024;
const OUTPUT_MAX: usize = 200; // lines of the command line's output kept
const FIND_MAX: usize = 500;
/// Bytes copied per step of a job (the screen and the keys are served between steps).
pub const SLICE: usize = 64 * 1024;
// The boot disk and ram: always; log: and models: where they are mounted (211-APP-0013).
const VOLUMES: [(&str, &str); 5] = [("", "A: boot disk"), ("ram:", "ram: RAM disk"), ("log:", "log: boot logs"), ("models:", "models: speech models"), ("store:", "store: block store")];
// The store volumes the volume menu lists after them, at most (311-APP-0135): one page of the store's names.
const STORE_VOLUMES: usize = 16;

const MENU_TITLES: [&str; 5] = ["Left", "Files", "Commands", "Options", "Right"];
const PANEL_ITEMS: [&str; 11] = ["Brief", "Full", "Info", "Quick view", "Name", "Extension", "Time", "Size", "Reverse order", "Reread  Ctrl+R", "Volume  Alt+F1/F2"];
const FILES_ITEMS: [&str; 11] = ["View  F3", "Edit  F4", "New file  Shift+F4", "Copy  F5", "Move or rename  F6", "Make directory  F7", "Delete  F8",
                                 "Run or open  Enter", "Select group  +", "Unselect group  -", "Invert selection  *"];
const COMMAND_ITEMS: [&str; 2] = ["Find file  Alt+F7", "Swap panels  Ctrl+U"];
const OPTION_ITEMS: [&str; 1] = ["Hidden and system files  Ctrl+H"];
const MENU_ITEMS: [&[&str]; 5] = [&PANEL_ITEMS, &FILES_ITEMS, &COMMAND_ITEMS, &OPTION_ITEMS, &PANEL_ITEMS];
/// The boot disk's directory the user may write in (docs/profile/threat-model.md: the user's files client writes on
/// ram:, log: and in data/ of the boot disk).
pub const DATA: &str = "data";

/// `path` is on the boot disk outside data/, where nothing may be written (000-APP-0062).
pub fn outside_data(path: &str) -> bool {
    let (volume, rest) = panel::volume(path);
    volume.is_empty() && !inside(&rest.to_lowercase(), DATA)
}

/// Where F7 makes `typed` from a panel at `here` (000-APP-0062): a relative name typed on the boot disk outside data/
/// goes into data/, since nothing else there may be written; the second value says so.
pub fn mkdir_target(here: &str, typed: &str) -> (String, bool) {
    let path = resolve(here, typed);
    let relative = panel::volume(typed.trim()).0.is_empty() && !typed.trim().starts_with('/');
    if relative && outside_data(&path) { (resolve(DATA, typed), true) } else { (path, false) }
}

const KEYS: KeyBars<'static> = KeyBars { plain: ["Help", "", "View", "Edit", "Copy", "RenMov", "Mkdir", "Delete", "PullDn", "Quit"],
                                         shift: ["", "", "", "New", "", "", "", "", "", ""], ctrl: ["LPanel", "RPanel", "Name", "Ext", "Time", "Size", "", "", "", ""],
                                         alt: ["Left", "Right", "", "", "", "", "Find", "", "", ""] };

const HELP: [&str; 19] = [
    "Typing goes to the command line: Enter runs it — cd <dir>, edit or view <file>,",
    "  a program with arguments; Esc clears it; Alt+Enter adds the name under the cursor",
    "Ctrl+O — hide or show the panels; Ctrl+F1 / Ctrl+F2 — the left / right panel;",
    "  Ctrl+P — the other panel",
    "Tab — other panel; Enter — open a directory, run a program, play a sound, read a text",
    "Backspace — parent directory; ↑ ↓ PgUp PgDn Home End (← → in brief mode)",
    "F3 — view; F4 — edit (Shift+F4: a new file); F9 — menu; F10 or Esc — quit",
    "F5 — copy, F6 — move or rename, F7 — make a directory, F8 — delete:",
    "  the marked files or the one under the cursor; Esc stops an operation",
    "Ins — mark; + / - — mark or unmark by mask; * — invert",
    "Ctrl+F3 / F4 / F5 / F6 — sort by name / extension / time / size",
    "Ctrl+H — hidden files; Ctrl+R — reread; Ctrl+U — swap panels",
    "Ctrl+L — information, Ctrl+Q — quick view in the other panel",
    "Alt+F1 / Alt+F2 — volume of the left / right panel; Alt+F7 — find",
    "Mouse: click — cursor; double click — open; right click — mark;",
    "  wheel — move the cursor; a click on the key bar presses that key",
    "Programs started here open a window of their own under wm; on a screen they run in the",
    "background (FG <pid> in the shell). Only ram:, log: and data/ on the boot disk are writable.",
    "",
];

/// What a job does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op { Copy, Move, Delete }

impl Op {
    fn name(self) -> &'static str { match self { Op::Copy => "COPY", Op::Move => "MOVE", Op::Delete => "DELETE" } }
    fn title(self) -> &'static str { match self { Op::Copy => "Copying", Op::Move => "Moving", Op::Delete => "Deleting" } }
    fn done(self) -> &'static str { match self { Op::Copy => "Copied", Op::Move => "Moved", Op::Delete => "Deleted" } }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Step { MakeDir(String), Copy { from: String, to: String, size: u64 }, Remove(String), Rename { from: String, to: String }, Flush(String) }

impl Step {
    fn describe(&self) -> String {
        match self {
            Step::MakeDir(path) => format!("Make {}", display(path)),
            Step::Copy { from, to, .. } => format!("Copy {} to {}", display(from), display(to)),
            Step::Remove(path) => format!("Delete {}", display(path)),
            Step::Rename { from, to } => format!("Move {} to {}", display(from), display(to)),
            Step::Flush(path) => format!("Write {} to its disk", display(path)),
        }
    }
}

struct Copying { source: Box<dyn Source>, sink: Box<dyn Sink>, offset: u64, size: u64 }

/// A copy, move or delete in progress: steps planned up front, done a slice at a time.
pub struct Job {
    pub op: Op,
    steps: Vec<Step>,
    pub index: usize,
    copying: Option<Copying>,
    /// Bytes copied and to copy.
    pub done: u64,
    pub total: u64,
    pub files: usize,
    pub skipped: usize,
    pub errors: usize,
    replace: bool,
    /// A failed step waiting for Retry / Skip / Abort, and the selected button.
    pub failure: Option<Failure>,
    pub choice: usize,
    /// Esc was pressed: asking whether to stop.
    pub asking: bool,
    kept: Vec<String>, // sources of a move whose copy failed: not removed
    sources: Vec<String>,
    target: Option<String>,
    focus: Option<String>,
    buffer: Vec<u8>,
}

impl Job {
    fn new(op: Op) -> Self {
        Self { op, steps: Vec::new(), index: 0, copying: None, done: 0, total: 0, files: 0, skipped: 0, errors: 0, replace: true, failure: None, choice: 0,
               asking: false, kept: Vec::new(), sources: Vec::new(), target: None, focus: None, buffer: Vec::new() }
    }
    /// The steps the user's entries take, and how many of them are behind: a flush is not one of them.
    pub fn steps(&self) -> usize { self.steps.iter().filter(|s| !matches!(s, Step::Flush(_))).count() }
    pub fn at(&self) -> usize { self.steps[..self.index.min(self.steps.len())].iter().filter(|s| !matches!(s, Step::Flush(_))).count() }

    // The steps for `from` (a file or a directory tree) copied to `to`.
    fn plan_copy(&mut self, from: &str, to: &str, entry: &Entry, disk: &mut dyn Disk, depth: usize) -> Result<(), String> {
        if !entry.dir { self.total += entry.size; self.steps.push(Step::Copy { from: from.into(), to: to.into(), size: entry.size }); return Ok(()); }
        if depth > 32 { return Err(format!("{} is nested too deep", display(from))); }
        self.steps.push(Step::MakeDir(to.into()));
        for child in disk.list(from).map_err(|e| format!("{}: {}", display(from), e))? {
            self.plan_copy(&join(from, &child.name), &join(to, &child.name), &child, disk, depth + 1)?;
        }
        Ok(())
    }

    // The steps that remove `path`: what is inside a directory first.
    fn plan_remove(&mut self, path: &str, entry: &Entry, disk: &mut dyn Disk, depth: usize) -> Result<(), String> {
        if entry.dir {
            if depth > 32 { return Err(format!("{} is nested too deep", display(path))); }
            for child in disk.list(path).map_err(|e| format!("{}: {}", display(path), e))? { self.plan_remove(&join(path, &child.name), &child, disk, depth + 1)?; }
        }
        self.steps.push(Step::Remove(path.into()));
        Ok(())
    }

    fn kept(&self, path: &str) -> bool { self.kept.iter().any(|k| inside(k, path)) }

    // Does the current step, or a slice of it. Ok(true): the step is finished.
    fn step(&mut self, disk: &mut dyn Disk) -> Result<bool, Failure> {
        let step = self.steps[self.index].clone();
        match step {
            Step::MakeDir(path) => disk.mkdir(&path).map(|_| true),
            Step::Remove(path) => {
                if self.op == Op::Move && self.kept(&path) { return Ok(true); }
                match disk.remove(&path) { Ok(()) | Err(Failure::NotFound) => Ok(true), Err(e) => Err(e) }
            }
            Step::Rename { from, to } => {
                if self.replace && disk.list(&to).is_err() { let _ = disk.remove(&to); } // an existing file is replaced
                disk.rename(&from, &to).map(|_| true)
            }
            // The copies are on the target's medium before any source is removed (175-APP-0036).
            Step::Flush(path) => disk.flush(&path).map(|_| true),
            Step::Copy { from, to, size } => {
                if self.copying.is_none() {
                    let source = disk.open(&from).ok_or(Failure::NotFound)?;
                    let sink = match disk.create(&to, self.replace) {
                        Ok(sink) => sink,
                        Err(Failure::Exists) => { self.skipped += 1; self.done += size; self.kept.push(from); return Ok(true); }
                        Err(e) => return Err(e),
                    };
                    self.copying = Some(Copying { source, sink, offset: 0, size });
                }
                if self.buffer.is_empty() { self.buffer = vec![0u8; SLICE]; }
                let copying = self.copying.as_mut().unwrap();
                if copying.offset >= copying.size { copying.sink.finish()?; self.copying = None; return Ok(true); }
                let want = ((copying.size - copying.offset) as usize).min(SLICE);
                let got = copying.source.read(copying.offset, &mut self.buffer[..want]);
                if got == 0 { return Err(Failure::Other(String::from("cannot read the file"))); }
                copying.sink.write(&self.buffer[..got])?;
                copying.offset += got as u64;
                self.done += got as u64;
                if copying.offset >= copying.size { copying.sink.finish()?; self.copying = None; return Ok(true); }
                Ok(false)
            }
        }
    }

    // Forgets a partly copied file (Retry starts it again, Skip leaves it).
    fn drop_copy(&mut self) {
        if let Some(copying) = self.copying.take() { self.done -= copying.offset; }
    }
}

pub enum Dialog {
    Help,
    Message { title: String, lines: Vec<String> },
    Mask { select: bool, line: InputLine },
    Find { line: InputLine },
    Results { mask: String, found: Vec<String>, list: ListState },
    Volume { side: usize, list: ListState, lines: Vec<String>, paths: Vec<String> },
    /// F5 / F6: where to.
    Target { op: Op, line: InputLine, sources: Vec<(String, Entry)> },
    Mkdir { line: InputLine },
    NewFile { line: InputLine },
    /// F8: delete what is planned?
    Delete { job: Box<Job>, count: usize, selected: usize },
    /// Some targets exist: overwrite them, skip them or cancel.
    Overwrite { job: Box<Job>, count: usize, selected: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome { Quit, Redraw, Ignored }

pub struct Fm<'b> {
    pub panels: [Panel; 2],
    pub active: usize,
    pub menu: MenuBar<'static>,
    pub dialog: Option<Dialog>,
    pub notice: Option<String>,
    pub job: Option<Box<Job>>,
    pub editor: Option<Editor>,
    left: Option<Editor>, // closed, and what was kept of its texts not yet removed
    /// Who writes the records of what is typed in the editor (`Editor::keeps_as`); 0 when nothing is kept.
    pub writer: u64,
    viewer: Option<Viewer<'b, Boxed>>,
    window: Option<&'b mut [u8]>,
    quick: Vec<u8>,
    preview: Option<(String, Vec<u8>, u64)>, // name, first bytes, size: what quick view shows
    volumes: [String; 2], // the volume line of each panel for the information panel
    /// The modifiers held (MOD_*, `mind::input::modifiers`): the key bars show what the keys do with them.
    pub modifiers: u8,
    /// Whether the user gave up a long search in the editor.
    pub stop: fn() -> bool,
    /// The command line under the panels: typed text goes there, Enter runs it.
    pub command: InputLine,
    /// Panels hidden with Ctrl+O, Ctrl+F1, Ctrl+F2 or Ctrl+P: their place shows what the command line did.
    pub hidden: [bool; 2],
    output: Vec<String>,
    /// The grid's size at the last `draw`: where the mouse is (issue u001).
    size: (usize, usize),
    /// The buttons held at the last mouse event, and the last click on an entry (panel, entry, ms): a second one soon
    /// after on the same entry is a double click.
    buttons: u8,
    click: Option<(usize, usize, usize)>,
    /// The open dialog's list and its buttons, or the job's, as they were drawn.
    rows: Rect,
    foot: Buttons,
}

// Keeps where the buttons under a line that is asked for are; the cursor's place in the line.
fn placed(foot: &mut Buttons, (cursor, buttons): ((usize, usize), Buttons)) -> Option<(usize, usize)> { *foot = buttons; Some(cursor) }

/// Two clicks on an entry within this many milliseconds open it.
pub const DOUBLE_CLICK_MS: usize = 500;

impl<'b> Fm<'b> {
    /// Both panels on the root; `window` is the viewer's buffer (64 KiB is plenty).
    pub fn new(window: &'b mut [u8], disk: &mut dyn Disk) -> Self {
        let mut fm = Self { panels: [Panel::new(Mode::Full), Panel::new(Mode::Brief)], active: 0, menu: MenuBar::new(&MENU_TITLES, &MENU_ITEMS), dialog: None, notice: None,
                            job: None, editor: None, left: None, writer: 0, viewer: None, window: Some(window), quick: vec![0; PREVIEW], preview: None, volumes: [String::new(), String::new()],
                            modifiers: 0, stop: || false, command: InputLine::new(), hidden: [false; 2], output: Vec::new(), size: (0, 0), buttons: 0, click: None, rows: Rect::default(), foot: Buttons::default() };
        fm.load(0, "", None, disk);
        fm.load(1, "", None, disk);
        fm
    }

    pub fn viewing(&self) -> bool { self.viewer.is_some() }

    /// A job runs and needs `work` to be called (it is not waiting for an answer).
    pub fn busy(&self) -> bool { self.editor.as_ref().is_some_and(|editor| editor.busy()) || self.job.as_ref().is_some_and(|job| job.failure.is_none() && !job.asking) }

    fn volume_line(path: &str, disk: &mut dyn Disk) -> String {
        let (volume, _) = panel::volume(path);
        let name = VOLUMES.iter().find(|(v, _)| v.eq_ignore_ascii_case(volume)).map_or_else(|| format!("{} store volume", volume), |(_, name)| String::from(*name));
        match disk.volume(path) {
            Some(v) if v.fat_bits == 0 => format!("{} {}: {} KiB, {} KiB free", name, v.label, v.bytes / 1024, v.free / 1024),
            Some(v) => format!("{} {} FAT{}: {} KiB, {} KiB free", name, v.label, v.fat_bits, v.bytes / 1024, v.free / 1024),
            None => String::from(name),
        }
    }

    /// Lists `path` into a panel; on an error the panel keeps its listing and shows the error.
    pub fn load(&mut self, side: usize, path: &str, focus: Option<&str>, disk: &mut dyn Disk) {
        match disk.list(path) {
            Ok(entries) => {
                self.panels[side].set(path, entries, focus);
                self.volumes[side] = Self::volume_line(path, disk);
            }
            Err(error) => {
                let text = format!("{}: {}", display(path), error);
                self.notice = Some(format!("Cannot list {}", text));
                self.panels[side].error = Some(text);
            }
        }
        self.update_preview(disk);
    }

    fn reread(&mut self, side: usize, disk: &mut dyn Disk) { let path = self.panels[side].path.clone(); self.load(side, &path, None, disk); }

    // Quick view shows the file under the cursor of the active panel in the other one.
    fn update_preview(&mut self, disk: &mut dyn Disk) {
        self.preview = None;
        if self.panels[1 - self.active].mode != Mode::Quick { return; }
        let panel = &self.panels[self.active];
        let Some(entry) = panel.current().filter(|e| !e.dir) else { return };
        let path = join(&panel.path, &entry.name);
        if let Some(mut source) = disk.open(&path) {
            let size = source.size();
            let mut bytes = vec![0u8; (size as usize).min(PREVIEW)];
            let n = source.read(0, &mut bytes);
            bytes.truncate(n);
            self.preview = Some((entry.name.clone(), bytes, size));
        }
    }

    fn current_path(&self) -> Option<(String, Entry)> {
        let panel = &self.panels[self.active];
        panel.current().map(|e| (join(&panel.path, &e.name), e.clone()))
    }

    // What an operation works on: the marked entries of the active panel, or the one under the cursor.
    fn sources(&self) -> Vec<(String, Entry)> {
        let panel = &self.panels[self.active];
        let marked: Vec<(String, Entry)> = panel.items.iter().filter(|e| panel.is_marked(&e.name)).map(|e| (join(&panel.path, &e.name), e.clone())).collect();
        if !marked.is_empty() { return marked; }
        self.current_path().filter(|(_, e)| !e.is_up()).into_iter().collect()
    }

    fn view(&mut self, path: &str, disk: &mut dyn Disk) {
        let Some(source) = disk.open(path) else { self.notice = Some(format!("Cannot open {}", display(path))); return };
        let Some(window) = self.window.take() else { return };
        self.viewer = Some(Viewer::new(Boxed(source), window, &display(path)));
    }

    // The text of `path` for the editor (none of a missing file when `new`), and whether it may not be changed. A large one
    // stays on the disk.
    fn text(path: &str, new: bool, disk: &mut dyn Disk, stop: fn() -> bool) -> Result<(Buffer, bool), String> {
        let text = match disk.open(path) {
            Some(mut source) => {
                let size = source.size();
                if size > crate::buffer::LIMIT as u64 {
                    drop(source);
                    let file = disk.window(path).ok_or_else(|| format!("Cannot open {}", display(path)))?;
                    Buffer::window(file, &mut |done, all| { disk.tell(&told("Reading", path, done, all)); !stop() }).map_err(|why| format!("{}: {}", display(path), why.text()))?
                } else {
                    let mut text = vec![0u8; size as usize];
                    let mut at = 0;
                    while at < text.len() { let n = source.read(at as u64, &mut text[at..]); if n == 0 { break; } at += n; }
                    text.truncate(at);
                    Buffer::from(text)
                }
            }
            None if new => return Ok((Buffer::from(Vec::new()), false)),
            None => return Err(format!("Cannot open {}", display(path))),
        };
        Ok((text, !new && !disk.writable(path)))
    }

    /// Opens `path` in the editor (a missing file when `new`).
    pub fn edit(&mut self, path: &str, new: bool, disk: &mut dyn Disk) {
        let (text, read_only) = match Self::text(path, new, disk, self.stop) { Ok(read) => read, Err(why) => { self.notice = Some(why); return; } };
        let mut editor = Editor::new(text, path, read_only);
        editor.system = disk.clipboard();
        editor.keeps_as(self.writer);
        editor.stop = self.stop;
        // fm lends its editor every volume: another file may be opened anywhere (257-APP-0285).
        editor.root = String::from(&path[..path.find(':').map_or(0, |at| at + 1)]);
        // Where the user may write: ram:, log: and data/ on the boot disk.
        if read_only { editor.notice = Some(String::from("READ-ONLY: on the boot disk only data/ may be changed, and ram: and log: (Shift+F2 saves a copy)")); }
        self.editor = Some(editor);
    }

    // Saves the editor's text through a staging file of its own (`name.tmp`, else `name.tmp1`, … never one that exists,
    // 175-APP-0035), flushed to its medium before the old file goes (175-APP-0036); then it replaces the file (best effort
    // on FAT).
    fn save(path: &str, text: &mut Buffer, disk: &mut dyn Disk, stop: fn() -> bool) -> Result<usize, String> {
        let mut staged = None;
        for n in 0..100 {
            let name = if n == 0 { format!("{}.tmp", path) } else { format!("{}.tmp{}", path, n) };
            match disk.create(&name, false) {
                Ok(sink) => { staged = Some((sink, name)); break; }
                Err(Failure::Exists) => continue,
                Err(failure) => return Err(failure.text()),
            }
        }
        let Some((mut sink, temporary)) = staged else { return Err(format!("{}.tmp to {}.tmp99 all exist", display(path), display(path))) };
        let mut size = 0;
        let written = text.write(&mut |_, part| { size += part.len(); sink.write(part).map_err(|failure| failure.text()) }, &mut |done, all| { disk.tell(&told("Saving", path, done, all)); !stop() })
            .and_then(|ends| sink.finish().map(|()| ends).map_err(|failure| failure.text()));
        drop(sink);
        let ends = match written { Ok(ends) => ends, Err(why) => { let _ = disk.remove(&temporary); return Err(why); } };
        if let Err(failure) = disk.flush(&temporary) { let _ = disk.remove(&temporary); return Err(format!("not written to disk: {}", failure.text())); }
        match disk.remove(path) {
            Ok(()) | Err(Failure::NotFound) => {}
            Err(failure) => { let _ = disk.remove(&temporary); return Err(failure.text()); }
        }
        let renamed = disk.rename(&temporary, path);
        // What stayed in the old file is read from the new one.
        if text.windowed() {
            match disk.window(if renamed.is_ok() { path } else { &temporary }) { Some(file) => text.written(file, ends), None => text.lose() }
        }
        renamed.map_err(|f| format!("{} (the text is in {})", f.text(), display(&temporary)))?;
        disk.flush(path).map_err(|f| format!("not written to disk: {}", f.text()))?;
        Ok(size)
    }

    fn close_editor(&mut self, disk: &mut dyn Disk) {
        let Some(editor) = self.editor.take() else { return };
        let (dir, name) = parent(&editor.file().path);
        self.left = (self.writer != 0).then_some(editor);
        for side in 0..2 {
            let focus = (self.panels[side].path.eq_ignore_ascii_case(&dir) && side == self.active).then_some(name.as_str());
            let path = self.panels[side].path.clone();
            self.load(side, &path, focus, disk);
        }
    }

    /// Looks whether other programs changed the editor's files, and reads those again that they did (257-APP-0312).
    pub fn watch(&mut self, now: usize, disk: &mut dyn Disk) -> Kept {
        let kept = self.editor.as_mut().map_or_else(Kept::default, |editor| editor.watch(now, &mut |path| disk.stamp(path)));
        self.read_again(disk);
        kept
    }
    fn opened(editor: &mut Editor, path: &str, new: bool, disk: &mut dyn Disk, stop: fn() -> bool) {
        match Self::text(path, new, disk, stop) { Ok((text, read_only)) => editor.open(text, path, read_only), Err(why) => editor.refused(why) }
    }
    // The files read again, and those chosen among the ones of last time (257-APP-0313).
    fn read_again(&mut self, disk: &mut dyn Disk) {
        let Some(editor) = self.editor.as_mut() else { return };
        while let Some(path) = editor.rereads() {
            let stamp = disk.stamp(&path);
            let read = Self::text(&path, false, disk, self.stop);
            editor.reread(&path, stamp, read);
        }
        while let Some(path) = editor.opens() { if disk.open(&path).is_none() { editor.missing(path); } else { Self::opened(editor, &path, false, disk, self.stop); } }
    }

    /// What is typed in the editor and not saved is kept for a crash, a part at a time (257-APP-0311).
    pub fn keep(&mut self, now: usize, own: &mut dyn Own) -> Kept {
        if let Some(mut left) = self.left.take() { left.leave(own); }
        self.editor.as_mut().map_or_else(Kept::default, |editor| editor.keep(now, own))
    }
    /// Its window was closed (000-APP-0323): asks whether to stop what is being copied, or about what the editor has not saved.
    pub fn closes(&mut self, disk: &mut dyn Disk) -> Outcome {
        if let Some(job) = self.job.as_mut() {
            if job.failure.is_none() && !job.asking { (job.asking, job.choice) = (true, 1); }
            return Outcome::Redraw;
        }
        if let Some(editor) = self.editor.as_mut() {
            let outcome = editor.closes();
            self.editor_outcome(outcome, disk);
        }
        if self.busy_with() { Outcome::Redraw } else { Outcome::Quit }
    }
    /// Whether it has something that is not to be left without a question.
    pub fn busy_with(&self) -> bool { self.job.is_some() || self.editor.is_some() }
    /// Whether that waits for an answer.
    pub fn waits(&self) -> bool { self.job.as_ref().is_some_and(|job| job.asking || job.failure.is_some()) || self.editor.as_ref().is_some_and(|editor| editor.waits()) }

    /// Whether something was left of the file just opened is still to be seen.
    pub fn asks_kept(&self) -> bool { self.left.is_some() || self.editor.as_ref().is_some_and(|editor| editor.asks_kept()) }

    /// Whether the editor plays a macro: `play` is called then in place of waiting for a key, after `keep` if it `wants` that.
    pub fn playing(&self) -> bool { self.editor.as_ref().is_some_and(|editor| editor.playing()) }
    pub fn wants(&self) -> bool { self.editor.as_ref().is_some_and(|editor| editor.wants()) }
    pub fn play(&mut self, disk: &mut dyn Disk) -> Outcome {
        let Some(editor) = self.editor.as_mut() else { return Outcome::Ignored };
        let outcome = editor.play();
        self.editor_outcome(outcome, disk)
    }

    fn editor_key(&mut self, key: Key, disk: &mut dyn Disk) -> Outcome {
        let Some(editor) = self.editor.as_mut() else { return Outcome::Ignored };
        match editor.key(key) { EditOutcome::Ignored => Outcome::Redraw, outcome => self.editor_outcome(outcome, disk) }
    }

    // What the editor asked for with a key or the mouse: a file saved or read, a directory listed, or its end.
    fn editor_outcome(&mut self, outcome: EditOutcome, disk: &mut dyn Disk) -> Outcome {
        let Some(editor) = self.editor.as_mut() else { return Outcome::Ignored };
        match outcome {
            EditOutcome::Quit => self.close_editor(disk),
            EditOutcome::Save(path) if editor.overwrites(&path, disk.stamp(&path)) => {}
            EditOutcome::Save(path) => {
                // What is there now is kept as an earlier version (257-APP-0315).
                let stamp = disk.stamp(&path);
                if editor.keeps_version(&path, stamp) { if let (Some(Some((_, at))), Ok((text, _))) = (stamp, Self::text(&path, false, disk, self.stop)) { if let Ok(text) = text.raw() { editor.writes_over(&path, at, text); } } }
                let result = Self::save(&path, &mut editor.file_mut().buffer, disk, self.stop);
                if editor.saved(&path, result) == EditOutcome::Quit { self.close_editor(disk); }
            }
            EditOutcome::Open(path) => {
                let new = disk.open(&path).is_none();
                Self::opened(editor, &path, new, disk, self.stop);
            }
            EditOutcome::Seek(places) => if let EditOutcome::Open(path) = editor.sought(places, &mut |path| disk.open(path).is_some()) { Self::opened(editor, &path, false, disk, self.stop); },
            EditOutcome::List(dir) => match disk.list(&dir) {
                Ok(entries) => editor.listed(&dir, entries.into_iter().filter(|entry| entry.name != "..").map(|entry| EditEntry { name: entry.name, dir: entry.dir }).collect()),
                Err(why) => editor.refused(format!("{}: {}", display(&dir), why)),
            },
            // The menu may have asked for a file to be read again.
            EditOutcome::Redraw => self.read_again(disk),
            EditOutcome::Ignored => return Outcome::Ignored,
            // Through the system clipboard (000-APP-0032); the editor's own copy where it does not answer.
            EditOutcome::Copy(text) => if let Err(why) = disk.copy(&text) { editor.copied_here(format!("Copied here only: {}", why), disk.paste().ok()); },
            EditOutcome::Paste => match disk.paste() { Ok(text) => editor.paste_text(&text), Err(_) => editor.paste() },
        }
        Outcome::Redraw
    }

    fn up(&mut self, disk: &mut dyn Disk) {
        let side = self.active;
        if is_root(&self.panels[side].path) { return; }
        let (up, name) = parent(&self.panels[side].path);
        self.load(side, &up, Some(&name), disk);
    }

    /// Enter: a directory is opened, a program started, a script run and a package started by the shell, a sound or a playlist played by
    /// `play` (268-APP-0259), a text, a picture and a table shown by `read`, `gallery` and `calc`, any other file viewed.
    /// A file of the block store is viewed: `play` gets no client of it.
    fn open(&mut self, disk: &mut dyn Disk) {
        let Some((path, entry)) = self.current_path() else { return };
        if entry.is_up() { self.up(disk); }
        else if entry.dir { self.load(self.active, &path, None, disk); }
        else if entry.is_program() {
            self.notice = Some(match disk.run(&path, "") {
                Ok(started) => started.text(&entry.name),
                Err(error) => format!("Cannot start {}: {}", entry.name, error),
            });
        } else if entry.is_script() {
            self.notice = Some(match disk.script(&path) {
                Ok(printed) => match printed.lines().rev().map(str::trim).find(|l| !l.is_empty()) {
                    Some(last) => format!("{} ran in the shell's window: {}", entry.name, last),
                    None => format!("{} ran in the shell's window", entry.name),
                },
                Err(why) => why,
            });
        } else if entry.is_package() {
            self.notice = Some(disk.package(&path).map_or_else(|why| why, |()| format!("{} runs in the shell's window", entry.name)));
        } else if (entry.is_sound() || entry.is_text() || entry.is_picture() || entry.is_table() || entry.is_document()) && !Self::in_store(&path, disk) {
            let program = if entry.is_sound() { "play" } else if entry.is_picture() { "gallery" } else if entry.is_table() { "calc" } else if entry.is_document() { "write" } else { "read" };
            self.starts(program, &path, disk);
        } else { self.view(&path, disk); }
    }
    fn starts(&mut self, program: &str, path: &str, disk: &mut dyn Disk) {
        self.notice = Some(match disk.run(program, path) {
            Ok(started) => started.text(program),
            Err(error) => format!("Cannot start {}: {}", program, error),
        });
    }

    // On `store:` or a volume storefs serves, which programs fm starts get no client of.
    fn in_store(path: &str, disk: &mut dyn Disk) -> bool {
        let volume = panel::volume(path).0;
        volume.eq_ignore_ascii_case("store:") || disk.store_volumes().iter().any(|store| store.eq_ignore_ascii_case(volume))
    }

    // Recursive search from `path` for names matching `mask`.
    fn find(&self, path: &str, mask: &str, depth: usize, disk: &mut dyn Disk, found: &mut Vec<String>) {
        let Ok(entries) = disk.list(path) else { return };
        for entry in entries {
            if found.len() >= FIND_MAX { return; }
            let full = join(path, &entry.name);
            if matches(mask, &entry.name) { found.push(full.clone()); }
            if entry.dir && depth < 16 { self.find(&full, mask, depth + 1, disk, found); }
        }
    }

    /// Goes to the directory of `path` with the cursor on it.
    fn go_to(&mut self, path: &str, disk: &mut dyn Disk) {
        let (dir, name) = parent(path);
        self.load(self.active, &dir, Some(&name), disk);
    }

    fn volume_dialog(&mut self, side: usize, disk: &mut dyn Disk) {
        let mut paths: Vec<String> = VOLUMES.iter().enumerate().filter(|(i, (path, _))| *i < 2 || disk.volume(path).is_some()).map(|(_, (path, _))| String::from(*path)).collect();
        // A store volume after the disks (311-APP-0135); one named as a disk's volume is that disk's.
        let stores = disk.store_volumes().into_iter().filter(|v| !VOLUMES.iter().any(|(fixed, _)| fixed.eq_ignore_ascii_case(v)));
        paths.extend(stores.take(STORE_VOLUMES));
        let lines = paths.iter().map(|path| Self::volume_line(path, disk)).collect();
        let selected = paths.iter().position(|v| v.eq_ignore_ascii_case(panel::volume(&self.panels[side].path).0)).unwrap_or(0);
        self.dialog = Some(Dialog::Volume { side, list: ListState { selected, top: 0 }, lines, paths });
    }

    // F5 / F6: asks where to, with the other panel's directory filled in.
    fn ask_target(&mut self, op: Op) {
        let sources = self.sources();
        if sources.is_empty() { self.notice = Some(String::from("Nothing to copy or move here")); return; }
        let other = &self.panels[1 - self.active].path;
        let mut line = InputLine::new();
        line.set(&display(other));
        self.dialog = Some(Dialog::Target { op, line, sources });
    }

    // Plans a copy or move of `sources` to `typed` (a directory to put them in, or the new name of one entry).
    fn start_transfer(&mut self, op: Op, sources: Vec<(String, Entry)>, typed: &str, disk: &mut dyn Disk) {
        let current = self.panels[self.active].path.clone();
        let target = resolve(&current, typed);
        let into = disk.list(&target).is_ok();
        if !into && sources.len() > 1 { self.notice = Some(format!("No directory {}", display(&target))); return; }
        let mut job = Box::new(Job::new(op));
        let mut conflicts = 0;
        let mut listings: Vec<(String, Vec<Entry>)> = Vec::new();
        for (from, entry) in &sources {
            let to = if into { join(&target, &entry.name) } else { target.clone() };
            if from.eq_ignore_ascii_case(&to) { self.notice = Some(format!("Cannot {} {} onto itself", if op == Op::Copy { "copy" } else { "move" }, display(from))); return; }
            if entry.dir && inside(&to, from) { self.notice = Some(format!("Cannot put {} inside itself", display(from))); return; }
            let (dir, name) = parent(&to);
            if !listings.iter().any(|(d, _)| *d == dir) { let entries = disk.list(&dir).unwrap_or_default(); listings.push((dir.clone(), entries)); }
            let exists = listings.iter().find(|(d, _)| *d == dir).is_some_and(|(_, entries)| entries.iter().any(|e| e.name.eq_ignore_ascii_case(&name)));
            if exists { conflicts += 1; }
            let planned = if op == Op::Move && same_volume(from, &to) {
                job.steps.push(Step::Rename { from: from.clone(), to: to.clone() });
                Ok(())
            } else { job.plan_copy(from, &to, entry, disk, 0) };
            if let Err(error) = planned { self.notice = Some(error); return; }
            job.sources.push(from.clone());
        }
        if job.steps.iter().any(|s| matches!(s, Step::Copy { .. } | Step::MakeDir(_))) { job.steps.push(Step::Flush(target.clone())); }
        if op == Op::Move {
            for (from, entry) in &sources { if !same_volume(from, &target) { if let Err(error) = job.plan_remove(from, entry, disk, 0) { self.notice = Some(error); return; } } }
        }
        job.target = Some(target.clone());
        job.focus = if into { sources.first().map(|(_, e)| e.name.clone()) } else { Some(parent(&target).1) };
        if conflicts > 0 { self.dialog = Some(Dialog::Overwrite { job, count: conflicts, selected: 0 }); } else { self.job = Some(job); }
    }

    fn ask_delete(&mut self, disk: &mut dyn Disk) {
        let sources = self.sources();
        if sources.is_empty() { self.notice = Some(String::from("Nothing to delete here")); return; }
        let mut job = Box::new(Job::new(Op::Delete));
        for (path, entry) in &sources {
            if let Err(error) = job.plan_remove(path, entry, disk, 0) { self.notice = Some(error); return; }
            job.sources.push(path.clone());
        }
        let count = sources.len();
        self.dialog = Some(Dialog::Delete { job, count, selected: 0 });
    }

    /// Does a slice of the running job (a step, or up to `SLICE` bytes of a copy); the caller serves keys and the
    /// screen between calls.
    pub fn work(&mut self, disk: &mut dyn Disk) {
        if let Some(editor) = self.editor.as_mut().filter(|editor| editor.busy()) { return editor.work(&mut Searched(disk)); }
        if !self.busy() { return; }
        let job = self.job.as_mut().unwrap();
        if job.index < job.steps.len() {
            match job.step(disk) {
                Ok(true) => { if !matches!(job.steps[job.index], Step::Flush(_)) { job.files += 1; } job.index += 1; }
                Ok(false) => {}
                Err(failure) => { job.failure = Some(failure); job.choice = 0; }
            }
        }
        if job.index >= job.steps.len() && job.failure.is_none() { self.finish(false, disk); }
    }

    // The job is over: the volumes are flushed, the panels reread.
    fn finish(&mut self, stopped: bool, disk: &mut dyn Disk) {
        let Some(mut job) = self.job.take() else { return };
        job.copying = None; // closes a partly written file
        let mut unwritten = None;
        for path in job.target.iter().chain(job.sources.iter()) { if let Err(failure) = disk.flush(path) { unwritten.get_or_insert(failure); } }
        let bytes = if job.op == Op::Delete { String::new() } else { format!(", {} bytes", job.done) };
        let planned = job.steps();
        let mut text = format!("{} {} of {}{}", if stopped { "Stopped:" } else { job.op.done() }, job.files, planned, bytes);
        if job.skipped > 0 { text += &format!(", {} skipped", job.skipped); }
        if job.errors > 0 { text += &format!(", {} failed", job.errors); }
        if let Some(failure) = unwritten { text += &format!("; NOT WRITTEN TO DISK: {}", failure.text()); }
        self.notice = Some(text);
        self.panels[self.active].marked.clear();
        // The cursor goes to what was made: the first entry put in a directory, or the new name.
        let focus_for = |path: &str| -> Option<String> {
            let target = job.target.as_ref()?;
            if target.eq_ignore_ascii_case(path) { job.focus.clone() } else if parent(target).0.eq_ignore_ascii_case(path) { Some(parent(target).1) } else { None }
        };
        for side in 0..2 {
            let path = self.panels[side].path.clone();
            let focus = focus_for(&path);
            self.load(side, &path, focus.as_deref(), disk);
        }
    }

    fn job_key(&mut self, key: Key, disk: &mut dyn Disk) -> Outcome {
        let job = self.job.as_mut().unwrap();
        let mut stop = None; // Some(stopped): the job ends
        if job.failure.is_some() {
            match buttons_key(key, &mut job.choice, 3) {
                Some(Some(0)) => { job.drop_copy(); job.failure = None; }
                Some(Some(1)) => {
                    let partial = job.copying.is_some();
                    job.drop_copy();
                    match job.steps.get(job.index).cloned() {
                        Some(Step::Copy { from, to, size }) => {
                            if partial { let _ = disk.remove(&to); } // a partly written copy is not left behind
                            job.kept.push(from); job.done += size;
                        }
                        // The copies may not be on their medium: no source of a move is removed.
                        Some(Step::Flush(_)) => { let sources = job.sources.clone(); job.kept.extend(sources); }
                        _ => {}
                    }
                    job.failure = None; job.skipped += 1; job.errors += 1; job.index += 1;
                    if job.index >= job.steps.len() { stop = Some(false); }
                }
                Some(_) => {
                    if let (Some(Step::Copy { to, .. }), true) = (job.steps.get(job.index).cloned(), job.copying.is_some()) { job.copying = None; let _ = disk.remove(&to); }
                    job.errors += 1; stop = Some(true);
                }
                None => {}
            }
        } else if job.asking {
            match buttons_key(key, &mut job.choice, 2) {
                Some(Some(0)) => stop = Some(true),
                Some(_) => job.asking = false,
                None => {}
            }
        } else if key.code() == Code::Esc || key.code() == Code::F(10) {
            job.asking = true; job.choice = 1;
        }
        if let Some(stopped) = stop { self.finish(stopped, disk); }
        Outcome::Redraw
    }

    // What the command line did, for the place of hidden panels.
    fn say(&mut self, text: String) {
        if self.output.len() >= OUTPUT_MAX { self.output.remove(0); }
        self.output.push(text);
    }

    // A hidden panel is not the active one while the other is shown.
    fn fix_active(&mut self, disk: &mut dyn Disk) {
        if self.hidden[self.active] && !self.hidden[1 - self.active] { self.active = 1 - self.active; self.update_preview(disk); }
    }

    // The command line and the panel switches (Ctrl+O, Ctrl+F1, Ctrl+F2, Ctrl+P, as in Midnight and Norton Commander).
    // None: the key is not for them.
    fn command_key(&mut self, key: Key, disk: &mut dyn Disk) -> Option<Outcome> {
        if key.is_ctrl('o') { let shown = !self.hidden[0] || !self.hidden[1]; self.hidden = [shown, shown]; self.fix_active(disk); return Some(Outcome::Redraw); }
        if key.is_ctrl('p') { self.hidden[1 - self.active] = !self.hidden[1 - self.active]; return Some(Outcome::Redraw); }
        // The system clipboard's first line into the command line (000-APP-0032): Ctrl+V or Shift+Insert.
        if key.is_ctrl('v') || (key.code() == Code::Insert && key.shift()) {
            let Ok(text) = disk.paste() else { return Some(Outcome::Redraw) };
            let text = String::from_utf8_lossy(&text);
            for ch in text.split(['\n', '\r']).next().unwrap_or("").chars().filter(|c| !c.is_control()) { if !self.command.insert(ch) { break; } }
            return Some(Outcome::Redraw);
        }
        match key.code() {
            Code::F(n @ 1..=2) if key.ctrl() => { let side = n as usize - 1; self.hidden[side] = !self.hidden[side]; self.fix_active(disk); return Some(Outcome::Redraw); }
            Code::Enter if key.alt() || key.ctrl() => {
                let name = self.panels[self.active].current().filter(|e| !e.is_up()).map(|e| e.name.clone())?;
                if !self.command.is_empty() && !self.command.as_str().ends_with(' ') { self.command.insert(' '); }
                for ch in name.chars().chain(Some(' ')) { self.command.insert(ch); }
                return Some(Outcome::Redraw);
            }
            Code::Enter if !self.command.is_empty() => { self.execute(disk); return Some(Outcome::Redraw); }
            Code::Esc if !self.command.is_empty() => { self.command.clear(); return Some(Outcome::Redraw); }
            Code::Left | Code::Right | Code::Home | Code::End | Code::Backspace | Code::Delete if !self.command.is_empty() => { self.command.key(key); return Some(Outcome::Redraw); }
            _ => {}
        }
        let ch = key.text()?;
        // On an empty line these keep their panel meaning: + - * mark, a space does nothing.
        if self.command.is_empty() && matches!(ch, '+' | '-' | '*' | ' ') { return None; }
        self.command.insert(ch);
        Some(Outcome::Redraw)
    }

    // Enter on the command line: cd, edit, view here; anything else is a program started with its arguments (names of
    // the active panel's entries become their paths).
    fn execute(&mut self, disk: &mut dyn Disk) {
        let line = String::from(self.command.as_str().trim());
        self.command.clear();
        let here = self.panels[self.active].path.clone();
        self.say(format!("{}> {}", display(&here), line));
        let (word, rest) = match line.split_once(' ') { Some((word, rest)) => (word, rest.trim()), None => (line.as_str(), "") };
        let failed = match word.to_ascii_lowercase().as_str() {
            "cd" => {
                let target = if rest.is_empty() { String::from(panel::volume(&here).0) } else { resolve(&here, rest) };
                match disk.list(&target) {
                    Ok(_) => {
                        // Going up puts the cursor on the directory left.
                        let (up, name) = parent(&here);
                        let focus = (!is_root(&here) && up.eq_ignore_ascii_case(&target)).then_some(name);
                        self.load(self.active, &target, focus.as_deref(), disk);
                        None
                    }
                    Err(error) => Some(format!("cd: {}: {}", display(&target), error)),
                }
            }
            "edit" | "view" if !rest.is_empty() => {
                let path = resolve(&here, rest);
                if disk.list(&path).is_ok() { Some(format!("{}: {} is a directory", word, display(&path))) }
                else if word.eq_ignore_ascii_case("view") { self.view(&path, disk); None }
                else { let exists = disk.open(&path).is_some(); self.edit(&path, !exists, disk); None }
            }
            _ => {
                let panel = &self.panels[self.active];
                let entry = |name: &str| panel.items.iter().find(|e| !e.is_up() && e.name.eq_ignore_ascii_case(name));
                // A program of this directory (with or without .elf) runs from here; another name is the loader's.
                let elf = format!("{}.elf", word);
                let program = match entry(word).or_else(|| entry(&elf)).filter(|e| e.is_program()) {
                    Some(e) => join(&here, &e.name),
                    None if word.contains('/') || word.contains(':') => resolve(&here, word),
                    None => String::from(word),
                };
                let args: Vec<String> = rest.split_whitespace().map(|arg| entry(arg).map_or_else(|| String::from(arg), |e| join(&here, &e.name))).collect();
                let text = match disk.run(&program, &args.join(" ")) {
                    Ok(started) => started.text(word),
                    Err(error) => format!("Cannot start {}: {}", word, error),
                };
                self.notice = Some(text.clone());
                self.say(text);
                None
            }
        };
        if let Some(text) = failed { self.notice = Some(text.clone()); self.say(text); }
    }

    fn panel_command(&mut self, side: usize, item: usize, disk: &mut dyn Disk) {
        let panel = &mut self.panels[side];
        match item {
            0 => panel.mode = Mode::Brief, 1 => panel.mode = Mode::Full, 2 => panel.mode = Mode::Info, 3 => panel.mode = Mode::Quick,
            4..=7 => {
                let sort = [Sort::Name, Sort::Extension, Sort::Time, Sort::Size][item - 4];
                panel.sort = sort; panel.arrange(None);
            }
            8 => { panel.reverse = !panel.reverse; panel.arrange(None); }
            9 => self.reread(side, disk),
            _ => self.volume_dialog(side, disk),
        }
        self.update_preview(disk);
    }

    fn command(&mut self, menu: usize, item: usize, disk: &mut dyn Disk) {
        match (menu, item) {
            (0, item) => self.panel_command(0, item, disk),
            (4, item) => self.panel_command(1, item, disk),
            (1, 0) => if let Some((path, entry)) = self.current_path() { if !entry.dir { self.view(&path, disk); } },
            (1, 1) => if let Some((path, entry)) = self.current_path() { if !entry.dir { self.edit(&path, false, disk); } },
            (1, 2) => self.dialog = Some(Dialog::NewFile { line: InputLine::new() }),
            (1, 3) => self.ask_target(Op::Copy),
            (1, 4) => self.ask_target(Op::Move),
            (1, 5) => self.dialog = Some(Dialog::Mkdir { line: InputLine::new() }),
            (1, 6) => self.ask_delete(disk),
            (1, 7) => self.open(disk),
            (1, 8) => self.dialog = Some(Dialog::Mask { select: true, line: mask_line() }),
            (1, 9) => self.dialog = Some(Dialog::Mask { select: false, line: mask_line() }),
            (1, _) => self.panels[self.active].invert(),
            (2, 0) => self.dialog = Some(Dialog::Find { line: mask_line() }),
            (2, _) => self.panels.swap(0, 1),
            (3, _) => for panel in self.panels.iter_mut() { panel.hidden = !panel.hidden; panel.arrange(None); },
            _ => {}
        }
    }

    fn dialog_key(&mut self, key: Key, disk: &mut dyn Disk) -> Outcome {
        let Some(mut dialog) = self.dialog.take() else { return Outcome::Ignored };
        let keep = match &mut dialog {
            Dialog::Help | Dialog::Message { .. } => !matches!(key.code(), Code::Esc | Code::Enter | Code::F(10) | Code::F(1)),
            Dialog::Mask { select, line } => match line.key(key) {
                Edit::Submit => { let n = self.panels[self.active].mark_mask(line.as_str(), *select); self.notice = Some(format!("{} files {}", n, if *select { "marked" } else { "unmarked" })); false }
                Edit::Cancel => false,
                _ => true,
            },
            Dialog::Find { line } => match line.key(key) {
                Edit::Submit => {
                    let mask = String::from(line.as_str());
                    let mut found = Vec::new();
                    let start = self.panels[self.active].path.clone();
                    self.find(&start, &mask, 0, disk, &mut found);
                    found.sort_by_key(|path| path.to_lowercase());
                    self.dialog = Some(Dialog::Results { mask, found, list: ListState::default() });
                    return Outcome::Redraw;
                }
                Edit::Cancel => false,
                _ => true,
            },
            Dialog::Results { found, list, .. } => {
                if list.key(key, found.len(), 12) { true } else {
                    match key.code() {
                        Code::Enter => { if let Some(path) = found.get(list.selected).cloned() { self.go_to(&path, disk); } false }
                        Code::F(3) => { if let Some(path) = found.get(list.selected).cloned() { self.view(&path, disk); } true }
                        Code::Esc | Code::F(10) => false,
                        _ => true,
                    }
                }
            }
            Dialog::Volume { side, list, paths, .. } => {
                if list.key(key, paths.len(), paths.len()) { true } else {
                    match key.code() {
                        Code::Enter => { let (side, path) = (*side, paths[list.selected.min(paths.len() - 1)].clone()); self.load(side, &path, None, disk); false }
                        Code::Esc | Code::F(10) => false,
                        _ => true,
                    }
                }
            }
            Dialog::Target { op, line, sources } => match line.key(key) {
                Edit::Submit => { let (op, typed) = (*op, String::from(line.as_str())); let sources = core::mem::take(sources); self.start_transfer(op, sources, &typed, disk); false }
                Edit::Cancel => false,
                _ => true,
            },
            Dialog::Mkdir { line } => match line.key(key) {
                Edit::Submit => {
                    let typed = String::from(line.as_str().trim());
                    if !typed.is_empty() {
                        let (path, into_data) = mkdir_target(&self.panels[self.active].path, &typed);
                        match disk.mkdir(&path) {
                            Ok(()) => {
                                if into_data { self.notice = Some(format!("Made {}: on the boot disk only data/ may be written", display(&path))); }
                                if let Err(failure) = disk.flush(&path) { self.notice = Some(format!("{}: not written to disk: {}", display(&path), failure.text())); }
                                // The cursor goes to the new directory, or to the one it was made in (data/ when it went there).
                                let here = if into_data { String::from(DATA) } else { self.panels[self.active].path.clone() };
                                let below = if is_root(&here) { panel::volume(&path).1 } else { path.get(here.len() + 1..).unwrap_or("") };
                                let focus = (inside(&path, &here) && !path.eq_ignore_ascii_case(&here)).then(|| String::from(below.split('/').next().unwrap_or("")));
                                self.load(self.active, &here, focus.as_deref(), disk);
                                let other = self.panels[1 - self.active].path.clone();
                                self.load(1 - self.active, &other, None, disk);
                            }
                            Err(failure) => self.notice = Some(format!("Cannot make {}: {}", display(&path), failure.text())),
                        }
                    }
                    false
                }
                Edit::Cancel => false,
                _ => true,
            },
            Dialog::NewFile { line } => match line.key(key) {
                Edit::Submit => {
                    let typed = String::from(line.as_str().trim());
                    if !typed.is_empty() { let path = resolve(&self.panels[self.active].path, &typed); self.edit(&path, true, disk); }
                    false
                }
                Edit::Cancel => false,
                _ => true,
            },
            Dialog::Delete { job, selected, .. } => match buttons_key(key, selected, 2) {
                Some(Some(0)) => { self.job = Some(core::mem::replace(job, Box::new(Job::new(Op::Delete)))); false }
                Some(_) => false,
                None => true,
            },
            Dialog::Overwrite { job, selected, .. } => match buttons_key(key, selected, 3) {
                Some(Some(answer @ 0..=1)) => { let mut job = core::mem::replace(job, Box::new(Job::new(Op::Copy))); job.replace = answer == 0; self.job = Some(job); false }
                Some(_) => false,
                None => true,
            },
        };
        if keep && self.dialog.is_none() { self.dialog = Some(dialog); }
        Outcome::Redraw
    }

    /// Handles a key; the caller redraws afterwards.
    pub fn key(&mut self, key: Key, disk: &mut dyn Disk) -> Outcome {
        if self.job.is_some() { return self.job_key(key, disk); }
        if self.editor.is_some() { return self.editor_key(key, disk); }
        if let Some(viewer) = self.viewer.as_mut() {
            if viewer.key(key) == Action::Quit { let viewer = self.viewer.take().unwrap(); self.window = Some(viewer.into_buffer()); }
            return Outcome::Redraw;
        }
        if self.dialog.is_some() { return self.dialog_key(key, disk); }
        if self.menu.open {
            if let MenuAction::Chosen(menu, item) = self.menu.key(key) { self.command(menu, item, disk); }
            return Outcome::Redraw;
        }
        self.notice = None;
        if let Some(outcome) = self.command_key(key, disk) { return outcome; }
        let side = self.active;
        if self.hidden[side] && !matches!(key.code(), Code::F(1) | Code::F(9) | Code::F(10) | Code::Esc | Code::Tab) { return Outcome::Ignored; }
        if self.panels[side].key(key) { self.update_preview(disk); return Outcome::Redraw; }
        match key.code() {
            Code::F(10) | Code::Esc => return Outcome::Quit,
            Code::Tab => { self.active = 1 - self.active; self.fix_active(disk); self.update_preview(disk); return Outcome::Redraw; }
            Code::Enter => { self.open(disk); return Outcome::Redraw; }
            Code::Backspace => { self.up(disk); return Outcome::Redraw; }
            Code::Insert => { self.panels[side].toggle_mark(); self.update_preview(disk); return Outcome::Redraw; }
            Code::F(1) if key.alt() => { self.volume_dialog(0, disk); return Outcome::Redraw; }
            Code::F(2) if key.alt() => { self.volume_dialog(1, disk); return Outcome::Redraw; }
            Code::F(7) if key.alt() => { self.dialog = Some(Dialog::Find { line: mask_line() }); return Outcome::Redraw; }
            Code::F(n @ 3..=6) if key.ctrl() => {
                let panel = &mut self.panels[side];
                panel.sort = [Sort::Name, Sort::Extension, Sort::Time, Sort::Size][n as usize - 3];
                panel.arrange(None);
                return Outcome::Redraw;
            }
            Code::F(1) => { self.dialog = Some(Dialog::Help); return Outcome::Redraw; }
            Code::F(3) => {
                if let Some((path, entry)) = self.current_path() { if entry.dir { self.open(disk); } else { self.view(&path, disk); } }
                return Outcome::Redraw;
            }
            Code::F(4) if key.shift() => { self.command(1, 2, disk); return Outcome::Redraw; }
            Code::F(4) => {
                match self.current_path() {
                    Some((path, entry)) if entry.is_edited() && !Self::in_store(&path, disk) => self.starts("write", &path, disk),
                    Some((path, entry)) if !entry.dir => self.edit(&path, false, disk),
                    _ => self.notice = Some(String::from("F4 edits a file; Shift+F4 makes a new one")),
                }
                return Outcome::Redraw;
            }
            Code::F(5) => { self.ask_target(Op::Copy); return Outcome::Redraw; }
            Code::F(6) => { self.ask_target(Op::Move); return Outcome::Redraw; }
            Code::F(7) => { self.dialog = Some(Dialog::Mkdir { line: InputLine::new() }); return Outcome::Redraw; }
            Code::F(8) => { self.ask_delete(disk); return Outcome::Redraw; }
            Code::F(9) => { self.menu.open = true; self.menu.menu = if side == 0 { 0 } else { 4 }; self.menu.item = 0; return Outcome::Redraw; }
            _ => {}
        }
        if key.is_ctrl('r') { self.reread(side, disk); return Outcome::Redraw; }
        if key.is_ctrl('u') { self.panels.swap(0, 1); self.volumes.swap(0, 1); self.update_preview(disk); return Outcome::Redraw; }
        if key.is_ctrl('h') { self.command(3, 0, disk); return Outcome::Redraw; }
        if key.is_ctrl('l') || key.is_ctrl('q') {
            let mode = if key.is_ctrl('l') { Mode::Info } else { Mode::Quick };
            let other = &mut self.panels[1 - side];
            other.mode = if other.mode == mode { Mode::Full } else { mode };
            self.update_preview(disk);
            return Outcome::Redraw;
        }
        match key.text() {
            Some('+') => { self.dialog = Some(Dialog::Mask { select: true, line: mask_line() }); Outcome::Redraw }
            Some('-') => { self.dialog = Some(Dialog::Mask { select: false, line: mask_line() }); Outcome::Redraw }
            Some('*') => { self.panels[side].invert(); Outcome::Redraw }
            _ => Outcome::Ignored,
        }
    }

    // The panels' places on a grid of `size`, as `draw` lays them out.
    fn panel_area(&self, side: usize) -> Rect {
        let (w, h) = self.size;
        let left = w / 2;
        if side == 0 { Rect::new(0, 0, left, h.saturating_sub(2)) } else { Rect::new(left, 0, w - left, h.saturating_sub(2)) }
    }

    // The shown panel at cell (x, y).
    fn panel_at(&self, x: usize, y: usize) -> Option<usize> {
        (0..2).find(|&side| !self.hidden[side] && self.panel_area(side).contains(x, y))
    }

    // The mouse over a dialog or a job (000-APP-0304): a press on a button does what its key does, on a row of a list it
    // takes the row, the wheel moves along the list.
    fn dialog_pointer(&mut self, x: usize, y: usize, pressed: bool, wheel: i32, disk: &mut dyn Disk) -> Outcome {
        let (foot, rows) = (self.foot, self.rows);
        let key = |code: u16| Some(Key(keys::event(code, 0, 0)));
        if self.job.is_none() {
            let (list, len) = match &mut self.dialog { Some(Dialog::Results { found, list, .. }) => (Some(list), found.len()), Some(Dialog::Volume { list, paths, .. }) => (Some(list), paths.len()), _ => (None, 0) };
            if let Some(list) = list.filter(|_| len > 0) {
                if wheel != 0 { list.select((list.selected as i64 + wheel as i64).clamp(0, len as i64 - 1) as usize, len, rows.h); return Outcome::Redraw; }
                let row = list.top + y.saturating_sub(rows.y);
                if pressed && rows.contains(x, y) && row < len {
                    // A file found can be viewed as well: the first press only goes to it.
                    let taken = core::mem::replace(&mut list.selected, row) == row || matches!(self.dialog, Some(Dialog::Volume { .. }));
                    return if taken { self.dialog_key(Key(keys::event(KEY_ENTER, 0, 0)), disk) } else { Outcome::Redraw };
                }
            }
        }
        if !pressed { return Outcome::Ignored; }
        let key = match (self.job.as_mut(), self.dialog.as_mut()) {
            // A job asks something, or runs and can be stopped.
            (Some(job), _) if job.failure.is_some() || job.asking => foot.choose(x, y, &mut job.choice),
            (Some(_), _) => foot.at(x, y).and_then(|_| key(KEY_ESC)),
            (None, Some(Dialog::Delete { selected, .. } | Dialog::Overwrite { selected, .. })) => foot.choose(x, y, selected),
            // Read, and closed by a press anywhere.
            (None, Some(Dialog::Help | Dialog::Message { .. })) => key(KEY_ESC),
            (None, Some(Dialog::Results { .. })) => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_F1 + 2, 0)]),
            _ => foot.answer(x, y),
        };
        key.map_or(Outcome::Ignored, |key| self.key(key, disk))
    }

    /// A mouse event at cell (x, y) of the grid last drawn, with `buttons` held (`POINTER_*`) and the wheel turned
    /// `wheel` steps (negative: up), `now` ms after start (issue u001). A click on an entry makes its panel active and
    /// puts the cursor on it, a second click soon after opens it as Enter does, a right click marks it as Insert does;
    /// the wheel moves the cursor of the panel under the mouse, or scrolls the viewer or the editor, three lines a
    /// step; a click on the key bar presses that key with the modifiers held.
    pub fn pointer(&mut self, x: usize, y: usize, buttons: u8, wheel: i32, now: usize, disk: &mut dyn Disk) -> Outcome {
        let pressed = buttons & !self.buttons;
        self.buttons = buttons;
        let (w, h) = self.size;
        if w == 0 || h < 3 { return Outcome::Ignored; }
        let press = |code: u16, mods: u8| Key::from_event(keys::event(code, 0, mods));
        if pressed & POINTER_LEFT != 0 && y + 1 == h {
            return match press(KEY_F1 + fkey_at(w, x) - 1, self.modifiers) { Some(key) => self.key(key, disk), None => Outcome::Ignored };
        }
        let lines = 3 * wheel.unsigned_abs() as usize;
        // Results stay open under the file that is viewed from them.
        if self.job.is_some() || self.dialog.is_some() && self.viewer.is_none() { return self.dialog_pointer(x, y, pressed & POINTER_LEFT != 0, wheel, disk); }
        // An open menu takes the mouse (issue u013): a title, an item chosen, the item under the mouse highlighted.
        if self.menu.open {
            let before = (self.menu.menu, self.menu.item);
            return match self.menu.pointer(x, y, 0, pressed & POINTER_LEFT != 0) {
                Some(MenuAction::Chosen(menu, item)) => { self.command(menu, item, disk); Outcome::Redraw }
                Some(MenuAction::None) if (self.menu.menu, self.menu.item) == before => Outcome::Ignored,
                _ => Outcome::Redraw,
            };
        }
        // The editor takes the mouse as `edit` does: its menu, the text, the wheel.
        if let Some(editor) = self.editor.as_mut() {
            let outcome = editor.pointer(x, y, buttons, wheel);
            return self.editor_outcome(outcome, disk);
        }
        if let Some(viewer) = self.viewer.as_ref() {
            if let Some(key) = if pressed & POINTER_LEFT != 0 { viewer.button(x, y) } else { None } { return self.key(key, disk); }
            if wheel == 0 { return Outcome::Ignored; }
            let Some(key) = press(if wheel < 0 { KEY_UP } else { KEY_DOWN }, 0) else { return Outcome::Ignored };
            for _ in 0..lines { if self.key(key, disk) == Outcome::Quit { return Outcome::Quit; } }
            return Outcome::Redraw;
        }
        let Some(side) = self.panel_at(x, y) else { return Outcome::Ignored };
        // A panel showing information or quick view is not a listing.
        let listing = side == self.active || matches!(self.panels[side].mode, Mode::Full | Mode::Brief);
        if wheel != 0 && listing {
            self.activate(side, disk);
            self.panels[side].move_by(if wheel < 0 { -(lines as isize) } else { lines as isize });
            self.update_preview(disk);
            return Outcome::Redraw;
        }
        if pressed & (POINTER_LEFT | POINTER_RIGHT) == 0 { return Outcome::Ignored; }
        self.notice = None;
        let entry = if listing { self.panels[side].entry_at(self.panel_area(side), x, y) } else { None };
        self.activate(side, disk);
        let Some(index) = entry else { self.click = None; return Outcome::Redraw };
        self.panels[side].select(index);
        if pressed & POINTER_RIGHT != 0 {
            self.click = None;
            let marked = self.panels[side].list.selected;
            self.panels[side].toggle_mark();
            self.panels[side].select(marked);
        } else {
            let double = self.click.is_some_and(|(s, i, at)| s == side && i == index && now.saturating_sub(at) <= DOUBLE_CLICK_MS);
            self.click = if double { None } else { Some((side, index, now)) };
            if double { self.open(disk); }
        }
        self.update_preview(disk);
        Outcome::Redraw
    }

    // Makes `side` the active panel.
    fn activate(&mut self, side: usize, disk: &mut dyn Disk) {
        if self.active != side { self.active = side; self.update_preview(disk); }
    }

    fn info(&self, grid: &mut Grid, area: Rect, theme: &Theme) {
        grid.frame_titled(area, Line::Double, "Information", theme.frame, theme.frame);
        let inner = area.inner();
        let panel = &self.panels[self.active];
        let (files, bytes, dirs) = panel.totals();
        let (marked, marked_bytes) = panel.marked_size();
        let mut lines: Vec<(String, bool)> = vec![
            (String::from("MIND CORE file manager"), true),
            (self.volumes[self.active].clone(), false),
            (String::new(), false),
            (format!("Directory {}", display(&panel.path)), true),
            (format!("  {} files, {} bytes; {} directories", files, bytes, dirs), false),
            (format!("  marked: {} files, {} bytes", marked, marked_bytes), false),
            (String::new(), false),
        ];
        if let Some(entry) = panel.current().filter(|e| !e.is_up()) {
            let (y, mo, d, h, mi, s) = panel::fat_time(entry.modified);
            lines.push((entry.name.clone(), true));
            lines.push((if entry.dir { String::from("  directory") } else { format!("  {} bytes", entry.size) }, false));
            if entry.modified != 0 { lines.push((format!("  modified {}-{:02}-{:02} {:02}:{:02}:{:02}", y, mo, d, h, mi, s), false)); }
            let attributes: Vec<&str> = [(VFS_ENTRY_READ_ONLY, "read-only"), (VFS_ENTRY_HIDDEN, "hidden"), (VFS_ENTRY_SYSTEM, "system"), (VFS_ENTRY_ARCHIVE, "archive")]
                .iter().filter(|(bit, _)| entry.flags & bit != 0).map(|(_, name)| *name).collect();
            if !attributes.is_empty() { lines.push((format!("  {}", attributes.join(", ")), false)); }
            if entry.is_program() { lines.push((String::from("  a program: Enter starts it"), false)); }
            if entry.is_script() { lines.push((String::from("  a script: Enter runs it in the shell's window, asked there"), false)); }
            if entry.is_sound() { lines.push((String::from("  a sound: Enter plays it"), false)); }
            if entry.is_text() { lines.push((String::from(if entry.is_edited() { "  a document: Enter opens it in read, F4 in write" } else { "  a text or a book: Enter opens it in read" }), false)); }
            if entry.is_picture() { lines.push((String::from("  a picture or a video: Enter shows it in gallery"), false)); }
            if entry.is_table() { lines.push((String::from("  a table: Enter opens it in calc"), false)); }
            if entry.is_document() { lines.push((String::from("  a document: Enter opens it in write"), false)); }
        }
        for (i, (text, head)) in lines.iter().enumerate().take(inner.h) {
            grid.text_max(inner.x + 1, inner.y + i, text, inner.w.saturating_sub(2), if *head { theme.header } else { theme.panel });
        }
    }

    fn quick_view(&mut self, grid: &mut Grid, area: Rect, theme: &Theme) {
        let inner = area.inner();
        match self.preview.as_ref() {
            Some((name, bytes, size)) => {
                let title = if *size as usize > bytes.len() { format!("Quick view: first {} of {} bytes", bytes.len(), size) } else { String::from("Quick view") };
                grid.frame_titled(area, Line::Double, &title, theme.frame, theme.frame);
                let mut viewer = Viewer::new(Bytes(bytes), &mut self.quick, name);
                viewer.wrap = true;
                viewer.draw(grid, inner, theme);
            }
            None => {
                grid.frame_titled(area, Line::Double, "Quick view", theme.frame, theme.frame);
                let text = match self.panels[self.active].current() { Some(e) if e.dir => "A directory", _ => "Nothing to show" };
                grid.text_centered(inner, inner.y + inner.h / 2, text, theme.dim);
            }
        }
    }

    // Returns where its buttons are.
    fn draw_job(job: &Job, grid: &mut Grid, theme: &Theme) -> Buttons {
        if let Some(failure) = &job.failure {
            let what = job.steps.get(job.index).map_or(String::new(), |s| s.describe());
            let lines = [what, format!("failed: {}", failure.text())];
            return message(grid, "Error", &[lines[0].as_str(), lines[1].as_str()], &["Retry", "Skip", "Abort"], job.choice, theme);
        }
        let width = (grid.cols * 3 / 4).clamp(20, 70).min(grid.cols);
        let inner = dialog(grid, job.op.title(), width, 8, theme);
        let what = job.steps.get(job.index).map_or(String::new(), |s| s.describe());
        grid.text_max(inner.x + 1, inner.y, &what, inner.w.saturating_sub(2), theme.dialog);
        let (offset, size) = job.copying.as_ref().map_or((0, 0), |c| (c.offset, c.size));
        progress(grid, inner.x + 1, inner.y + 1, inner.w.saturating_sub(2), offset, size, theme.selected, theme.dialog);
        progress(grid, inner.x + 1, inner.y + 3, inner.w.saturating_sub(2), job.done, job.total, theme.selected, theme.dialog);
        let totals = if job.op == Op::Delete { format!("{} of {}", job.at(), job.steps()) } else { format!("{} of {}; {} of {} bytes", job.at(), job.steps(), job.done, job.total) };
        grid.text_max(inner.x + 1, inner.y + 4, &totals, inner.w.saturating_sub(2), theme.dialog);
        let stop = Buttons::words(grid, inner.x + 1, inner.y + 5, inner.w.saturating_sub(2), &["Esc: stop"], theme.dialog);
        if job.asking { message(grid, job.op.title(), &["Stop the operation?"], &["Stop", "Continue"], job.choice, theme) } else { stop }
    }

    /// Draws everything; returns the cursor of an open input line.
    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
        let (w, h) = (grid.cols, grid.rows);
        self.size = (w, h);
        grid.clear(theme.panel);
        if let Some(editor) = self.editor.as_mut() { editor.modifiers = self.modifiers; return editor.draw(grid, theme); }
        if let Some(viewer) = self.viewer.as_mut() { viewer.modifiers = self.modifiers; let area = grid.area(); return viewer.draw(grid, area, theme); }
        let height = h.saturating_sub(2);
        let left = w / 2;
        for side in 0..2 {
            let area = if side == 0 { Rect::new(0, 0, left, height) } else { Rect::new(left, 0, w - left, height) };
            if self.hidden[side] { continue; }
            match self.panels[side].mode {
                Mode::Info if side != self.active => self.info(grid, area, theme),
                Mode::Quick if side != self.active => self.quick_view(grid, area, theme),
                _ => { let active = side == self.active; self.panels[side].draw(grid, area, theme, active); }
            }
        }
        // Where panels are hidden: what the command line did, the latest lines last.
        let output = match self.hidden {
            [true, true] => Some(Rect::new(0, 0, w, height)), [true, false] => Some(Rect::new(0, 0, left, height)),
            [false, true] => Some(Rect::new(left, 0, w - left, height)), [false, false] => None,
        };
        if let Some(area) = output {
            let start = self.output.len().saturating_sub(area.h);
            for (i, text) in self.output[start..].iter().enumerate() { grid.text_max(area.x, area.y + i, text, area.w, theme.panel); }
            if self.output.is_empty() { grid.text_max(area.x, area.y, "Ctrl+O shows the panels again", area.w, theme.dim); }
        }
        // The line above the key bar: a notice, or the command line with where the active panel is.
        let mut cursor = None;
        match &self.notice {
            Some(notice) if self.command.is_empty() => grid.text_padded(0, h - 2, notice, w, theme.marked),
            _ => {
                let prompt = format!("{}> ", display(&self.panels[self.active].path));
                let x = prompt.chars().count().min(w.saturating_sub(8));
                grid.text_max(0, h - 2, &prompt, x, theme.fkey_number);
                let column = self.command.draw(grid, x, h - 2, w - x, theme.fkey_number);
                if !self.command.is_empty() || self.hidden == [true, true] { cursor = Some((column, h - 2)); }
            }
        }
        fkey_bar(grid, h - 1, KEYS.labels(self.modifiers), theme);
        if self.menu.open { self.menu.draw(grid, 0, theme); }
        self.foot = Buttons::default();
        if let Some(job) = self.job.as_ref() { self.foot = Self::draw_job(job, grid, theme); return None; }
        match self.dialog.as_mut() {
            None => if self.menu.open { None } else { cursor },
            Some(Dialog::Help) => { self.foot = message(grid, "fm — keys", &HELP[..HELP.len() - 1], &["OK"], 0, theme); None }
            Some(Dialog::Message { title, lines }) => { let refs: Vec<&str> = lines.iter().map(|l| l.as_str()).collect(); self.foot = message(grid, title, &refs, &["OK"], 0, theme); None }
            Some(Dialog::Mask { select, line }) => placed(&mut self.foot, input_dialog(grid, if *select { "Select" } else { "Unselect" }, "Files matching (* and ?, several with ,):", line, 50, theme)),
            Some(Dialog::Find { line }) => placed(&mut self.foot, input_dialog(grid, "Find file", "Names matching (* and ?), from this directory down:", line, 60, theme)),
            Some(Dialog::Target { op, line, sources }) => {
                let what = if sources.len() == 1 { sources[0].1.name.clone() } else { format!("{} entries", sources.len()) };
                let prompt = format!("{} {} to (A:/..., ram:/...):", if *op == Op::Copy { "Copy" } else { "Move or rename" }, what);
                placed(&mut self.foot, input_dialog(grid, if *op == Op::Copy { "Copy" } else { "Move" }, &prompt, line, 64, theme))
            }
            Some(Dialog::Mkdir { line }) => placed(&mut self.foot, if outside_data(&self.panels[self.active].path) {
                input_dialog(grid, "Make directory", "Only data/ may be written here: a name is made in A:/data/", line, 64, theme)
            } else { input_dialog(grid, "Make directory", "Name (parents are made too):", line, 50, theme) }),
            Some(Dialog::NewFile { line }) => placed(&mut self.foot, input_dialog(grid, "Edit new file", "Name:", line, 50, theme)),
            Some(Dialog::Delete { job, count, selected }) => {
                let lines = [format!("Delete {} {}", count, if *count == 1 { "entry" } else { "entries" }), format!("({} files and directories in all)?", job.steps.len())];
                self.foot = message(grid, "Delete", &[lines[0].as_str(), lines[1].as_str()], &["Delete", "Cancel"], *selected, theme);
                None
            }
            Some(Dialog::Overwrite { count, selected, .. }) => {
                let line = format!("{} of the targets exist already.", count);
                self.foot = message(grid, "Overwrite", &[line.as_str(), "Overwrite them, skip them, or cancel?"], &["Overwrite", "Skip", "Cancel"], *selected, theme);
                None
            }
            Some(Dialog::Results { mask, found, list }) => {
                let rows = 12usize;
                let inner = dialog(grid, &format!("Found {} for {}", found.len(), mask), (w * 3 / 4).max(30).min(w), rows + 4, theme);
                list.scroll(found.len(), rows);
                for (i, path) in found.iter().enumerate().skip(list.top).take(rows) {
                    let style = if i == list.selected { theme.selected } else { theme.dialog };
                    grid.text_padded(inner.x + 1, inner.y + 1 + i - list.top, &display(path), inner.w.saturating_sub(2), style);
                }
                if found.is_empty() { grid.text(inner.x + 1, inner.y + 1, "Nothing found", theme.dialog); }
                self.rows = Rect::new(inner.x, inner.y + 1, inner.w, rows.min(inner.h.saturating_sub(2)));
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom() - 1, inner.w.saturating_sub(2), &["Enter: go to", "F3: view", "Esc: close"], theme.dialog);
                None
            }
            Some(Dialog::Volume { side, list, lines, .. }) => {
                let inner = dialog(grid, if *side == 0 { "Left panel volume" } else { "Right panel volume" }, 64, lines.len() + 5, theme);
                self.rows = Rect::new(inner.x, inner.y + 1, inner.w, lines.len().min(inner.h.saturating_sub(3)));
                self.foot = Buttons::words(grid, inner.x + 1, inner.bottom() - 1, inner.w.saturating_sub(2), &["Enter: open it", "Esc: close"], theme.dialog);
                for (i, volume) in lines.iter().enumerate() {
                    grid.text_padded(inner.x + 1, inner.y + 1 + i, volume, inner.w.saturating_sub(2), if i == list.selected { theme.selected } else { theme.dialog });
                }
                None
            }
        }
    }

    /// One line of state for the log after each key (tests follow it).
    pub fn status(&self) -> String {
        if let Some(editor) = &self.editor { return format!("EDITOR {}", editor.status()); }
        let mode = |p: &Panel| match p.mode { Mode::Brief => "BRIEF", Mode::Full => "FULL", Mode::Info => "INFO", Mode::Quick => "QUICK" };
        let dialog = match &self.dialog { None => "NONE", Some(Dialog::Help) => "HELP", Some(Dialog::Message { .. }) => "MESSAGE", Some(Dialog::Mask { .. }) => "MASK",
                                         Some(Dialog::Find { .. }) => "FIND", Some(Dialog::Results { .. }) => "RESULTS", Some(Dialog::Volume { .. }) => "VOLUME",
                                         Some(Dialog::Target { .. }) => "TARGET", Some(Dialog::Mkdir { .. }) => "MKDIR", Some(Dialog::NewFile { .. }) => "NEWFILE",
                                         Some(Dialog::Delete { .. }) => "DELETE", Some(Dialog::Overwrite { .. }) => "OVERWRITE" };
        // The volume menu's line under the cursor, as a panel's path (311-APP-0135): `VOLUME:/notes:`.
        let chosen = match &self.dialog { Some(Dialog::Volume { list, paths, .. }) => paths.get(list.selected).map_or(String::new(), |p| format!(":/{}", p)), _ => String::new() };
        let job = match &self.job { None => String::from("NONE"), Some(job) => format!("{}:{}/{}{}", job.op.name(), job.at(), job.steps(), if job.failure.is_some() { ":FAILED" } else if job.asking { ":ASKING" } else { "" }) };
        let panel = &self.panels[self.active];
        format!("LEFT=/{} {} RIGHT=/{} {} ACTIVE={} CURRENT={} MARKED={} DIALOG={} MENU={} VIEW={} JOB={}", self.panels[0].path, mode(&self.panels[0]), self.panels[1].path,
                mode(&self.panels[1]), if self.active == 0 { "L" } else { "R" }, panel.current().map_or("", |e| e.name.as_str()), panel.marked.len(), String::from(dialog) + &chosen,
                self.menu.open as u8, self.viewer.as_ref().map_or(0, |v| v.top() as usize + 1), job)
            + &if self.command.is_empty() { String::new() } else { format!(" CMD={}", self.command.as_str()) }
            + match self.hidden { [false, false] => "", [true, false] => " HIDDEN=L", [false, true] => " HIDDEN=R", [true, true] => " HIDDEN=LR" }
    }
}

fn mask_line() -> InputLine { let mut line = InputLine::new(); line.set("*.*"); line }
