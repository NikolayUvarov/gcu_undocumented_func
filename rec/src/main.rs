#![no_std]
#![no_main]
// rec: a voice recorder (269-APP-0270). It records the microphone into data/recordings/, on the medium every second, with a
// pause, marks and a level meter; a file a power cut left is completed at the next start.
extern crate alloc;

#[path = "../../play/src/buttons.rs"]
mod buttons;
mod level;
mod names;
mod notes;
mod tape;
mod view;
mod wav;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use level::Meter;
use mind::abi::{BootInfo, AUDIO_RATE, CAP_KIND_ENDPOINT, ERR_BUSY, SLOT_FILE, SLOT_STOREFS, SLOT_VFS};
use mind::fs::{Dir, File, MODE_CREATE, MODE_NEW, MODE_WRITE};
use mind::input::Input as Event;
use mind::ipc::Endpoint;
use mind::keys::Key;
use mind::sys::Error;
use mind::voice::{Source, Wav};
use notes::Notes;
use tape::{Disk, Tape};
use view::{Act, Doing, Kept, View};
use wav::State;

// The user's files, of which it keeps its own directory alone before it does anything (`confine`).
mind::request!(REQUEST_FILES);

/// Where recordings are kept, and all of the disk `rec` reaches.
const PLACE: &str = "data/recordings";
const RATE: u32 = AUDIO_RATE as u32;
/// A recording goes on in a new file after so long, unless `--split` says otherwise; and the longest it may say.
const SPLIT_S: u64 = 3600;
const SPLIT_MOST_S: u64 = 6 * 3600;
/// The part of the disk left free, and the most that is: the system writes its own logs and settings there.
const RESERVE_PART: u64 = 20;
const RESERVE_MOST: u64 = 256 << 20;
/// A microphone that gives nothing for so long has stopped.
const SILENT_MS: u64 = 2000;
/// Sound held for a slow disk, at most; past it the microphone is not read, and its gateway says what was lost.
const HELD_MS: u64 = 10_000;
/// How often the screen follows the level.
const DRAW_MS: u64 = 100;

const USAGE: &str = "REC [TIME] [--mono|--stereo] [--split TIME] [--wav FILE]  (TIME: 30, 90s, 5m, 2h)";

#[derive(Default)]
struct Options { seconds: Option<u64>, channels: Option<u16>, split: Option<u64>, wav: Option<String> }

fn options(args: &str) -> Option<Options> {
    let (mut options, mut words) = (Options::default(), args.split_whitespace());
    while let Some(word) = words.next() {
        match word {
            "--mono" => options.channels = Some(1),
            "--stereo" => options.channels = Some(2),
            "--split" => options.split = Some(names::time(words.next()?).filter(|&s| s <= SPLIT_MOST_S)?),
            "--wav" => options.wav = Some(String::from(words.next()?)),
            time => options.seconds = Some(names::time(time)?),
        }
    }
    Some(options)
}

fn now_ms() -> u64 { (mind::time::monotonic_ns() / 1_000_000) as u64 }

/// What is recorded: the microphone, or a file that stands in for it at its own pace (a test, as `listen --wav`).
/// `at`: the frames taken from it, `from` of them before it was last started.
enum Input { Microphone, File { wav: Wav, at: usize, from: usize, since: u64 } }

impl Input {
    // Read before `rec` gives up the other files.
    fn file(path: &str) -> Result<Self, String> {
        let wav = Wav::open(path).map_err(|e| format!("cannot read {}: {:?}", path, e))?;
        let channels = wav.channels();
        if wav.rate() != RATE || channels > 2 { return Err(format!("{}: {} Hz, {} channels; it is to be {} Hz, 1 or 2", path, wav.rate(), channels, RATE)); }
        Ok(Input::File { wav, at: 0, from: 0, since: 0 })
    }

    fn start(&mut self) -> Result<(), String> {
        match self {
            Input::Microphone => mind::audio::record_start().map_err(|error| match error {
                Error::NotFound => String::from("no microphone"),
                Error::Other(ERR_BUSY) => String::from("another program has the microphone"),
                error => format!("the microphone does not start: {:?}", error),
            }),
            Input::File { at, from, since, .. } => { (*from, *since) = (*at, now_ms()); Ok(()) }
        }
    }

    fn stop(&mut self) { if let Input::Microphone = self { let _ = mind::audio::record_stop(); } }

    /// Left and right samples there are; whether some were lost before them.
    fn read(&mut self, out: &mut [i16]) -> (usize, bool) {
        match self {
            Input::Microphone => mind::audio::record_read(out).unwrap_or((0, false)),
            Input::File { wav, at, from, since } => {
                let due = *from + (now_ms() - *since) as usize * RATE as usize / 1000;
                let (frames, channels) = (due.saturating_sub(*at).min(out.len() / 2), wav.channels());
                let frames = wav.read(&mut out[..frames * channels]).unwrap_or(0) / channels;
                // One channel is heard on both sides, as the gateway gives a single microphone.
                if channels == 1 { for i in (0..frames).rev() { (out[i * 2], out[i * 2 + 1]) = (out[i], out[i]); } }
                *at += frames;
                (frames * 2, false)
            }
        }
    }

    fn finished(&self) -> bool { matches!(self, Input::File { wav, .. } if wav.finished()) }
}

/// Why a recording ends by itself.
enum Fault { Full, Disk(mind::fs::Error) }

impl From<mind::fs::Error> for Fault { fn from(error: mind::fs::Error) -> Self { if error == mind::fs::Error::NoSpace { Fault::Full } else { Fault::Disk(error) } } }

impl Fault { fn text(&self) -> String { match self { Fault::Full => String::from("the disk is full"), Fault::Disk(error) => format!("the disk does not take it: {:?}", error) } } }

/// `data/recordings/` as the tape's disk: `room` is what may still be written.
struct Store { file: Option<(File, usize)>, room: u64 }

fn path(name: &str) -> String { format!("{}/{}", PLACE, name) }

// What the disk has free, less what is left to the system.
fn room() -> Result<u64, mind::fs::Error> {
    let volume = Dir::open(PLACE)?.volume()?;
    Ok(volume.free.saturating_sub((volume.bytes / RESERVE_PART).min(RESERVE_MOST)))
}

impl Disk for Store {
    type Error = Fault;
    fn begin(&mut self, name: &str, header: &[u8]) -> Result<(), Fault> {
        self.room = room()?;
        if self.room < 1 << 20 { return Err(Fault::Full); }
        let mut file = File::open_mode(&path(name), MODE_WRITE | MODE_CREATE | MODE_NEW)?;
        file.write_at(0, header)?;
        self.file = Some((file, header.len()));
        mind::println!("[REC] INTO {}", path(name));
        Ok(())
    }
    fn add(&mut self, sound: &[u8]) -> Result<(), Fault> {
        if self.room < sound.len() as u64 { return Err(Fault::Full); }
        let Some((file, at)) = &mut self.file else { return Err(Fault::Disk(mind::fs::Error::Invalid)) };
        file.write_at(*at, sound)?;
        *at += sound.len();
        self.room -= sound.len() as u64;
        Ok(())
    }
    fn flush(&mut self) -> Result<(), Fault> {
        if let Some((file, _)) = &self.file { file.flush()?; }
        self.room = room()?;
        Ok(())
    }
    fn end(&mut self, header: &[u8], size: u64) -> Result<(), Fault> {
        let Some((mut file, _)) = self.file.take() else { return Ok(()) };
        file.write_at(0, header)?;
        if file.size() as u64 > size { file.truncate(size as usize)?; }
        Ok(file.flush()?)
    }
    fn notes(&mut self, name: &str, text: Option<&str>) -> Result<(), Fault> {
        let path = path(&names::notes(name));
        let Some(text) = text else { return Ok(mind::fs::remove(&path)?) };
        let mut file = File::create(&path)?;
        file.write(text.as_bytes())?;
        Ok(file.flush()?)
    }
}

/// A recording under way; `behind`: there is more to write than the last turn did.
struct Session { tape: Tape, disk: Store, meter: Meter, paused: bool, heard: u64, most: Option<u64>, chunk: Vec<i16>, behind: bool }

impl Session {
    fn begin(input: &mut Input, options: &Options) -> Result<Self, String> {
        let disk = Store { file: None, room: room().map_err(|e| format!("cannot write in {}: {:?}", PLACE, e))? };
        let stem = free_stem();
        input.start()?;
        mind::println!("[REC] RECORDING {}{}", stem, options.seconds.map_or(String::new(), |s| format!(" FOR {} S", s)));
        let tape = Tape::new(stem, RATE, options.channels, options.split.unwrap_or(SPLIT_S) * RATE as u64);
        Ok(Self { tape, disk, meter: Meter::default(), paused: false, heard: now_ms(), most: options.seconds.map(|s| s * RATE as u64), chunk: alloc::vec![0; 8192], behind: false })
    }

    // All the sound there is by now, then one piece into the file: the microphone is read again before the next, as its
    // gateway keeps a third of a second of it on HD Audio. Why the recording ends, when it does (nothing: it has its
    // length).
    fn turn(&mut self, input: &mut Input) -> Option<String> {
        while self.tape.behind() < HELD_MS {
            let (count, lost) = input.read(&mut self.chunk);
            if lost { self.tape.note_lost(); mind::println!("[REC] SOUND LOST AT {} MS", self.tape.ms()); }
            if count == 0 { break; }
            self.heard = now_ms();
            let count = self.most.map_or(count, |most| count.min(most as usize * 2));
            self.meter.take(&self.chunk[..count], self.heard, |peak| mind::voice::meter(&[peak]).0);
            self.tape.take(&self.chunk[..count]);
            if let Some(most) = &mut self.most { *most -= count as u64 / 2; if *most == 0 { return Some(String::new()); } }
        }
        // Asked before the disk is waited for: a wait is not the microphone's silence.
        if self.tape.behind() >= HELD_MS { self.heard = now_ms(); }
        if now_ms() > self.heard + SILENT_MS { return Some(String::from("the microphone gives nothing")); }
        match self.tape.work(&mut self.disk) { Ok(wrote) => self.behind = wrote, Err(fault) => return Some(fault.text()) }
        input.finished().then(|| String::from("the file standing in for the microphone has ended"))
    }

    // Paused, the microphone is let go: nothing is heard, and another program may have it.
    fn pause(&mut self, input: &mut Input) -> Result<(), String> {
        if self.paused {
            input.start()?;
            (self.paused, self.heard) = (false, now_ms());
            mind::println!("[REC] GOES ON AT {} MS", self.tape.ms());
            return Ok(());
        }
        input.stop();
        self.paused = true;
        mind::println!("[REC] PAUSED AT {} MS", self.tape.ms());
        self.tape.rest(&mut self.disk).map_err(|fault| fault.text())
    }

    // The recording ends, `why` when it was not asked to; what became of it, for the screen.
    fn end(mut self, input: &mut Input, why: &str) -> String {
        input.stop();
        if !why.is_empty() { mind::println!("[REC] IT ENDS: {}", why.to_uppercase()); }
        let kept = match self.tape.finish(&mut self.disk) {
            Err(fault) => { mind::println!("[REC] THE LAST SECOND IS LOST: {}", fault.text().to_uppercase()); self.tape.give_up(&mut self.disk) }
            kept => kept,
        };
        let (tape, files, name) = (&self.tape, self.tape.files(), self.tape.last());
        let said = match kept {
            Ok(true) => {
                mind::println!("[REC] STOPPED: {}, {} MS, {}, {} FILE{}, {} BYTES OF SOUND, PEAK {} DBFS, {} MARKS, SOUND LOST {} TIMES", if files == 1 { name } else { format!("{} THE LAST", name) }, tape.ms(),
                    if tape.channels() == Some(1) { "MONO" } else { "STEREO" }, files, if files == 1 { "" } else { "S" }, tape.bytes(), self.meter.peak, tape.all_marks, tape.all_lost);
                String::from("kept")
            }
            Ok(false) => { mind::println!("[REC] STOPPED: NOTHING WAS RECORDED"); String::from("nothing was recorded") }
            Err(fault) => { mind::println!("[REC] {} IS NOT COMPLETE: {}", name, fault.text().to_uppercase()); format!("not complete: {}", fault.text()) }
        };
        if why.is_empty() { said } else { format!("{}; {}", why, said) }
    }

    // What the screen says of it.
    fn show(&mut self, view: &mut View) {
        let (tape, second) = (&self.tape, wav::Format { rate: RATE, channels: self.tape.channels().unwrap_or(2) }.second());
        view.now.doing = if self.paused { Doing::Paused } else { Doing::Recording };
        view.now.name = tape.name();
        view.now.ms = tape.ms();
        view.now.detail = format!("{}{} · {}", match tape.channels() { Some(1) => "mono · ", Some(_) => "stereo · ", None => "" }, names::size(tape.bytes()), names::left(self.disk.room / second));
        view.now.notes = [(tape.all_marks, "", "mark", ""), (tape.all_lost, "sound lost ", "time", ": the program or the disk was late")].iter()
            .filter(|n| n.0 > 0).map(|&(n, before, thing, after)| format!("{}{}{}", before, names::count(n, thing), after)).collect::<Vec<_>>().join(" · ");
        view.now.levels = self.meter.shown(now_ms());
        view.draw();
    }
}

// The name a recording begun now gets: the time, or the next second none has yet; a number with no clock.
fn free_stem() -> String {
    let taken = |stem: &str| mind::fs::metadata(&path(&names::part(stem, 1))).is_ok();
    let dated = mind::rtc::local_date_time().and_then(|(date, seconds)| (seconds..86_400).map(|s| names::stem(date, s)).find(|stem| !taken(stem)));
    dated.unwrap_or_else(|| (1..).map(names::undated).find(|stem| !taken(stem)).unwrap_or_default())
}

// Every wider file client is given up for one of `data/recordings/` alone (MC-3.1), before anything is recorded.
fn confine() -> Result<(), String> {
    let failed = |e| format!("no recordings can be kept: {}: {:?}", PLACE, e);
    if mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT { return Err(String::from("no recordings can be kept: no client that writes files was lent")); }
    mind::fs::use_endpoint(Endpoint(SLOT_FILE));
    let dir = Dir::create(PLACE).map_err(failed)?;
    for slot in [SLOT_VFS, SLOT_STOREFS] { let _ = mind::ipc::drop_cap(slot); }
    let made = dir.scope(true, SLOT_VFS).map_err(failed);
    drop(dir);
    let _ = mind::ipc::drop_cap(SLOT_FILE);
    made?;
    mind::fs::use_scope(Endpoint(SLOT_VFS), PLACE);
    Ok(())
}

// The recordings there are, newest first. One whose stop never came is completed from its size: only its header is
// written, and a frame cut in two goes, so a recording another `rec` makes meanwhile comes to no harm.
fn look() -> Vec<Kept> {
    let (mut found, mut beside) = (Vec::new(), Vec::new());
    let _ = Dir::open(PLACE).and_then(|dir| dir.list(|e| {
        if e.is_dir { return; }
        if names::ours(e.name_str()) { found.push(String::from(e.name_str())); } else if e.name_str().ends_with(".json") { beside.push(String::from(e.name_str())); }
    }));
    let mut kept = Vec::new();
    for name in found {
        let (format, sound) = match complete(&name) { Ok(Some(whole)) => whole, Ok(None) => continue, Err(error) => { mind::println!("[REC] {}: {:?}", name, error); continue; } };
        let ms = sound as u64 * 1000 / format.second();
        let notes = names::notes(&name);
        let notes = if beside.contains(&notes) { read_notes(&notes, ms) } else { Notes::default() };
        kept.push(Kept { ms, bytes: sound as u64, channels: format.channels, marks: notes.marks.len(), lost: notes.lost.len(), name });
    }
    kept.sort_by(|a, b| names::order(&a.name, &b.name));
    kept
}

fn read_notes(name: &str, ms: u64) -> Notes {
    let mut text = alloc::vec![0; 64 << 10];
    let size = File::open(&path(name)).and_then(|mut file| file.read(&mut text)).unwrap_or(0);
    Notes::read(&text[..size], ms).unwrap_or_else(|_| { mind::println!("[REC] {}: NOT READ", name); Notes::default() })
}

// The recording `name`: its format and its bytes of sound, its header written if its stop never came; None: no sound in
// it, or not `rec`'s.
fn complete(name: &str) -> Result<Option<(wav::Format, u32)>, mind::fs::Error> {
    let mut head = [0; wav::HEADER];
    let (size, got) = { let file = File::open(&path(name))?; (file.size(), file.read_at(0, &mut head)?) };
    match wav::state(&head[..got], size as u64) {
        State::Whole(format, sound) => Ok(Some((format, sound))),
        State::Other => Ok(None),
        State::Empty => { mind::fs::remove(&path(name))?; mind::println!("[REC] {}: CUT BEFORE ANY SOUND WAS IN IT, REMOVED", name); Ok(None) }
        State::Cut(format, sound) => {
            let mut file = File::open_mode(&path(name), MODE_WRITE)?;
            if file.size() > wav::HEADER + sound as usize { file.truncate(wav::HEADER + sound as usize)?; }
            file.write_at(0, &wav::header(format, Some(sound)))?;
            file.flush()?;
            mind::println!("[REC] {}: ITS STOP NEVER CAME, COMPLETED WITH {} MS", name, sound as u64 * 1000 / format.second());
            Ok(Some((format, sound)))
        }
    }
}

// The next thing a key or the pointer asks for; events that ask for nothing are read past.
fn asked(view: &mut View) -> Option<Act> {
    while let Some(event) = mind::input::read_input() {
        let act = match event { Event::Key(event) => Key::from_event(event.to_word()).and_then(|key| view.key(key)), Event::Pointer(p) => view.pointer(p) };
        if act.is_some() { return act; }
    }
    view.settle();
    None
}

mind::entry!(main);
fn main(boot: &'static BootInfo) {
    mind::about!("rec — a voice recorder: the microphone into WAV files in data/recordings/.\nUsage: rec [TIME] [--mono|--stereo] [--split TIME] [--wav FILE]\nR records, Space pauses (the microphone is let go) and goes on, M marks the place, S stops, Q or Esc stops and closes; the words of the bottom line do the same by a press. With TIME (30, 90s, 5m, 2h) it records at once, for that long, and ends. A file is 16-bit at 48 kHz, named by the date and time it began (2026-12-13_1423_07.wav), with one channel where both carry the same sound, or as --mono or --stereo says; after an hour, or --split, it goes on in a new one (…-2.wav) with nothing lost between. Sound is written every second, so a power cut loses at most the last one, and the next start completes the file. The marks, and where sound was lost, are kept beside it (.json). It stops by itself when the disk has only its reserve left: a twentieth of it, at most 256 MB.\n--wav records a 48 kHz WAV file at its own pace instead of the microphone, for tests.");
    let Some(options) = options(mind::process::args_str()) else { mind::println!("USAGE: {}", USAGE); return };
    let mut input = match options.wav.as_deref().map_or(Ok(Input::Microphone), Input::file) { Ok(input) => input, Err(why) => { mind::println!("[REC] {}", why.to_uppercase()); return; } };
    let mut view = View::open(boot);
    if !view.shows() && options.seconds.is_none() { mind::println!("[REC] NO SCREEN: SAY FOR HOW LONG ({})", USAGE); return; }
    let mut session = None;
    match confine() {
        Ok(()) => {
            view.kept = look();
            mind::println!("[REC] {} RECORDINGS IN {}", view.kept.len(), PLACE);
            if options.seconds.is_some() {
                match Session::begin(&mut input, &options) { Ok(begun) => session = Some(begun), Err(why) => { mind::println!("[REC] {}", why.to_uppercase()); return; } }
            }
        }
        Err(why) => { mind::println!("[REC] {}", why.to_uppercase()); if !view.shows() || options.seconds.is_some() { return; } view.said = why; }
    }
    let mut drawn = 0;
    view.draw();
    loop {
        let act = asked(&mut view);
        if act.is_some() { view.said.clear(); }
        // Why the recording ends in this turn, if it does: nothing to say when it was asked to.
        let mut ends = match &mut session { Some(session) if !session.paused => session.turn(&mut input), _ => None };
        match (act, &mut session) {
            (Some(Act::Record), None) => match Session::begin(&mut input, &options) {
                Ok(begun) => session = Some(begun),
                Err(why) => { mind::println!("[REC] {}", why.to_uppercase()); view.said = why; view.draw(); }
            },
            (Some(Act::Pause), Some(session)) if ends.is_none() => {
                let was = session.paused;
                if let Err(why) = session.pause(&mut input) { if was { mind::println!("[REC] {}", why.to_uppercase()); view.said = why; } else { ends = Some(why); } }
            }
            (Some(Act::Mark), Some(session)) => {
                let at = session.tape.ms();
                if session.tape.mark() { mind::println!("[REC] MARK {} AT {} MS", session.tape.all_marks, at); view.said = format!("mark {} at {}", session.tape.all_marks, names::clock(at)); }
                else { view.said = format!("a file keeps {} marks at most", notes::MOST); }
                if session.paused { if let Err(fault) = session.tape.rest(&mut session.disk) { ends = Some(fault.text()); } }
            }
            (Some(Act::Stop | Act::Quit), Some(_)) if ends.is_none() => ends = Some(String::new()),
            _ => {}
        }
        if let Some(why) = ends {
            if let Some(ended) = session.take() { view.said = ended.end(&mut input, &why); }
            if options.seconds.is_some() || act == Some(Act::Quit) { break; }
            view.now = view::Now::default();
            view.kept = look();
            view.draw();
        }
        if act == Some(Act::Quit) { break; }
        match &mut session {
            Some(session) => {
                if act.is_some() || now_ms() >= drawn + DRAW_MS && !session.paused { drawn = now_ms(); session.show(&mut view); }
                // With more to write, the microphone is read again at once.
                if session.paused { mind::time::sleep(50); } else if !session.behind { mind::time::sleep(10); }
            }
            None => { mind::time::sleep(50); }
        }
    }
    mind::input::pointer(false);
    mind::println!("[REC] DONE");
}
