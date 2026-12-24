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
use edit::document::parent;
use edit::editor::{Editor, Entry, Outcome};
use mind::abi::*;
use mind::fs::{self, Dir, Error, File};
use mind::input::KeyOrPointer;
use mind::ipc::Endpoint;
use mind::tui::viewer::Source;
use mind::tui::{Terminal, CLASSIC};

// The open files with what can be undone in them (64 MiB, `Editor::spare`), a copy of one to search in, one more while it is read.
mind::request!(REQUEST_FILE | REQUEST_CLIPBOARD, memory: 96);
mind::entry!(main);

/// Bytes written to the disk at once.
const PART: usize = 1 << 20;

fn describe(error: Error) -> String {
    match error {
        Error::Denied | Error::ReadOnly => String::from("denied: the editor may change only its file's directory, where you may"),
        Error::NoSpace => String::from("the disk is full"),
        Error::NotFound => String::from("no such directory"),
        Error::Name | Error::Invalid => String::from("invalid name"),
        other => format!("{:?}", other),
    }
}

// The file's text and whether it may be changed in place; a missing file is a new, empty one.
fn load(path: &str) -> Result<(Vec<u8>, bool), String> {
    if path.is_empty() { return Ok((Vec::new(), false)); }
    let file = match File::open(path) {
        Ok(file) => file,
        Err(Error::NotFound) => return Ok((Vec::new(), false)),
        Err(error) => return Err(format!("{}: {}", path, describe(error))),
    };
    if file.size() > LIMIT { return Err(format!("{}: larger than {} MiB", path, LIMIT >> 20)); }
    let mut text = vec![0u8; file.size()];
    let got = file.read_at(0, &mut text).map_err(|error| format!("{}: {}", path, describe(error)))?;
    text.truncate(got);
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

// Writes a staging file of its own, flushes it, then puts it in place of `path` (FAT has no atomic replace: if the rename
// fails after the old file is gone, the text is in the staging file).
fn save(path: &str, text: &Buffer) -> Result<usize, String> {
    // A staging file of its own: name.tmp, else name.tmp1, …, never one that exists (175-APP-0035).
    let mut staged = None;
    for n in 0..100 {
        let name = if n == 0 { format!("{}.tmp", path) } else { format!("{}.tmp{}", path, n) };
        match File::open_mode(&name, fs::MODE_WRITE | fs::MODE_CREATE | fs::MODE_NEW) {
            Ok(file) => { staged = Some((file, name)); break; }
            Err(Error::Exists) => continue,
            Err(error) => return Err(describe(error)),
        }
    }
    let Some((mut file, temporary)) = staged else { return Err(format!("{}.tmp to {}.tmp99 all exist", path, path)) };
    let written = (|| -> Result<(), Error> {
        // A part at a time: no second copy of a large text is held.
        let mut part = vec![0u8; PART.min(text.len())];
        for at in (0..text.len()).step_by(PART) { let got = text.read(at, &mut part); file.write_at(at, &part[..got])?; }
        file.flush()
    })();
    drop(file);
    if let Err(error) = written { let _ = fs::remove(&temporary); return Err(describe(error)); }
    match fs::remove(path) {
        Ok(()) | Err(Error::NotFound) => {}
        Err(error) => { let _ = fs::remove(&temporary); return Err(describe(error)); }
    }
    fs::rename(&temporary, path).map_err(|error| format!("{} (the text is in {})", describe(error), temporary))?;
    Dir::root(fs::split(path).0).and_then(|root| root.flush()).map_err(describe)?;
    Ok(text.len())
}

fn main(info: &'static mind::BootInfo) {
    mind::about!("edit — text editor: UTF-8 text in Russian and English, files of up to 8 MiB, several at once.\nUsage: edit [file | directory/]   (without either: a new file on ram:)\nF1 keys, F2 save, Shift+F2 save as, F3 open another file, F4 the open files, F5 two panes, F6 the other pane, F7 find (a text or a regular expression), Shift+F7 next, Alt+F7 previous, Ctrl+F7 replace, F8 close, Shift+F3 find in the files of a directory, Alt+F3 the lines found, Alt+F8 go to line, F9 menu, F10 or Esc quit.\nThe other files are those of the first one's directory and the directories in it. Files on ram: and in data/ can be changed, others open read-only. Hold Shift, Ctrl or Alt to see what F1-F10 do with it.");
    let named = mind::process::args_str().trim();
    // The client's root is the file's directory, or the directory named.
    let root = if named.is_empty() { "ram:" } else { parent(named) };
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT { fs::use_scope(Endpoint(SLOT_FILE), root); }
    let path = if named.ends_with('/') { "" } else { named };
    let (text, read_only) = match load(path) {
        Ok(loaded) => loaded,
        Err(error) => { mind::println!("[EDIT] CANNOT OPEN {}", error); return; }
    };
    let Some(mut term) = Terminal::open(info, "edit") else { return };
    let mut editor = Editor::new(text, path, read_only);
    editor.root = String::from(root);
    editor.stop = edit::escaped;
    if named.ends_with('/') { match list(root) { Ok(entries) => editor.listed(root, entries), Err(error) => editor.refused(error) } }
    // The system clipboard where the shell lent it (000-APP-0032); else the editor keeps its own copy, as before.
    editor.system = mind::clipboard::client().is_some();
    mind::println!("[EDIT] READY {} RO={}", editor.status(), read_only as u8);
    // The mouse: the key bar's buttons, the menu, the text, the wheel (issue u013).
    mind::input::pointer(true);
    term.show_pointer(true);
    loop {
        editor.modifiers = mind::input::modifiers();
        let cursor = { let mut grid = term.grid(); editor.draw(&mut grid, &CLASSIC) };
        term.set_cursor(cursor);
        term.present();
        let input = if editor.busy() {
            // While files are searched keys are only looked at between its parts, and the screen is drawn every 100 ms.
            let since = mind::time::uptime_ms();
            while editor.busy() && mind::time::uptime_ms() - since < 100 { editor.work(&mut Disk); }
            if !editor.busy() { mind::println!("[EDIT] {}", editor.status()); }
            mind::input::read_key().map(KeyOrPointer::Key)
        } else {
            // Shift, Ctrl or Alt going down or up changes the key bar: drawn again.
            mind::input::wait_key_pointer_or_modifiers(editor.modifiers)
        };
        let Some(input) = input else { continue };
        let outcome = match input {
            KeyOrPointer::Key(key) => editor.key(key),
            KeyOrPointer::Pointer(p) => match editor.pointer(p.x, p.y, p.buttons, p.wheel) {
                Outcome::Ignored => continue, // moves of the mouse are not logged
                outcome => { mind::println!("[EDIT] POINTER {},{} BUTTONS={} WHEEL={}", p.x, p.y, p.buttons, p.wheel); outcome }
            },
        };
        let after = match outcome {
            Outcome::Copy(text) => {
                match core::str::from_utf8(&text).map_err(|_| mind::clipboard::Error::Invalid).and_then(mind::clipboard::copy) {
                    Ok(generation) => mind::println!("[EDIT] COPIED {} BYTES TO THE CLIPBOARD, GENERATION {}", text.len(), generation),
                    Err(error) => { mind::println!("[EDIT] NOT COPIED TO THE CLIPBOARD: {}", error.text()); editor.refused(String::from("Copied here only: the clipboard did not take it")); }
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
            Outcome::Save(path) => {
                let result = save(&path, &editor.file().buffer);
                match &result { Ok(bytes) => mind::println!("[EDIT] SAVED {} BYTES TO {}", bytes, path), Err(error) => mind::println!("[EDIT] NOT SAVED {}", error) }
                editor.saved(&path, result)
            }
            Outcome::Open(path) => {
                match load(&path) {
                    Ok((text, read_only)) => { mind::println!("[EDIT] OPENED {} BYTES OF {} RO={}", text.len(), path, read_only as u8); editor.open(text, &path, read_only); }
                    Err(error) => { mind::println!("[EDIT] CANNOT OPEN {}", error); editor.refused(error); }
                }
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
        mind::println!("[EDIT] {}", editor.status());
    }
    mind::println!("[EDIT] DONE");
}
