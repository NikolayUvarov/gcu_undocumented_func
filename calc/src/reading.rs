//! Files read by a worker (259-APP-0335, MC-11.11): it has a file's bytes and nothing else of calc's. What it answers is
//! checked (calc::wire), and while it reads it can be stopped.
use alloc::format;
use alloc::string::String;
use calc::csv::Reading;
use calc::files::{self, name_of, Opened, Parsed};
use calc::screen::Screen;
use calc::text_form::SHOWN;
use calc::value::Locale;
use calc::waiting::{Waiting, LATE_MS};
use calc::wire::{self, Ask};
use mind::apart::{self, Bytes, Lost, Reader};
use mind::input::{Input, Key};
use mind::sys::Error;
use mind::tui::{Terminal, CLASSIC};
use mind::BootInfo;

// How often the user is asked while a file is read.
const TURN_MS: u32 = 50;

struct Read(wire::Answer);
impl apart::Answer for Read {
    fn length(&self) -> usize { wire::length(&self.0) }
    fn put(&self, out: &mut [u8]) { wire::put(&self.0, out) }
}

/// At the start of `main`: a worker lives and ends here.
pub fn serve() {
    apart::serve(|question, bytes| {
        let Ask { first, locale, reading } = Ask::of_word(question);
        Read(if first { files::first(bytes, locale, reading, SHOWN as u32) } else { files::parse(bytes, locale, reading) })
    })
}

/// Where it is seen that a file is read.
pub enum Seen<'a> {
    /// Nowhere: a script waits.
    No,
    /// In a terminal that is opened if it takes long: the sheet is not there yet.
    Late(&'a mut Option<Terminal>, &'static BootInfo),
    /// Over the sheet; the last says that the window was closed meanwhile.
    Over(&'a mut Terminal, &'a mut Screen, &'a mut bool),
}

/// All of the book in a file's bytes.
pub fn book(bytes: &Bytes, path: &str, read_only: bool, locale: Locale, reading: Reading, seen: Seen) -> Result<Opened, String> {
    read(bytes, path, Ask { first: false, locale, reading }, seen).map(|parsed| parsed.of(path, read_only))
}
/// The first rows of a text.
pub fn first(bytes: &Bytes, path: &str, locale: Locale, reading: Reading, seen: Seen) -> Result<Parsed, String> { read(bytes, path, Ask { first: true, locale, reading }, seen) }

fn read(bytes: &Bytes, path: &str, ask: Ask, mut seen: Seen) -> Result<Parsed, String> {
    let mut reader = Reader::start(bytes, ask.word()).map_err(why)?;
    let since = mind::time::uptime_ms();
    let (mut waiting, mut drawn) = (Waiting::default(), None);
    let answer = loop {
        if let Some(answer) = reader.wait(if let Seen::No = seen { 0 } else { TURN_MS }) { break answer.map_err(why)?; }
        let passed = mind::time::uptime_ms().saturating_sub(since);
        if passed < LATE_MS || matches!(seen, Seen::No) { continue; }
        // The terminal may be of another size since.
        let turn = (passed / 1000, mind::windowed::resize_pending());
        if drawn != Some((turn.0, false)) || turn.1 { show(&mut seen, &mut waiting, name_of(path), turn.0, reader.pid()); drawn = Some((turn.0, false)); }
        if stopped(&waiting, &mut seen) { return Err(String::from("reading it was stopped")); }
    };
    drop(reader);
    wire::take(answer.as_slice(), ask.locale)
}

fn why(lost: Lost) -> String {
    match lost {
        Lost::None(Error::Rights) => String::from("calc reads files in a worker, and may start none here"),
        Lost::None(error) => format!("no worker could be started to read it: {:?}", error),
        Lost::Memory => String::from("there is not enough memory to read it"),
        Lost::Broken(exit) => { mind::println!("[CALC] READER ENDED: {:?}", exit); String::from("its reader broke off: it is damaged, or too large") }
    }
}

fn show(seen: &mut Seen, waiting: &mut Waiting, name: &str, seconds: usize, pid: u64) {
    let term = match seen {
        Seen::No => return,
        Seen::Late(term, info) => {
            if term.is_none() {
                **term = Terminal::open(info, "calc");
                mind::input::pointer(true);
                if let Some(term) = term { term.show_pointer(true); }
            }
            let Some(term) = term else { return };
            term.clear(CLASSIC.panel);
            term
        }
        Seen::Over(term, screen, _) => { let _ = screen.draw(&mut term.grid(), &CLASSIC); &mut **term }
    };
    waiting.draw(&mut term.grid(), name, seconds, &CLASSIC);
    term.set_cursor(None);
    term.present();
    mind::println!("[CALC] READING {} FOR {} S BY PID={}", name, seconds, pid);
}

fn stopped(waiting: &Waiting, seen: &mut Seen) -> bool {
    while let Some(input) = mind::input::read_input() {
        if match input { Input::Key(event) => Key::from_event(event.to_word()).is_some_and(|key| waiting.key(key)), Input::Pointer(p) => p.buttons != 0 && waiting.press(p.x, p.y) } { return true; }
    }
    if let Seen::Over(_, _, closed) = seen { if mind::windowed::closing() { **closed = true; } return **closed; }
    false
}
