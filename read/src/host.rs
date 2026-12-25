//! The program itself (266-APP-0337): it has the files, the window, the keys and what is kept of each text, and starts a
//! worker for each text, and one for the list of those read before, which reads and draws (`desk`). What that asks for is
//! checked as a file is: it may draw in the window, be told the keys, and keep the record of its own text.
use crate::canvas::{Canvas, Frame, BAR, GROUND, LINE, TEXT};
use crate::desk::WORDS;
use crate::keep::{self, Kept};
use crate::looks::{self, Looks};
use crate::wire::{self, line, packed, Call, End, Event, What};
use crate::{pdf, title};
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, POINTER_LEFT};
use mind::apart::{Bytes, Lent, Lost, Worker, INPUT};
use mind::fs::{own, File};
use mind::input::Input;
use mind::ipc::{self, Message};
use mind::keys::{Code, Key};

/// The largest text taken: it is held whole.
pub const LARGEST: usize = 32 << 20;
/// The largest PDF file: scanned books are large, and nothing of one is held twice.
const LARGEST_PDF: usize = 128 << 20;
/// A record of a text, at most.
const RECORD: usize = 64 * 1024;
/// So much of a file is read at a time.
const PIECE: usize = 256 * 1024;
/// What takes so long is said to be done, and can be stopped; how often that is said anew.
const SILENT_MS: usize = 1000;
const TOLD_MS: usize = 500;
/// How long its calls are waited for at a time.
const TURN_MS: u32 = 50;
/// The most characters of a line for the log, and of a title.
const SAID: usize = 1000;
const TITLE: usize = 200;

const STOPPED: &str = "reading it was stopped";

/// How a text was left.
enum Left { Closed, /** For the texts read before, and why. */ Shelf(String), Take(String), /** It is no text that can be read. */ Refused(String) }

/// The program, from its start to its end.
pub fn run(boot: &'static BootInfo) {
    let path = String::from(mind::process::args_str().trim());
    let windowed = mind::windowed::requested();
    let mut program = Program { boot, canvas: None, looks: looks(), events: VecDeque::new(), held: false, records: Vec::new() };
    let mut left = if path.is_empty() { Left::Shelf(String::new()) } else { program.text(&path) };
    // Where nothing was shown yet, the one who asked for the text is told in the console.
    if matches!(left, Left::Refused(_)) && !windowed && program.canvas.is_none() { mind::process::exit_with(1); }
    loop {
        left = match left {
            Left::Closed => break,
            Left::Shelf(said) | Left::Refused(said) => program.shelf(&said),
            Left::Take(path) => program.text(&path),
        };
    }
    mind::input::pointer(false);
    mind::println!("[READ] DONE");
}

// What is kept of a text; a program run by its path has no directory for it.
fn record(name: &str) -> Option<Kept> {
    if !own::given() { return None; }
    let mut text = alloc::vec![0u8; RECORD];
    let size = own::read(name, &mut text).ok()?;
    match Kept::read(&text[..size]) { Ok(kept) => Some(kept), Err(_) => { mind::println!("[READ] {} IS DAMAGED AND LEFT OUT", name); None } }
}

fn records() -> Vec<(String, Kept)> {
    let mut names = Vec::new();
    let _ = own::list(|entry| if !entry.is_dir && entry.name_str().ends_with(".json") { names.push(String::from(entry.name_str())); });
    let mut all: Vec<(String, Kept)> = names.into_iter().filter_map(|name| record(&name).map(|kept| (name, kept))).collect();
    all.sort_by(|a, b| b.1.seen.cmp(&a.1.seen));
    all
}

// When a text is opened its record becomes the latest, and the oldest are left out past the most there may be.
fn latest(name: &str) -> u64 {
    let all = records();
    for (old, _) in all.iter().filter(|one| one.0 != name).skip(keep::TEXTS - 1) { let _ = own::remove(old); }
    mind::rtc::unix_time().unwrap_or(0).max(all.iter().map(|one| one.1.seen).max().unwrap_or(0) + 1)
}

fn store(name: &str, text: &str) -> bool { own::given() && own::write(name, text.as_bytes()).map_err(|error| mind::println!("[READ] {} IS NOT WRITTEN: {:?}", name, error)).is_ok() }

// How pages look, as they were last set.
fn looks() -> Looks {
    let mut text = [0u8; 512];
    if !own::given() { return Looks::default(); }
    let Ok(size) = own::read(looks::FILE, &mut text) else { return Looks::default() };
    Looks::read(&text[..size]).unwrap_or_else(|_| { mind::println!("[READ] {} IS DAMAGED AND LEFT OUT", looks::FILE); Looks::default() })
}

struct Program { boot: &'static BootInfo, canvas: Option<Canvas>, looks: Looks, /** What came while a worker was at work. */ events: VecDeque<Input>, /** The last event of the pointer had a button held. */ held: bool, records: Vec<(String, Kept)> }

impl Program {
    /// Reads a text until it is left.
    fn text(&mut self, path: &str) -> Left {
        let refused = |why: String| { mind::println!("[READ] {}: {}", path, why.to_uppercase()); Left::Refused(format!("{}: {}", title(path), why)) };
        let bytes = match self.bytes(path) { Ok(bytes) => bytes, Err(why) => return refused(why) };
        let name = keep::name(bytes.as_slice());
        let mut kept = record(&name).unwrap_or_default();
        kept.path = String::from(path);
        let left = self.work(wire::TEXT, bytes, &kept.text(), Some((&name, kept)));
        match left { Ok(Left::Refused(why)) | Err(why) => refused(why), Ok(left) => left }
    }

    // A file's bytes; reading many takes long, and can be stopped.
    fn bytes(&mut self, path: &str) -> Result<Bytes, String> {
        let failed = |error| match error { mind::fs::Error::NotFound => String::from("no such file"), error => format!("cannot be read: {:?}", error) };
        let file = File::open(path).map_err(failed)?;
        let mut head = [0u8; 1024];
        let begun = file.read_at(0, &mut head).map_err(failed)?;
        let most = if pdf::file::File::is(&head[..begun]) { LARGEST_PDF } else { LARGEST };
        if file.size() > most { return Err(format!("larger than {} MB{}", most >> 20, if most == LARGEST { "; view shows it" } else { "" })); }
        let mut bytes = Bytes::new(file.size()).ok_or("there is not enough memory to read it")?;
        let (mut done, room, mut busy) = (0, bytes.as_mut_slice(), Busy::new());
        while done < room.len() {
            let end = room.len().min(done + PIECE);
            let got = file.read_at(done, &mut room[done..end]).map_err(failed)?;
            if got == 0 { return Err(String::from("ends before its size")); }
            done += got;
            if busy.stopped(self, title(path)) { return Err(String::from(STOPPED)); }
        }
        Ok(bytes)
    }

    /// Shows the texts read before; `said`: what became of the last one.
    fn shelf(&mut self, said: &str) -> Left {
        self.records = records();
        let texts: Vec<String> = self.records.iter().map(|one| one.1.text()).collect();
        let list = packed(texts.iter().map(String::as_str));
        let Some(mut bytes) = Bytes::new(list.len()) else { mind::println!("[READ] THERE IS NOT ENOUGH MEMORY"); return Left::Closed };
        bytes.as_mut_slice().copy_from_slice(&list);
        match self.work(wire::SHELF, bytes, said, None) { Ok(Left::Refused(_)) => Left::Closed, Ok(left) => left, Err(why) => { mind::println!("[READ] THE TEXTS READ BEFORE: {}", why.to_uppercase()); Left::Closed } }
    }

    // A worker reads the bytes and is served until it ends; `Err`: why it did not come to an end of its own.
    fn work(&mut self, what: u64, bytes: Bytes, told: &str, text: Option<(&str, Kept)>) -> Result<Left, String> {
        let why = |lost: Lost| match lost {
            Lost::Memory => String::from("there is not enough memory to read it"),
            Lost::None(error) => format!("no worker reads it: {:?}", error),
            Lost::Broken(exit) => { mind::println!("[READ] ITS READER ENDED: {:?}", exit); String::from("its reader broke off: it is damaged, or too large") }
        };
        let info = packed([told, &self.looks.text(), if own::given() { "kept" } else { "" }]);
        let mut words = Bytes::new(wire::ROOM.max(info.len())).ok_or("there is not enough memory")?;
        words.as_mut_slice()[..info.len()].copy_from_slice(&info);
        let (input, room) = (Lent::new(&bytes).map_err(why)?, Lent::room(&words).map_err(why)?);
        let worker = Worker::start(what, &[(INPUT, &input), (WORDS, &room)]).map_err(why)?;
        if let Some((_, kept)) = &text { mind::println!("[READ] {}: READ BY PID={}", kept.path, worker.pid()); }
        let mut session = Session { program: self, worker, words, text, dots: None, old: None, turn: None, busy: Busy::new(), _lent: (input, room, bytes) };
        session.run().map_err(|stopped| match stopped { Some(lost) => why(lost), None => String::from(STOPPED) })
    }

    fn open(&mut self) -> Option<&mut Canvas> {
        if self.canvas.is_none() { self.canvas = Canvas::open(self.boot, ((self.boot.width * 5 / 8).clamp(320, 1200), (self.boot.height * 3 / 4).clamp(240, 1000)), "read"); }
        self.canvas.as_mut()
    }

    // What came from the keys and the pointer; one that only moves is drawn, and no more.
    fn take(&mut self) {
        while let Some(input) = mind::input::read_input() {
            match input {
                Input::Key(event) => if Key::from_event(event.to_word()).is_some() { self.events.push_back(input); },
                Input::Pointer(mut p) => {
                    let Some(canvas) = &mut self.canvas else { continue };
                    canvas.point();
                    (p.x, p.y) = canvas.at(&p);
                    if core::mem::replace(&mut self.held, p.buttons != 0) || p.buttons != 0 || p.wheel != 0 { self.events.push_back(Input::Pointer(p)); }
                }
            }
        }
    }
}

/// What takes long: since when, and when that was last said.
struct Busy { since: usize, told: Option<usize> }

impl Busy {
    fn new() -> Self { Self { since: mind::time::uptime_ms(), told: None } }

    /// Says over the foot of the screen what is done and for how long, if it is long; whether it is to be stopped, by Esc or
    /// a press there.
    fn stopped(&mut self, program: &mut Program, what: &str) -> bool {
        let past = mind::time::uptime_ms() - self.since;
        if past < SILENT_MS { return false; }
        program.take();
        let (told, dark) = (self.told.is_some(), program.canvas.is_none());
        let Some(canvas) = program.open() else { return false };
        if dark { canvas.show_all(); }
        let foot = canvas.height.saturating_sub(LINE);
        if self.told.is_none_or(|told| past >= told + TOLD_MS) {
            if !told { mind::println!("[READ] AT WORK FOR {} MS: {}", past, what); }
            let glass = canvas.glass();
            glass.fill(0, foot, canvas.width, LINE, BAR);
            let said = format!("At work for {} s. Esc or a press here stops it: {}", past / 1000, what);
            glass.text16(8, foot + (LINE - 16) / 2, &line(said.as_bytes(), (canvas.width / 8).saturating_sub(2)), TEXT, None);
            self.told = Some(past);
        }
        let stops = |input: &Input| match input { Input::Key(event) => Key::from_event(event.to_word()).is_some_and(|key| key.code() == Code::Esc), Input::Pointer(p) => told && p.buttons & POINTER_LEFT != 0 && p.y >= foot };
        if !program.events.iter().any(stops) { return false; }
        program.events.clear();
        mind::println!("[READ] STOPPED AFTER {} MS", past);
        true
    }
}

struct Session<'a> {
    program: &'a mut Program, worker: Worker,
    /// The room for its words; the text it reads: its record's name, and what is kept of it.
    words: Bytes, text: Option<(&'a str, Kept)>,
    /// The room its dots are in, and the one before: it may draw there until it has shown something in the new one.
    dots: Option<(Lent, Bytes)>, old: Option<(Lent, Bytes)>,
    /// The right to answer the one who waits for an event, and until when it waits.
    turn: Option<(usize, usize)>,
    /// Since when it asked for nothing.
    busy: Busy,
    _lent: (Lent, Lent, Bytes),
}

impl Session<'_> {
    // `Err`: it broke off, or was stopped.
    fn run(&mut self) -> Result<Left, Option<Lost>> {
        loop {
            self.give()?;
            match self.worker.next(if self.turn.is_some() { 1 } else { TURN_MS }) {
                Some(Ok(received)) => {
                    if core::mem::replace(&mut self.busy, Busy::new()).told.is_some() { if let Some(canvas) = &mut self.program.canvas { let y = canvas.height.saturating_sub(LINE); canvas.show(0, y, canvas.width, LINE); } }
                    let Some(call) = Call::of(received.data) else { return Err(Some(Lost::Broken(mind::process::Exit::Code(0)))) };
                    if let Some(left) = self.called(call) { return Ok(left); }
                }
                Some(Err(lost)) => return Err(Some(lost)),
                None => match self.turn { Some((_, until)) => { mind::time::sleep(until.saturating_sub(mind::time::uptime_ms()).clamp(1, 1000)); } None => self.watch()? },
            }
        }
    }

    // Answers the one who waits, once there is something to tell or it has waited long enough.
    fn give(&mut self) -> Result<(), Option<Lost>> {
        let Some((turn, until)) = self.turn else { return Ok(()) };
        self.program.take();
        let (event, dots) = if self.sized() { (self.room().ok_or(Some(Lost::Memory))?, true) } else if let Some(input) = self.program.events.pop_front() {
            (match input { Input::Key(event) => Event::Key(event.to_word()), Input::Pointer(p) => Event::Pointer(p) }, false)
        } else if mind::time::uptime_ms() >= until { (Event::Nothing, false) } else { return Ok(()) };
        self.turn = None;
        let [a, b] = event.words();
        let message = Message::new(a, b);
        let _ = ipc::reply_saved(turn, &match &self.dots { Some((lent, _)) if dots => lent.with(message), _ => message });
        Ok(())
    }

    // Whether the window has the size its manager asked for only now.
    fn sized(&mut self) -> bool { self.old.is_none() && mind::windowed::resize_pending() && self.program.canvas.as_mut().is_some_and(Canvas::resized) }
    // A new room for the dots of the screen as it is, which the worker draws in from now on.
    fn room(&mut self) -> Option<Event> {
        let canvas = self.program.canvas.as_mut()?;
        let (width, height) = (canvas.width, canvas.height);
        let mut bytes = Bytes::new(width * height * 4)?;
        let lent = Lent::room(&bytes).ok()?;
        canvas.frame = unsafe { Frame::at(bytes.as_mut_slice().as_mut_ptr().cast(), width, height) };
        canvas.pixels().fill(GROUND);
        self.old = self.dots.replace((lent, bytes));
        Some(Event::Sized(width, height))
    }

    // Does what it asks for; how the text is left, if it ends.
    fn called(&mut self, call: Call) -> Option<Left> {
        let mut answer = Message::new(1, 0);
        match call {
            Call::Event(ms) => {
                self.turn = ipc::save_reply().ok().map(|turn| (turn, mind::time::uptime_ms().saturating_add(ms as usize)));
                return None;
            }
            Call::Screen => {
                if self.program.open().is_none() { mind::println!("[READ] NO SCREEN"); return Some(Left::Closed); }
                let Some(event) = self.room() else { mind::println!("[READ] THERE IS NOT ENOUGH MEMORY FOR THE SCREEN"); return Some(Left::Closed) };
                let [a, b] = event.words();
                if let Some((lent, _)) = &self.dots { answer = lent.with(Message::new(a, b)); }
            }
            Call::Show([x, y, w, h]) => {
                self.old = None;
                if let Some(canvas) = &mut self.program.canvas { canvas.show(x as usize, y as usize, w as usize, h as usize); }
            }
            Call::Words(what, length) => answer.data[0] = self.said(what, length) as usize,
            Call::Types(on) => if let Some(surface) = mind::windowed::surface() { surface.set_wants_text(on); },
            Call::Forget(row) => answer.data[0] = self.forgotten(row) as usize,
            Call::End(end) => return Some(match end {
                End::Closed => Left::Closed,
                End::Shelf => Left::Shelf(String::new()),
                End::Take(row) => self.program.records.get(row).map_or(Left::Closed, |one| Left::Take(one.1.path.clone())),
                End::Refused(length) => Left::Refused(line(&self.told(length), TITLE)),
            }),
        }
        let _ = ipc::reply(&answer);
        None
    }

    // Its words, copied before they are looked at: it can still change them.
    fn told(&self, length: usize) -> Vec<u8> { let room = self.words.as_slice(); room[..length.min(room.len())].to_vec() }

    // What the words are for is done; whether it could be.
    fn said(&mut self, what: What, length: usize) -> bool {
        let words = self.told(length);
        match what {
            What::Say => mind::println!("[READ] {}", line(&words, SAID)),
            What::Title => if let Some(canvas) = &self.program.canvas { canvas.title(&line(&words, TITLE)); },
            What::Looks => {
                let Ok(looks) = Looks::read(&words) else { return false };
                self.program.looks = looks;
                return store(looks::FILE, &looks.text());
            }
            What::Record | What::First => {
                let (Some((name, kept)), Ok(new)) = (&mut self.text, Kept::read(&words)) else { return false };
                // What it is called and when it was read is known here.
                let (path, seen) = (core::mem::take(&mut kept.path), if what == What::First { latest(name) } else { kept.seen });
                *kept = Kept { path, seen, ..new };
                let text = kept.text();
                return text.len() <= RECORD && store(name, &text);
            }
        }
        true
    }

    fn forgotten(&mut self, row: usize) -> bool {
        let records = &mut self.program.records;
        if row >= records.len() || own::remove(&records[row].0).is_err() { return false; }
        let (_, one) = records.remove(row);
        mind::println!("[READ] FORGOTTEN: {}", one.path);
        true
    }

    // A worker that is silent for long is said to be at work, and can be stopped.
    fn watch(&mut self) -> Result<(), Option<Lost>> {
        let what = self.text.as_ref().map_or("the texts read before", |text| title(&text.1.path));
        if self.busy.stopped(self.program, what) { Err(None) } else { Ok(()) }
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        if let Some((turn, _)) = self.turn.take() { let _ = ipc::drop_cap(turn); }
        // The room for its dots goes with it; what is on the screen stays there.
        if let Some(canvas) = &mut self.program.canvas {
            let mut own = Frame::new(canvas.width, canvas.height);
            own.pixels().copy_from_slice(canvas.pixels());
            canvas.frame = own;
        }
    }
}
