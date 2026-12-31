#![no_std]
#![no_main]
// edit: text editor (edit::editor). It asks its launcher for its file (`REQUEST_FILE`): the shell lends a VFS client
// confined to the file's directory (`ram:` without a file), writable where the user may write, in SLOT_FILE; the
// editor keeps using full paths (`mind::fs::use_scope`), and other files are opened from there too (257-APP-0285).
// Without it the editor has the read-only client every application gets, and a file opens read-only.
extern crate alloc;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use edit::across::Files;
use edit::buffer::{Buffer, LIMIT};
use edit::chooser::{parent, Entry};
use edit::disk::{self, Came, Lying, Progress};
use edit::editor::{Editor, Outcome};
use edit::kept::Kept;
use mind::abi::*;
use mind::fs::{self, Error, File};
use mind::input::KeyOrPointer;
use mind::ipc::Endpoint;
use mind::own::{self, Directory};
use mind::staged::{self, describe};
use mind::tui::viewer::Source;
use mind::tui::{Terminal, CLASSIC};

// The open files with what can be undone in them (64 MiB, `Editor::spare`), and what is taken from them or read beside them.
mind::request!(REQUEST_FILE | REQUEST_CLIPBOARD | REQUEST_OWN, memory: 96);
mind::entry!(main);

// The program's screen, open once there is something to show, and how far long work is on it.
struct Shown { info: &'static mind::BootInfo, term: Option<Terminal>, progress: Progress }
impl Shown {
    fn term(&mut self) -> Option<&mut Terminal> {
        if self.term.is_none() { self.term = Terminal::open(self.info, "edit"); }
        self.term.as_mut()
    }
    // Whether to go on: Esc stops it.
    fn told(&mut self, what: &str, path: &str, done: usize, all: usize) -> bool {
        let text = format!("{} {}: {} %   Esc stops it", what, path, done as u64 * 100 / all as u64);
        self.term();
        if let Some(term) = &mut self.term { self.progress.show(term, &text); }
        !edit::escaped()
    }
}

fn whole(file: &File) -> Result<Vec<u8>, Error> {
    let mut text = vec![0u8; file.size()];
    let got = file.read_at(0, &mut text)?;
    text.truncate(got);
    Ok(text)
}

// The file's text and whether it may be changed in place; a missing file is a new, empty one. A large one stays on the disk.
fn load(path: &str, shown: &mut Shown) -> Result<(Buffer, bool), String> {
    let new = || Ok((Buffer::from(Vec::new()), false));
    if path.is_empty() { return new(); }
    let because = |error| format!("{}: {}", path, describe(error));
    let file = match File::open(path) { Ok(file) => file, Err(Error::NotFound) => return new(), Err(error) => return Err(because(error)) };
    let text = if file.size() > LIMIT {
        Buffer::window(Box::new(Lying::open(path).map_err(because)?), &mut |done, all| shown.told("Reading", path, done, all)).map_err(|why| format!("{}: {}", path, why.text()))?
    } else {
        Buffer::from(whole(&file).map_err(because)?)
    };
    let read_only = File::open_mode(path, fs::MODE_WRITE).is_err();
    Ok((text, read_only))
}

fn list(dir: &str) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    fs::list(dir, |e| if let Ok(name) = core::str::from_utf8(e.name) { if name != "." && name != ".." { entries.push(Entry { name: String::from(name), dir: e.is_dir }); } }).map_err(|error| format!("{}: {}", dir, describe(error)))?;
    Ok(entries)
}

// What a search across files reads (257-APP-0287).
struct Disk;
struct Reading(File);
impl Source for Reading {
    fn size(&self) -> u64 { self.0.size() as u64 }
    fn read(&mut self, offset: u64, out: &mut [u8]) -> usize { self.0.read_at(offset as usize, out).unwrap_or(0) }
}
impl Files for Disk {
    fn list(&mut self, dir: &str) -> Result<Vec<Entry>, String> { list(dir) }
    fn open(&mut self, path: &str) -> Result<Box<dyn Source>, String> { File::open(path).map(|file| Box::new(Reading(file)) as Box<dyn Source>).map_err(describe) }
}

// What other programs did with the files, and a little of what is to be kept for a crash.
fn keep(editor: &mut Editor, own: &mut Option<Directory>) -> Kept {
    let now = mind::time::uptime_ms();
    let mut kept = editor.watch(now, &mut own::stamp);
    if let Some(own) = own { kept = kept.and(editor.keep(now, own)); }
    for told in &kept.told { mind::println!("[EDIT] {}", told); }
    if kept.shown { mind::println!("[EDIT] {}", editor.status()); }
    kept
}

fn open(path: &str, editor: &mut Editor, shown: &mut Shown) {
    match load(path, shown) {
        Ok((text, read_only)) => { mind::println!("[EDIT] OPENED {} BYTES OF {} RO={}", text.len(), path, read_only as u8); editor.open(text, path, read_only); }
        Err(error) => { mind::println!("[EDIT] CANNOT OPEN {}", error); editor.refused(error); }
    }
}

// A part at a time: no second copy of a large text is held. What stayed in the old file is then read from the new one.
fn save(path: &str, text: &mut Buffer, shown: &mut Shown) -> Result<usize, String> {
    let (mut ends, mut size) = (None, 0);
    let done = staged::replace(path, |file| {
        ends = Some(text.write(&mut |at, part| { size = at + part.len(); file.write_at(at, part).map(drop).map_err(describe) }, &mut |done, all| shown.told("Saving", path, done, all))?);
        Ok(())
    });
    let place = match &done { Ok(()) => Some(path), Err((_, left)) => left.as_deref() };
    if let (true, Some(ends), Some(place)) = (text.windowed(), ends, place) {
        match Lying::open(place) { Ok(file) => text.written(Box::new(file), ends), Err(_) => text.lose() }
    }
    done.map(|()| size).map_err(|(why, _)| why)
}

fn main(info: &'static mind::BootInfo) {
    mind::about!("edit — text editor: text in Russian and English in UTF-8, UTF-16, Windows-1251, KOI8-R or CP866, files of up to 2 GiB, several at once; one over 8 MiB is read from the disk as it is needed.\nUsage: edit [file | file:line | file:line:column | directory/]   (without any: a new file on ram:)\nF1 keys, F2 save, Shift+F2 save as, F3 open another file, F4 the open files, F5 two panes, F6 the other pane, F7 find (a text or a regular expression), Shift+F7 next, Alt+F7 previous, Ctrl+F7 replace, F8 close, Shift+F3 find in the files of a directory, Alt+F3 the lines found, Alt+F8 go to line, Ctrl+F8 the functions and headings of the file, Shift+F8 open the file named at the cursor, as grep -n and compilers write it, Shift+F4 the bytes in hex or the text, F9 menu, F10 or Esc quit.\nThe other files are those of the first one's directory and the directories in it. Files on ram: and in data/ can be changed, others open read-only. A text not saved is kept in the editor's own directory and offered when its file is opened again. Hold Shift, Ctrl or Alt to see what F1-F10 do with it.");
    let named = mind::process::args_str().trim();
    // The client's root is the file's directory, or the directory named.
    let root = if named.is_empty() { "ram:" } else { parent(named) };
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT { fs::use_scope(Endpoint(SLOT_FILE), root); }
    let path = if named.ends_with('/') { "" } else { named };
    // `edit FILE:LINE:COLUMN` (257-APP-0320), unless there is a file of that very name.
    let place = mind::path::place(path).filter(|_| own::stamp(path).flatten().is_none());
    let path = place.map_or(path, |(path, ..)| path);
    let mut shown = Shown { info, term: None, progress: Progress::default() };
    let (text, read_only) = match load(path, &mut shown) {
        Ok(loaded) => loaded,
        Err(error) => { mind::println!("[EDIT] CANNOT OPEN {}", error); return; }
    };
    if shown.term().is_none() { return; }
    let mut editor = Editor::new(text, path, read_only);
    editor.root = String::from(root);
    editor.stop = edit::escaped;
    if let Some((_, line, column)) = place { editor.go_to(line.saturating_sub(1), column); }
    if named.ends_with('/') { match list(root) { Ok(entries) => editor.listed(root, entries), Err(error) => editor.refused(error) } }
    // The system clipboard where the shell lent it (000-APP-0032); else the editor keeps its own copy, as before.
    editor.system = mind::clipboard::client().is_some();
    // What is typed and not saved is kept in the editor's own directory, and offered when it is opened again (257-APP-0311).
    let mut own = Directory::open();
    editor.keeps_as(Directory::writer());
    mind::println!("[EDIT] READY {} RO={}", editor.status(), read_only as u8);
    keep(&mut editor, &mut own);
    // The mouse: the key bar's buttons, the menu, the text, the wheel (issue u013).
    mind::input::pointer(true);
    // A closed window does not end the editor before it asked about what is not saved (000-APP-0323).
    mind::windowed::closes_itself();
    let (mut close, mut closed) = (false, false);
    loop {
        if closed && !editor.waits() { closed = false; mind::windowed::stays(); mind::println!("[EDIT] STAYS"); }
        // Another program changed it, or the user asked for it.
        while let Some(path) = editor.rereads() {
            let (stamp, read) = (own::stamp(&path), load(&path, &mut shown));
            match &read { Ok((text, _)) => mind::println!("[EDIT] READ AGAIN {} BYTES OF {}", text.len(), path), Err(error) => mind::println!("[EDIT] CANNOT READ {}", error) }
            editor.reread(&path, stamp, read);
            mind::println!("[EDIT] {}", editor.status());
        }
        // Chosen among those of last time (257-APP-0313).
        while let Some(path) = editor.opens() {
            if own::stamp(&path) == Some(None) { mind::println!("[EDIT] NO LONGER THERE: {}", path); editor.missing(path); } else { open(&path, &mut editor, &mut shown); }
            mind::println!("[EDIT] {}", editor.status());
        }
        let Some(term) = shown.term() else { return };
        term.show_pointer(true);
        editor.modifiers = mind::input::modifiers();
        let cursor = { let mut grid = term.grid(); editor.draw(&mut grid, &CLASSIC) };
        term.set_cursor(cursor);
        term.present();
        let outcome = if close || mind::windowed::closing() {
            (close, closed) = (false, true);
            mind::println!("[EDIT] ITS WINDOW IS CLOSED");
            editor.closes()
        } else if editor.playing() && !editor.busy() {
            // A macro's keys, a part of them at a time (257-APP-0317): what they ask for is done as for the user's.
            if editor.wants() { keep(&mut editor, &mut own); }
            editor.play()
        } else {
            let input = if editor.busy() {
                // While files are searched keys are only looked at between its parts, and the screen is drawn every 100 ms.
                let since = mind::time::uptime_ms();
                while editor.busy() && mind::time::uptime_ms() - since < 100 { editor.work(&mut Disk); }
                if !editor.busy() { mind::println!("[EDIT] {}", editor.status()); }
                mind::input::read_key().map(|key| Came::Input(KeyOrPointer::Key(key)))
            } else {
                // Shift, Ctrl or Alt going down or up changes the key bar: drawn again.
                disk::waited(editor.modifiers, || keep(&mut editor, &mut own))
            };
            let Some(input) = input else { continue };
            match input {
                Came::Close => { close = true; continue }
                Came::Input(KeyOrPointer::Key(key)) => editor.key(key),
                Came::Input(KeyOrPointer::Pointer(p)) => match editor.pointer(p.x, p.y, p.buttons, p.wheel) {
                    Outcome::Ignored => continue, // moves of the mouse are not logged
                    outcome => { mind::println!("[EDIT] POINTER {},{} BUTTONS={} WHEEL={}", p.x, p.y, p.buttons, p.wheel); outcome }
                },
            }
        };
        let after = match outcome {
            Outcome::Copy(text) => {
                match core::str::from_utf8(&text).map_err(|_| mind::clipboard::Error::Invalid).and_then(mind::clipboard::copy) {
                    Ok(generation) => mind::println!("[EDIT] COPIED {} BYTES TO THE CLIPBOARD, GENERATION {}", text.len(), generation),
                    Err(error) => { mind::println!("[EDIT] NOT COPIED TO THE CLIPBOARD: {}", error.text()); editor.copied_here(String::from("Copied here only: the clipboard did not take it"), mind::clipboard::paste().ok().map(String::into_bytes)); }
                }
                continue;
            }
            Outcome::Paste => {
                match mind::clipboard::paste() {
                    Ok(text) => { mind::println!("[EDIT] PASTED {} BYTES FROM THE CLIPBOARD", text.len()); editor.paste_text(text.as_bytes()); }
                    Err(error) => { mind::println!("[EDIT] NOT PASTED FROM THE CLIPBOARD: {}", error.text()); editor.paste(); }
                }
                continue;
            }
            Outcome::Save(path) if editor.overwrites(&path, own::stamp(&path)) => Outcome::Redraw,
            Outcome::Save(path) => {
                // What is there now is kept as an earlier version (257-APP-0315).
                let stamp = own::stamp(&path);
                if editor.keeps_version(&path, stamp) { if let (Some(Some((_, at))), Ok(text)) = (stamp, File::open(&path).and_then(|file| whole(&file))) { editor.writes_over(&path, at, text); } }
                let result = save(&path, &mut editor.file_mut().buffer, &mut shown);
                match &result { Ok(bytes) => mind::println!("[EDIT] SAVED {} BYTES TO {}", bytes, path), Err(error) => mind::println!("[EDIT] NOT SAVED {}", error) }
                editor.saved(&path, result)
            }
            Outcome::Open(path) => { open(&path, &mut editor, &mut shown); Outcome::Redraw }
            Outcome::Seek(places) => {
                if let Outcome::Open(path) = editor.sought(places, &mut |path| File::open(path).is_ok()) { open(&path, &mut editor, &mut shown); }
                Outcome::Redraw
            }
            Outcome::List(dir) => {
                match list(&dir) {
                    Ok(entries) => { mind::println!("[EDIT] {} NAMES IN {}", entries.len(), dir); editor.listed(&dir, entries); }
                    Err(error) => { mind::println!("[EDIT] CANNOT LIST {}", error); editor.refused(error); }
                }
                Outcome::Redraw
            }
            done => done,
        };
        if after == Outcome::Quit { break; }
        if !editor.playing() { mind::println!("[EDIT] {}", editor.status()); }
        if editor.asks_kept() { keep(&mut editor, &mut own); }
    }
    if let Some(own) = &mut own { editor.leave(own); }
    mind::println!("[EDIT] DONE");
}
