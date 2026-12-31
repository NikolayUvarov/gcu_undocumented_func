#![no_std]
#![no_main]
// calc: a spreadsheet (calc::screen), in the console or in a wm window. It asks its launcher for its file (`REQUEST_FILE`),
// as `edit` does: a client confined to the file's directory (`ram:` without a file), for the clipboard, and for a directory
// of its own, where what was not saved is kept. With `--line` after the file it has no screen (calc::script). A file is read
// by a worker (reading.rs).
extern crate alloc;
mod reading;
mod windows;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use calc::book::Book;
use calc::chooser::{parent, Entry};
use calc::dates;
use calc::csv::Reading;
use calc::files::{self, File as Own, Opened};
use calc::formula::At;
use calc::screen::{Outcome, Screen};
use calc::script::{self, Job, What};
use calc::value::Locale;
use calc::work::Work;
use mind::abi::*;
use mind::apart::Bytes;
use mind::fs::{self, Error, File};
use mind::input::{Input, Key, Pointer};
use mind::ipc::Endpoint;
use mind::own::{self, Directory};
use mind::staged::{self, describe};
use mind::tui::{Terminal, CLASSIC};
use mind::unsaved::Kept;
use mind::waited::Seen;

// A million cells take 80 to 130 MiB, and as much once more while another file is opened; what can be undone 32 MiB, and a
// change of 300 000 cells 60 MiB while it is made; what is kept of a book for a crash 16 MiB (unsaved::MOST).
mind::request!(REQUEST_FILE | REQUEST_CLIPBOARD | REQUEST_LINE | REQUEST_OWN, memory: 320, more: more::WORKER);
mind::entry!(main);

/// Now in days since 30 December 1899, local time; 0 without a clock.
fn now() -> f64 { mind::rtc::local_now().map_or(0.0, |(days, seconds)| (days as i64 + dates::YEAR_2000) as f64 + seconds as f64 / 86_400.0) }

/// The day and the time now, for an archive.
fn stamp() -> Option<((u32, u32, u32), u32)> {
    let (days, seconds) = mind::rtc::local_now()?;
    let (year, month, day) = dates::date(days as i64 + dates::YEAR_2000);
    Some(((year as u32, month as u32, day as u32), seconds as u32))
}

// A file's bytes.
fn bytes_of(path: &str) -> Result<Bytes, String> {
    let wrong = |why: &str| format!("{}: {}", path, why);
    let file = File::open(path).map_err(|error| wrong(&describe(error)))?;
    if file.size() > files::LIMIT { return Err(wrong(&format!("larger than {} MiB", files::LIMIT >> 20))); }
    let mut bytes = Bytes::new(file.size()).ok_or_else(|| wrong("there is not enough memory to read it"))?;
    let got = file.read_at(0, bytes.as_mut_slice()).map_err(|error| wrong(&describe(error)))?;
    if got != file.size() { return Err(wrong("read in part only")); }
    Ok(bytes)
}

// The book in a file; a file that is not there yet is a new book, a directory is no book.
fn load(path: &str, locale: Locale, seen: Seen) -> Result<Opened, String> {
    if let Err(Error::NotFound) = File::open(path) {
        let book = Book::new("Sheet1", locale);
        let at = At { sheet: book.sheets()[0], column: 0, row: 0 };
        return Ok(Opened { book, at, file: Own::new(path, locale), said: String::from("A new file") });
    }
    read(path, locale, Reading::default(), seen)
}
fn read(path: &str, locale: Locale, reading: Reading, seen: Seen) -> Result<Opened, String> { book(&bytes_of(path)?, path, locale, reading, seen).map_err(|why| format!("{}: {}", path, why)) }
fn book(bytes: &Bytes, path: &str, locale: Locale, reading: Reading, seen: Seen) -> Result<Opened, String> {
    let read_only = File::open_mode(path, fs::MODE_WRITE).is_err();
    reading::book(bytes, path, read_only, locale, reading, seen)
}

fn save(path: &str, bytes: &[u8]) -> Result<usize, String> {
    if bytes.len() > files::LIMIT { return Err(format!("it would be larger than the {} MiB calc reads", files::LIMIT >> 20)); }
    staged::write(path, |file| file.write_at(0, bytes).map(drop))?;
    Ok(bytes.len())
}

fn list(dir: &str) -> Result<Vec<Entry>, String> {
    let mut names = Vec::new();
    fs::list(dir, |e| if let Ok(name) = core::str::from_utf8(e.name) { if name != "." && name != ".." { names.push(Entry { name: String::from(name), dir: e.is_dir }); } }).map_err(|error| format!("{}: {}", dir, describe(error)))?;
    Ok(names)
}

// What a script asked for. 0: done; 1: an error is among the values; 2: it could not be done.
fn without_screen(job: Job) -> Result<u32, String> {
    let Opened { mut book, at, file, .. } = read(&job.file, Locale::default(), job.reading, Seen::No)?;
    book.refresh(now());
    let sheet = script::sheet_of(&book, job.sheet.as_deref())?;
    match job.what {
        What::Values(asked) => {
            let (text, failed) = script::values(&mut book, sheet, &asked)?;
            mind::process::log(text.as_bytes());
            return Ok(failed as u32);
        }
        What::Sheets => mind::process::log(script::sheets(&book).as_bytes()),
        // Those of all sheets if none is named.
        What::Charts => mind::process::log(script::charts(&book, job.sheet.as_ref().map(|_| sheet)).as_bytes()),
        What::Chart(name) => mind::process::log(script::chart(&book, job.sheet.as_ref().map(|_| sheet), &name)?.as_bytes()),
        What::Print(manner) => mind::process::log(&calc::csv::write(&book, sheet, manner)),
        What::Save(path, kind) => {
            let at = if sheet == at.sheet { at } else { At { sheet, column: 0, row: 0 } };
            let bytes = save(&path, &files::write(&book, at, kind, stamp())).map_err(|why| format!("{}: {}", path, why))?;
            mind::println!("{}: {} bytes", path, bytes);
            for lost in file.left_in_words().into_iter().chain(files::lost(&book, sheet, kind)) { mind::println!("not in it: {}", lost); }
        }
    }
    Ok(0)
}

// What the user does next.
enum Came { Key(Key), Pointer(Pointer), /** The window was closed (000-APP-0323). */ Close }
// A little of what is to be kept for a crash.
fn keep(screen: &mut Screen, own: &mut Option<Directory>) -> Kept {
    let kept = own.as_mut().map(|own| screen.keep(mind::time::uptime_ms(), own)).unwrap_or_default();
    for told in &kept.told { mind::println!("[CALC] {}", told); }
    if kept.shown { mind::println!("[CALC] {}", screen.status()); }
    kept
}
// None: something else is to be drawn again. With charts beside it their windows are looked at too.
fn next(screen: &mut Screen, charts: &mut windows::Windows, own: &mut Option<Directory>) -> Option<Came> {
    let alone = charts.is_empty();
    loop {
        if !alone { charts.turn(screen); }
        while let Some(input) = mind::input::read_input() {
            match input { Input::Key(event) => if let Some(key) = Key::from_event(event.to_word()) { return Some(Came::Key(key)); }, Input::Pointer(pointer) => return Some(Came::Pointer(pointer)) }
        }
        if mind::windowed::closing() { return Some(Came::Close); }
        if charts.is_empty() != alone || mind::input::modifiers() != screen.modifiers || mind::windowed::resize_pending() { return None; }
        let kept = keep(screen, own);
        if kept.shown { return None; }
        let pause = if alone { 1000 } else { charts.pause() };
        if kept.again != Some(0) { mind::time::sleep(kept.again.map_or(pause, |ms| ms.min(pause))); }
    }
}

fn main(info: &'static mind::BootInfo) {
    reading::serve();
    mind::about!("calc — a spreadsheet: numbers, dates, texts and formulas with 138 functions, on several sheets.\nUsage: calc [file.ods | file.xlsx | file.csv | directory/]   (without either: a new book on ram:)\nWithout a screen, for scripts: calc file --line [--sheet name] and then cells, ranges, names or \"=formulas\", whose values are printed (it ends with 1 if one is an error); or --sheets, their names; --charts, those of its charts, and --chart name, one as bars of text; --to csv or --to tsv, a sheet as text; --to name.xlsx, the book as another file beside it. How a text file is read, where it is not as it looks: --separator semicolon, --encoding cp866, --decimal comma, --dates day.\nType into a cell, or a formula after =; Enter goes down, Tab right. F1 keys, F2 edit the cell, F3 open, F4 save, Shift+F4 save as, F5 go to, F6 next sheet, F7 find, Ctrl+F7 replace, F8 numbers and dates, F9 menu, F10 quit, F11 charts; Ctrl+C, Ctrl+X, Ctrl+V copy, cut, paste; Ctrl+U undo, Ctrl+Y redo; Ctrl+D, Ctrl+R fill down, right; Ctrl+L, Alt+Down filter.");
    let args = mind::process::args_str().trim();
    let job = script::read(args);
    let named = match &job { Some(Ok(job)) => job.file.as_str(), Some(Err(_)) => "", None => args };
    // The client's root is the file's directory, or the directory named.
    let root = if named.is_empty() { "ram:" } else { parent(named) };
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT { fs::use_scope(Endpoint(SLOT_FILE), root); }
    if let Some(job) = job.clone() {
        match job.and_then(without_screen) { Ok(code) => mind::process::exit_with(code), Err(why) => { mind::println!("ERROR: {}", why); mind::process::exit_with(2) } }
    }
    let (mut term, mut refused) = (None, None);
    let first = if named.is_empty() || named.ends_with('/') { None } else {
        match load(named, Locale::default(), Seen::Late(&mut term, info)) { Ok(opened) => Some(opened), Err(error) => {
                mind::println!("[CALC] CANNOT OPEN {}", error);
                // In a console that is said; a window says why there is nothing in it.
                if !mind::windowed::requested() && !mind::windowed::active() { return; }
                refused = Some(error);
                None
            }
        }
    };
    let Some(mut term) = term.or_else(|| Terminal::open(info, "calc")) else { return };
    let mut screen = Screen::new(Work::new(Book::new("Sheet1", Locale::default())));
    screen.root = String::from(root);
    if let Some(opened) = first { screen.opened(opened); }
    if let Some(error) = refused { screen.refused(error); }
    if named.ends_with('/') { match list(root) { Ok(names) => screen.listed(root, names), Err(error) => screen.refused(error) } }
    screen.system = mind::clipboard::client().is_some();
    screen.time(now());
    let mut own = Directory::open();
    screen.keeps_as(Directory::writer());
    mind::println!("[CALC] READY {}", screen.status());
    mind::input::pointer(true);
    term.show_pointer(true);
    let mut charts = windows::Windows::new((info.width, info.height));
    // A closed window does not end it before it asked about a changed book.
    mind::windowed::closes_itself();
    // Closed since its last answer: while a file was read.
    let (mut closed, mut meanwhile) = (false, false);
    // The text that is being asked how to read.
    let mut text: Option<Bytes> = None;
    loop {
        let file = &mut screen.file;
        if file.stamp.is_none() && !file.path.is_empty() { file.stamp = own::stamp(&file.path); }
        if !screen.asks_how() { text = None; }
        if closed && !screen.waits() { closed = false; mind::windowed::stays(); mind::println!("[CALC] STAYS"); }
        screen.modifiers = mind::input::modifiers();
        if screen.ask_time { screen.time(now()); }
        let cursor = { let mut grid = term.grid(); screen.draw(&mut grid, &CLASSIC) };
        term.set_cursor(cursor);
        term.present();
        // What was not saved of the book last time is offered before the next key.
        if screen.asks_kept() && keep(&mut screen, &mut own).shown { continue; }
        // Shift, Ctrl or Alt going down or up changes the key bar: drawn again.
        let Some(input) = (if core::mem::take(&mut meanwhile) { Some(Came::Close) } else { next(&mut screen, &mut charts, &mut own) }) else { continue };
        let outcome = match input {
            Came::Close => { closed = true; mind::println!("[CALC] ITS WINDOW IS CLOSED"); screen.closes() }
            Came::Key(key) => screen.key(key),
            Came::Pointer(p) => match screen.pointer(p.x, p.y, p.buttons, p.wheel, p.across) {
                Outcome::Ignored => continue, // moves of the mouse are not logged
                outcome => { mind::println!("[CALC] POINTER {},{} BUTTONS={} WHEEL={}", p.x, p.y, p.buttons, p.wheel); outcome }
            },
        };
        let after = match outcome {
            Outcome::Save { path, sure } => {
                if screen.asks_first(&path, sure, own::stamp(&path)) { Outcome::Redraw } else {
                    let result = save(&path, &screen.bytes(stamp()));
                    match &result { Ok(bytes) => mind::println!("[CALC] SAVED {} BYTES TO {}", bytes, path), Err(error) => mind::println!("[CALC] NOT SAVED {}", error) }
                    screen.saved(result)
                }
            }
            outcome => outcome,
        };
        // What was to follow a saved book: another one, or the end.
        match after {
            Outcome::Quit => break,
            Outcome::Open(path) => match load(&path, screen.work.book.locale, Seen::Over(&mut term, &mut |grid| { screen.draw(grid, &CLASSIC); }, &mut meanwhile)) {
                Ok(opened) => { mind::println!("[CALC] OPENED {} CELLS OF {} RO={}", opened.book.cells(), path, opened.file.read_only as u8); screen.opened(opened); }
                Err(error) => { mind::println!("[CALC] CANNOT OPEN {}", error); screen.refused(error); }
            },
            Outcome::Read(path) => match bytes_of(&path) {
                Ok(bytes) => {
                    mind::println!("[CALC] {} BYTES OF {} TO BE READ ANOTHER WAY", bytes.as_slice().len(), path);
                    let (locale, reading) = (screen.work.book.locale, screen.reading());
                    let first = reading::first(&bytes, &path, locale, reading, Seen::Over(&mut term, &mut |grid| { screen.draw(grid, &CLASSIC); }, &mut meanwhile));
                    screen.text(first);
                    text = Some(bytes);
                }
                Err(error) => screen.refused(error),
            },
            Outcome::First(reading) => if let Some(bytes) = &text {
                let (path, locale) = (screen.file.path.clone(), screen.work.book.locale);
                let first = reading::first(bytes, &path, locale, reading, Seen::Over(&mut term, &mut |grid| { screen.draw(grid, &CLASSIC); }, &mut meanwhile));
                screen.first(first);
            },
            Outcome::ReadSo(reading) => if let Some(bytes) = &text {
                let (path, locale) = (screen.file.path.clone(), screen.work.book.locale);
                match book(bytes, &path, locale, reading, Seen::Over(&mut term, &mut |grid| { screen.draw(grid, &CLASSIC); }, &mut meanwhile)) { Ok(opened) => screen.opened(opened), Err(error) => screen.refused(error) }
            },
            Outcome::List(dir) => match list(&dir) {
                Ok(names) => { mind::println!("[CALC] {} NAMES IN {}", names.len(), dir); screen.listed(&dir, names); }
                Err(error) => { mind::println!("[CALC] CANNOT LIST {}", error); screen.refused(error); }
            },
            Outcome::Chart(id) => if !charts.show(id, &screen) { screen.show_chart(id); },
            Outcome::Copy(text) => match mind::clipboard::copy(&text) {
                Ok(generation) => mind::println!("[CALC] COPIED {} BYTES TO THE CLIPBOARD, GENERATION {}", text.len(), generation),
                Err(error) => { mind::println!("[CALC] NOT COPIED TO THE CLIPBOARD: {}", error.text()); screen.refused(format!("Copied here only: {}", error.text())); }
            },
            Outcome::Paste => match mind::clipboard::paste() {
                Ok(text) => { mind::println!("[CALC] PASTED {} BYTES FROM THE CLIPBOARD", text.len()); screen.pasted(Some(&text)); }
                Err(error) => { mind::println!("[CALC] NOT PASTED FROM THE CLIPBOARD: {}", error.text()); screen.pasted(None); }
            },
            Outcome::Redraw | Outcome::Ignored | Outcome::Save { .. } => {}
        }
        mind::println!("[CALC] {}", screen.status());
    }
    if let Some(own) = &mut own { screen.leave(own); }
    mind::println!("[CALC] DONE");
}
