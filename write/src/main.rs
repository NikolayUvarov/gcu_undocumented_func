#![no_std]
#![no_main]
// write: an editor of documents (write::screen), in the console or in a wm window. It asks its launcher for its file
// (`REQUEST_FILE`), as `edit` does: a client confined to the file's directory (`ram:` without a file), and for the clipboard;
// for a directory of its own, where what was not saved is kept; and for a worker, which reads the files.
extern crate alloc;
mod glass;
mod reading;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::*;
use mind::apart::Bytes;
use mind::chooser::{parent, Entry};
use mind::fs::{self, Error, File};
use mind::input::{Input, Key, Pointer};
use mind::ipc::Endpoint;
use mind::own::{self, Directory};
use mind::staged::{self, describe};
use mind::tui::{Grid, CLASSIC};
use mind::unsaved::Kept;
use mind::waited::Seen;
use glass::Glass;
use write::doc::Document;
use write::files;
use write::paged::CELL;
use write::screen::{self, Outcome, Screen};

// A document takes 32 MiB at most (editing::ROOM), five times that while it is written with a copy of all of it kept and all
// of it changed; what else can be undone as much, and an .odt or .docx file up to 48 MiB with the 32 MiB of its text beside it.
mind::request!(REQUEST_FILE | REQUEST_CLIPBOARD | REQUEST_OWN, memory: 384, more: more::WORKER);
mind::entry!(main);

/// A document, what is said of it, and the file it is in.
struct Opened { document: Document, file: screen::File, said: String }

// The document in a file; one that is not there yet is a new one.
fn load(path: &str, seen: Seen) -> Result<Opened, String> {
    let wrong = |why: &str| format!("{}: {}", path, why);
    let stamp = own::stamp(path);
    let file = match File::open(path) {
        Err(Error::NotFound) => return Ok(Opened { document: Document::default(), file: screen::File { path: String::from(path), format: files::kind_of(path).map_err(wrong)?, read_only: false, stamp }, said: String::from("A new file") }),
        file => file.map_err(|error| wrong(&describe(error)))?,
    };
    let mut head = [0; 4];
    let got = file.read_at(0, &mut head).map_err(|error| wrong(&describe(error)))?;
    let limit = files::limit(&head[..got], path);
    if file.size() > limit { return Err(wrong(&format!("larger than {} MiB", limit >> 20))); }
    let mut bytes = Bytes::new(file.size()).ok_or_else(|| wrong("there is not enough memory for it"))?;
    let got = file.read_at(0, bytes.as_mut_slice()).map_err(|error| wrong(&describe(error)))?;
    if got != bytes.as_slice().len() { return Err(wrong("read in part only")); }
    let (document, charset) = reading::document(bytes, path, seen).map_err(|why| wrong(&why))?;
    let read_only = File::open_mode(path, fs::MODE_WRITE).is_err();
    let said = files::told(&document, charset);
    Ok(Opened { file: screen::File { path: String::from(path), format: document.source.format, read_only, stamp }, document, said })
}

fn save(path: &str, screen: &mut Screen) -> Result<usize, String> {
    let mut bytes = 0;
    for (path, picture) in screen.beside() {
        if let Err(error) = fs::mkdir(mind::chooser::parent(&path)) { if error != fs::Error::Exists { return Err(format!("the pictures' directory: {}", describe(error))); } }
        staged::write(&path, |file| file.write(picture).map(drop)).map_err(|why| format!("{path}: {why}"))?;
        mind::println!("[WRITE] PICTURE {} BYTES TO {}", picture.len(), path);
    }
    staged::replace(path, |file| screen.write(&mut |part| file.write(part).map(drop).map_err(describe)).map(|written| bytes = written)).map_err(|(why, _)| why)?;
    Ok(bytes)
}

// A picture beside the document, or so many of its first bytes; one that there is no memory for is none.
fn picture(path: &str, most: usize) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    let size = file.size().min(most);
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size).ok()?;
    bytes.resize(size, 0);
    let got = file.read_at(0, &mut bytes).ok()?;
    bytes.truncate(got);
    Some(bytes)
}

// The local date and the second of the day, for what a file says of itself.
fn now() -> files::When { mind::rtc::local_date_time() }

fn list(dir: &str) -> Result<Vec<Entry>, String> {
    let mut names = Vec::new();
    fs::list(dir, |e| if let Ok(name) = core::str::from_utf8(e.name) { if name != "." && name != ".." { names.push(Entry { name: String::from(name), dir: e.is_dir }); } }).map_err(|error| format!("{}: {}", dir, describe(error)))?;
    Ok(names)
}

// What the user does next.
enum Came { Key(Key), Pointer(Pointer), /** The window was closed (000-APP-0323). */ Close }
// A little of what is to be kept for a crash.
fn keep(screen: &mut Screen, own: &mut Option<Directory>) -> Kept {
    let kept = match own { Some(own) => screen.keep(mind::time::uptime_ms(), own), None => Kept { shown: screen.asks_name(), ..Kept::default() } };
    for told in &kept.told { mind::println!("[WRITE] {}", told); }
    if kept.shown { mind::println!("[WRITE] {}", screen.status()); }
    kept
}

// Whether Esc was pressed: going through a long document is given up. Other keys pressed meanwhile are dropped.
fn escaped() -> bool { mind::input::read_key().is_some_and(|key| key.is_escape()) }

// Without a new picture no longer than this, while keys wait that need none (000-APP-0392).
const HURRY_MS: usize = 100;

fn came() -> Option<Came> {
    while let Some(input) = mind::input::read_input() {
        match input { Input::Key(event) => if let Some(key) = Key::from_event(event.to_word()) { return Some(Came::Key(key)); }, Input::Pointer(pointer) => return Some(Came::Pointer(pointer)) }
    }
    None
}

// So long pages are made while nothing else is done before it is looked what is to be kept.
const WORKS_MS: usize = 500;

// None: something else is to be drawn again, and what `says` has is to be told then.
fn next(screen: &mut Screen, own: &mut Option<Directory>, says: &mut Option<&'static str>) -> Option<Came> {
    let mut since = mind::time::uptime_ms();
    loop {
        if let Some(input) = came() { return Some(input); }
        if mind::windowed::closing() { return Some(Came::Close); }
        if mind::input::modifiers() != screen.modifiers || mind::windowed::resize_pending() { return None; }
        // The pages of a long document are made one by one while the user does nothing.
        let works = screen.works();
        if works == Some(true) { *says = Some(""); return None; }
        if works.is_some() && mind::time::uptime_ms().saturating_sub(since) < WORKS_MS { continue; }
        since = mind::time::uptime_ms();
        let kept = keep(screen, own);
        if kept.shown { return None; }
        if works.is_none() && kept.again != Some(0) { mind::time::sleep(kept.again.map_or(1000, |ms| ms.min(1000))); }
    }
}

fn main(info: &'static mind::BootInfo) {
    reading::serve();
    mind::about!("write — an editor of documents: headings, lists, tables, notes, links and words in their looks, seen as they are and kept as .docx, as Word has them, .odt, OpenDocument, or .md, Markdown, with copies as .pdf and .html; it opens web pages, .html, too.\nUsage: write [file.docx | file.odt | file.md | file.html | directory/]   (without either: a new document on ram:)\nKeys: F1 help, F2 looks, F3 open, F4 save (Shift+F4: under another name), F5 headings, F6 kind of paragraph, F7 find, Ctrl+F7 replace, F8 link, F9 menu, F10 quit; Ctrl+B bold, Ctrl+I italic, Ctrl+L list, Ctrl+U undo.\nIn the shell `write FILE TEXT` is a command of its own: it puts a line of text in a file.");
    let named = mind::process::args_str().trim();
    // The client's root is the file's directory, or the directory named.
    let root = if named.is_empty() { "ram:" } else { parent(named) };
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT { fs::use_scope(Endpoint(SLOT_FILE), root); }
    // In a window it is there from the beginning; on the screen a file that is not read at once shows itself.
    let (mut glass, mut term, mut refused, mut closed) = (if mind::windowed::requested() { Glass::open(info) } else { None }, None, None, false);
    let first = if named.is_empty() || named.ends_with('/') { None } else {
        let mut below = |grid: &mut Grid| grid.clear(CLASSIC.panel);
        let seen = match &mut glass { Some(glass) => Seen::Over(&mut glass.term, &mut below, &mut closed), None => Seen::Late(&mut term, info) };
        match load(named, seen) { Ok(opened) => Some(opened), Err(error) => {
                mind::println!("[WRITE] CANNOT OPEN {}", error);
                // In a console that is said; a window says why there is nothing in it.
                if !mind::windowed::requested() && !mind::windowed::active() { return; }
                refused = Some(error);
                None
            }
        }
    };
    let Some(mut glass) = glass.or_else(|| term.map(|term| Glass::with(term, info, false))).or_else(|| Glass::open(info)) else { return };
    glass.again();
    let mut screen = Screen::new(Document::default());
    (screen.canvas, screen.window) = (true, glass.windowed());
    screen.root = String::from(root);
    (screen.load, screen.stop) = (picture, escaped);
    if let Some(opened) = first { screen.opened(opened.document, opened.file, opened.said); }
    if let Some(error) = refused { screen.refused(error); }
    if named.ends_with('/') { match list(root) { Ok(names) => screen.listed(root, names), Err(error) => screen.refused(error) } }
    screen.system = mind::clipboard::client().is_some();
    let mut own = Directory::open();
    screen.keeps_as(Directory::writer());
    // The settings are read, and what was not saved last time is looked for.
    keep(&mut screen, &mut own);
    mind::input::pointer(true);
    // A closed window does not end it before it asked about a changed document.
    mind::windowed::closes_itself();
    // The state is told once it is on the screen: where the pages are is known then.
    let mut says = Some("READY ");
    // What came and waits for a picture first; since when the last one is seen, while only keys followed that need none.
    let (mut ahead, mut seen) = (None, None);
    loop {
        if closed && !screen.waits() { closed = false; mind::windowed::stays(); mind::println!("[WRITE] STAYS"); }
        screen.modifiers = mind::input::modifiers();
        screen.now = now();
        // Letters that wait already are taken together: on a slow machine a picture takes longer than a key.
        if seen.is_some_and(|since| mind::time::uptime_ms().saturating_sub(since) < HURRY_MS) && ahead.is_none() { ahead = came(); }
        let input = match ahead.take() {
            Some(Came::Key(key)) if seen.is_some() && screen.hurries(key) => Came::Key(key),
            held => {
                glass.resized();
                let cursor = screen.draw(&mut glass.term.grid(), &CLASSIC);
                glass.term.set_cursor(cursor);
                // Without memory for the pages the text is seen.
                if !glass.present(&mut screen) { (screen.canvas, ahead) = (false, held); continue; }
                if let Some(word) = says.take() {
                    mind::println!("[WRITE] {}{}", word, screen.status());
                    // A record of the document is offered before the next key.
                    if screen.asks_kept() { keep(&mut screen, &mut own); ahead = held; continue; }
                }
                seen = Some(mind::time::uptime_ms());
                // Shift, Ctrl or Alt going down or up changes the key bar: drawn again.
                match held.or_else(|| next(&mut screen, &mut own, &mut says)) { Some(input) => input, None => continue }
            }
        };
        if !matches!(&input, Came::Key(key) if screen.hurries(*key)) { seen = None; }
        let outcome = match input {
            Came::Close => { closed = true; mind::println!("[WRITE] ITS WINDOW IS CLOSED"); screen.closes() }
            Came::Key(key) => screen.key(key),
            Came::Pointer(p) => {
                let (x, y) = glass.at(&p);
                match screen.pointer_dot((x, y), p.buttons, p.wheel, p.across) {
                    Outcome::Ignored => continue, // moves of the mouse are not logged
                    outcome => { mind::println!("[WRITE] POINTER {},{} BUTTONS={} WHEEL={}", x / CELL.0, y / CELL.1, p.buttons, p.wheel); outcome }
                }
            }
        };
        let after = match outcome {
            Outcome::Save { path, sure } => {
                if screen.asks_first(&path, sure, own::stamp(&path)) { Outcome::Redraw } else {
                    let result = save(&path, &mut screen);
                    match &result { Ok(bytes) => mind::println!("[WRITE] SAVED {} BYTES TO {}", bytes, path), Err(error) => mind::println!("[WRITE] NOT SAVED {}", error) }
                    screen.saved(result)
                }
            }
            outcome => outcome,
        };
        // What was to follow a saved document: another one, or the end.
        match after {
            Outcome::Quit => break,
            Outcome::Open(path) => match { glass.lends(); let opened = load(&path, Seen::Over(&mut glass.term, &mut |grid| { screen.draw(grid, &CLASSIC); }, &mut closed)); glass.again(); opened } {
                Ok(opened) => { mind::println!("[WRITE] OPENED {} PARAGRAPHS OF {} RO={}", opened.document.paragraphs.len(), path, opened.file.read_only as u8); screen.opened(opened.document, opened.file, opened.said); }
                Err(error) => { mind::println!("[WRITE] CANNOT OPEN {}", error); screen.refused(error); }
            },
            Outcome::List(dir) => match list(&dir) {
                Ok(names) => { mind::println!("[WRITE] {} NAMES IN {}", names.len(), dir); screen.listed(&dir, names); }
                Err(error) => { mind::println!("[WRITE] CANNOT LIST {}", error); screen.refused(error); }
            },
            Outcome::Copy(text) => match mind::clipboard::copy(&text) {
                Ok(generation) => mind::println!("[WRITE] COPIED {} BYTES TO THE CLIPBOARD, GENERATION {}", text.len(), generation),
                Err(error) => { mind::println!("[WRITE] NOT COPIED TO THE CLIPBOARD: {}", error.text()); screen.refused(format!("Copied here only: {}", error.text())); }
            },
            Outcome::Paste => match mind::clipboard::paste() {
                Ok(text) => { mind::println!("[WRITE] PASTED {} BYTES FROM THE CLIPBOARD", text.len()); screen.pasted(Some(&text)); }
                Err(error) => { mind::println!("[WRITE] NOT PASTED FROM THE CLIPBOARD: {}", error.text()); screen.pasted(None); }
            },
            Outcome::Redraw | Outcome::Ignored | Outcome::Save { .. } => {}
        }
        let file = &mut screen.file;
        if file.stamp.is_none() && !file.path.is_empty() { file.stamp = own::stamp(&file.path); }
        says = Some("");
    }
    if let Some(own) = &mut own { screen.leave(own); }
    mind::println!("[WRITE] DONE");
}
