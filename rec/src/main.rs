#![no_std]
#![no_main]
// rec: a voice recorder (269-APP-0270). It records the microphone into data/recordings/, on the medium every second, with a
// pause, marks and a level meter; a file a power cut left is completed at the next start. The recordings are played back,
// renamed and put into a trash for 30 days from a list (269-APP-0271). They are WAV, FLAC (269-APP-0272) or Opus files
// (269-APP-0273).
extern crate alloc;

#[path = "../../play/src/buttons.rs"]
mod buttons;
mod deck;
mod level;
mod names;
mod notes;
#[allow(dead_code)] // play asks what fits into the queue
#[path = "../../play/src/output.rs"]
mod output;
mod shelf;
mod speech;
mod stream;
mod tape;
mod view;
mod wav;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use deck::Deck;
use level::Meter;
use mind::abi::{BootInfo, AUDIO_RATE, CAP_KIND_ENDPOINT, ERR_BUSY, SLOT_FILE, SLOT_STOREFS, SLOT_VFS};
use mind::fs::{Dir, File, MODE_CREATE, MODE_NEW, MODE_WRITE};
use mind::input::Input as Event;
use mind::ipc::Endpoint;
use mind::keys::Key;
use mind::sys::Error;
use mind::voice::{Source, Wav};
use mind::{flacenc, opus::enc as opus};
use notes::Notes;
use output::{Output, BUFFER, FRAMES_PER_BUFFER, PRIME};
use tape::{Disk, Tape};
use view::{Act, Doing, Kept, View};
use wav::State;

// The user's files, of which it keeps its own directory alone before it does anything (`confine`).
mind::request!(REQUEST_FILES, more: more::MICROPHONE);

/// Where recordings are kept, and all of the disk `rec` reaches.
const PLACE: &str = "data/recordings";
/// What the user chose in the list, beside the recordings: `format=opus`.
const CHOICES: &str = "rec.conf";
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
/// What the device has ahead of what is heard: a disk may keep a reading waiting so long.
const AHEAD: u64 = 32 * FRAMES_PER_BUFFER;
/// A key's step in a recording.
const STEP_MS: u64 = 10_000;
/// How often the screen follows the level.
const DRAW_MS: u64 = 100;

const USAGE: &str = "REC [TIME] [--mono|--stereo] [--format wav|flac|opus] [--split TIME] [--wav FILE]  (TIME: 30, 90s, 5m, 2h)";

#[derive(Default)]
struct Options { seconds: Option<u64>, channels: Option<u16>, kind: Option<&'static str>, split: Option<u64>, wav: Option<String> }

fn options(args: &str) -> Option<Options> {
    let (mut options, mut words) = (Options::default(), args.split_whitespace());
    while let Some(word) = words.next() {
        match word {
            "--mono" => options.channels = Some(1),
            "--stereo" => options.channels = Some(2),
            "--format" => options.kind = Some(names::kind(words.next()?)?),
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
                Error::Rights => String::from("rec was lent no microphone"),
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

fn path(name: &str) -> String { if name.is_empty() { String::from(PLACE) } else { format!("{}/{}", PLACE, name) } }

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
    fn end(&mut self, at: u64, part: &[u8], size: u64) -> Result<(), Fault> {
        let Some((mut file, _)) = self.file.take() else { return Ok(()) };
        if !part.is_empty() { file.write_at(at as usize, part)?; }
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
        let tape = Tape::new(stem, options.kind.unwrap_or(names::WAV), RATE, options.channels, options.split.unwrap_or(SPLIT_S) * RATE as u64);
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

    // The recording ends, `why` when it was not asked to; what became of it, for the screen, and its last file.
    fn end(mut self, input: &mut Input, why: &str) -> (String, String) {
        input.stop();
        if !why.is_empty() { mind::println!("[REC] IT ENDS: {}", why.to_uppercase()); }
        let kept = match self.tape.finish(&mut self.disk) {
            Err(fault) => { mind::println!("[REC] THE LAST SECOND IS LOST: {}", fault.text().to_uppercase()); self.tape.give_up(&mut self.disk) }
            kept => kept,
        };
        let (tape, files, name) = (&self.tape, self.tape.files(), self.tape.last());
        let said = match kept {
            Ok(true) => {
                mind::println!("[REC] STOPPED: {}, {} MS, {}, {} FILE{}, {} BYTES OF SOUND, PEAK {} DBFS, {} MARKS, SOUND LOST {} TIMES", if files == 1 { name.clone() } else { format!("{} THE LAST", name) }, tape.ms(),
                    if tape.channels() == Some(1) { "MONO" } else { "STEREO" }, files, if files == 1 { "" } else { "S" }, tape.bytes(), self.meter.peak, tape.all_marks, tape.all_lost);
                String::from("kept")
            }
            Ok(false) => { mind::println!("[REC] STOPPED: NOTHING WAS RECORDED"); String::from("nothing was recorded") }
            Err(fault) => { mind::println!("[REC] {} IS NOT COMPLETE: {}", name, fault.text().to_uppercase()); format!("not complete: {}", fault.text()) }
        };
        (if why.is_empty() { said } else { format!("{}; {}", why, said) }, name)
    }

    // What the screen says of it.
    fn show(&mut self, view: &mut View) {
        let tape = &self.tape;
        view.now.doing = if self.paused { Doing::Paused } else { Doing::Recording };
        view.now.name = tape.name();
        view.now.ms = tape.ms();
        view.now.detail = format!("{}{} · {}", match tape.channels() { Some(1) => "mono · ", Some(_) => "stereo · ", None => "" }, names::size(tape.bytes()), names::left(self.disk.room / tape.second()));
        view.now.notes = [(tape.all_marks, "", "mark", ""), (tape.all_lost, "sound lost ", "time", ": the program or the disk was late")].iter()
            .filter(|n| n.0 > 0).map(|&(n, before, thing, after)| format!("{}{}{}", before, names::count(n, thing), after)).collect::<Vec<_>>().join(" · ");
        view.now.levels = self.meter.shown(now_ms());
        view.draw();
    }
}

/// A recording's file, read. What cannot be read ends it, as its end does.
struct Reel(File);

impl stream::Bytes for Reel {
    fn read(&self, at: u64, out: &mut [u8]) -> usize { self.0.read_at(at as usize, out).unwrap_or_else(|error| { mind::println!("[REC] NOT READ: {:?}", error); 0 }) }
}

/// A recording's sound: the samples of a WAV as they are in its file, or those of a FLAC or an Opus stream.
enum Take { Plain { file: Reel, channels: usize, bytes: Vec<u8> }, Packed(stream::Reader<Reel>), Speech(alloc::boxed::Box<speech::Reader<Reel>>) }

impl Take {
    fn open(name: &str, format: wav::Format) -> Result<Option<Self>, mind::fs::Error> {
        let file = File::open(&path(name))?;
        let size = file.size() as u64;
        Ok(match kind(name) {
            names::FLAC => stream::Reader::open(Reel(file), size).map(Take::Packed),
            names::OPUS => speech::Reader::open(Reel(file), size).map(|reader| Take::Speech(alloc::boxed::Box::new(reader))),
            _ => Some(Take::Plain { file: Reel(file), channels: format.channels as usize, bytes: Vec::new() }),
        })
    }
}

impl deck::Sound for Take {
    fn read(&mut self, frame: u64, out: &mut [i16]) -> usize {
        let (file, channels, bytes) = match self {
            Take::Plain { file, channels, bytes } => (file, *channels, bytes),
            Take::Packed(reader) => return reader.read(frame, out),
            Take::Speech(reader) => return reader.read(frame, out),
        };
        let one = channels * 2;
        bytes.resize(out.len() / 2 * one, 0);
        let got = stream::Bytes::read(file, wav::HEADER as u64 + frame * one as u64, bytes) / one;
        for (pair, bytes) in out.chunks_exact_mut(2).zip(bytes[..got * one].chunks_exact(one)) {
            for (c, sample) in pair.iter_mut().enumerate() { let at = c.min(channels - 1) * 2; *sample = i16::from_le_bytes([bytes[at], bytes[at + 1]]); }
        }
        got
    }
}

/// A recording played back.
struct Playing { name: String, sound: Take, deck: Deck, output: Output, marks: Vec<u64>, held: bool }

impl Playing {
    fn open(name: &str) -> Result<Self, String> {
        let failed = |error| format!("cannot play {}: {:?}", name, error);
        let Length { format, frames, .. } = whole(name).map_err(failed)?.ok_or_else(|| format!("{} is no recording", name))?;
        match mind::audio::info() {
            Ok(info) if info.present && info.rate as u32 == format.rate => {}
            Ok(info) if info.present => return Err(format!("{} is of {} Hz: play plays it", name, format.rate)),
            _ => return Err(String::from("no audio device")),
        }
        let deck = Deck::new(format.rate, frames);
        let marks = read_notes(&names::notes(name), deck.length()).marks;
        mind::println!("[REC] PLAYING {}, {} MS, {} MARKS", name, deck.length(), marks.len());
        let sound = Take::open(name, format).map_err(failed)?.ok_or_else(|| format!("{} is no recording", name))?;
        Ok(Self { name: String::from(name), sound, deck, output: Output::new(), marks, held: false })
    }

    fn ms(&mut self) -> u64 { let queued = self.output.queued(); self.deck.ms(queued) }

    // From `ms` on; what the device has is dropped.
    fn go(&mut self, ms: u64) { self.quiet(); self.deck.seek(ms); }
    fn quiet(&mut self) { let _ = mind::audio::stop(); self.output.written = 0; }

    // More sound to the device if it is short of it; whether the recording has ended, and whether there is time to rest.
    fn turn(&mut self) -> Result<(bool, bool), String> {
        if self.held { return Ok((false, true)); }
        let queued = self.output.queued();
        if self.deck.done() { return Ok((queued == 0, true)); }
        if queued >= AHEAD { return Ok((false, true)); }
        self.deck.make(&mut self.sound, if queued == 0 { PRIME } else { 1 } * BUFFER);
        let (pcm, last) = self.deck.ready();
        let taken = self.output.write(pcm, last).map_err(|error| format!("it does not play: {:?}", error))?;
        self.deck.taken(taken);
        Ok((false, false))
    }

    // What a key or a press asks of it, and what is said of that.
    fn asked(&mut self, act: Act) -> String {
        let ms = self.ms();
        let to = match act {
            Act::Pause => {
                self.held = !self.held;
                mind::println!("[REC] PLAYING {} AT {} MS", if self.held { "PAUSED" } else { "GOES ON" }, ms);
                self.go(ms);
                return String::new();
            }
            Act::Slower | Act::Faster => {
                self.quiet();
                let percent = self.deck.speed(act == Act::Faster, ms);
                mind::println!("[REC] SPEED {} % AT {} MS", percent, ms);
                return format!("{} times the speed", mind::stretch::times(percent));
            }
            Act::Back => Some(ms.saturating_sub(STEP_MS)),
            Act::On => Some(ms + STEP_MS),
            Act::Seek { cell, of } => Some(self.deck.length() * cell as u64 / of.max(1) as u64),
            Act::MarkBefore | Act::MarkAfter => deck::mark(&self.marks, ms, act == Act::MarkAfter),
            _ => return String::new(),
        };
        let Some(to) = to else { return String::from(if self.marks.is_empty() { "it has no marks" } else { "no mark after this place" }) };
        let to = to.min(self.deck.length());
        mind::println!("[REC] FROM {} MS TO {} MS", ms, to);
        self.go(to);
        String::new()
    }

    // It ends, by itself or not.
    fn end(mut self) {
        let ms = self.ms();
        self.quiet();
        mind::println!("[REC] PLAYED {} TO {} MS, {} UNDERRUNS", self.name, ms, self.output.underruns);
    }

    fn show(&mut self, view: &mut View) {
        let ms = self.ms();
        view.now.doing = if self.held { Doing::Held } else { Doing::Playing };
        view.now.name.clone_from(&self.name);
        view.now.ms = ms;
        view.now.detail = format!("of {} · {}x", names::clock(self.deck.length()), mind::stretch::times(self.deck.percent()));
        if view.now.bar.0 == 0 { view.now.bar = (self.deck.length(), self.marks.clone()); }
        view.draw();
    }
}

// The name a recording begun now gets: the time, or the next second none has yet; a number with no clock.
fn free_stem() -> String {
    let taken = |stem: &str| taken(&names::part(stem, 1, names::WAV));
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

// The files of `PLACE`'s directory `within`: the recordings there may be, and when each was last written; those kept beside.
fn files(within: &str) -> (Vec<(String, u32)>, Vec<String>) {
    let (mut found, mut beside) = (Vec::new(), Vec::new());
    let _ = Dir::open(&path(within)).and_then(|dir| dir.list(|e| {
        let name = e.name_str();
        if e.is_dir { return; }
        if names::split(name).is_some() { found.push((String::from(name), e.modified)); } else if name.ends_with(".json") { beside.push(String::from(name)); }
    }));
    (found, beside)
}

// The recordings there are, newest first. One whose stop never came is completed: only its header is written, and what
// a cut left of a frame goes, so a recording another `rec` makes meanwhile comes to no harm. A file with a name
// `rec` does not give is one it was renamed to when it is whole, and else left alone.
fn look() -> Vec<Kept> {
    let (found, beside) = files("");
    let mut kept = Vec::new();
    for (name, modified) in found {
        let ours = names::ours(&name);
        let Length { format, frames, bytes } = match if ours { complete(&name) } else { whole(&name) } { Ok(Some(whole)) => whole, Ok(None) => continue, Err(error) => { mind::println!("[REC] {}: {:?}", name, error); continue; } };
        let ms = frames * 1000 / format.rate as u64;
        let notes = names::notes(&name);
        let notes = if beside.contains(&notes) { read_notes(&notes, ms) } else { Notes::default() };
        let mut more = String::new();
        for (n, before, thing) in [(notes.marks.len(), "", "mark"), (notes.lost.len(), "sound lost ", "time")] { if n > 0 { more += &format!(" · {}{}", before, names::count(n, thing)); } }
        let (year, month, day, hour, minute, second) = mind::fs::fat_time(modified);
        let when = if ours { name.clone() } else { names::part(&names::stem((year, month, day), hour * 3600 + minute * 60 + second), 1, names::WAV) };
        kept.push((when, Kept { ms, bytes, channels: format.channels, more, title: name.clone(), name }));
    }
    kept.sort_by(|a, b| names::order(&a.0, &b.0));
    kept.into_iter().map(|(_, kept)| kept).collect()
}

// How long a recording of the trash still stays, from its name there.
fn stays(name: &str) -> Option<u32> {
    let ((year, month, day), _) = shelf::whence(name)?;
    shelf::stays(mind::rtc::days_from_civil(year, month, day), mind::rtc::local_now().map(|(days, _)| days))
}

// The recordings in the trash, the last thrown away first; those whose days are over are removed.
fn trash() -> Vec<Kept> {
    let mut kept = Vec::new();
    for (name, _) in files(shelf::TRASH).0 {
        let (Some((_, was)), left) = (shelf::whence(&name), stays(&name)) else { continue };
        let at = format!("{}/{}", shelf::TRASH, name);
        if left == Some(0) {
            match discard(&at) { Ok(()) => mind::println!("[REC] {}: {} DAYS IN THE TRASH, REMOVED", was, shelf::DAYS), Err(error) => mind::println!("[REC] {}: {:?}", at, error) }
            continue;
        }
        let Ok(Some(Length { format, frames, bytes })) = whole(&at) else { continue };
        let more = left.map_or(String::new(), |days| format!(" · {} left", names::count(days as usize, "day")));
        kept.push(Kept { ms: frames * 1000 / format.rate as u64, bytes, channels: format.channels, more, title: String::from(was), name: at });
    }
    kept.sort_by(|a, b| b.name.cmp(&a.name));
    kept
}

// A recording and what is kept beside it, gone.
fn discard(name: &str) -> Result<(), mind::fs::Error> {
    mind::fs::remove(&path(name))?;
    let _ = mind::fs::remove(&path(&names::notes(name)));
    Ok(())
}

// A recording under another name, in the trash or out of it. Its notes are written beside the new name first, and go
// from the old one last: a power cut between leaves it whole under one of the two, with its marks.
fn carry(from: &str, to: &str) -> Result<(), mind::fs::Error> {
    if from == to { return Ok(()); }
    let (old, new, same) = (names::notes(from), names::notes(to), from.eq_ignore_ascii_case(to));
    if !same && taken(to) { return Err(mind::fs::Error::Exists); }
    if !same {
        // What an earlier recording of that name left beside it is not this one's.
        let _ = mind::fs::remove(&path(&new));
        if exists(&old) {
            let mut file = File::create(&path(&new))?;
            file.write(read_notes(&old, u64::MAX).text(to.rsplit('/').next().unwrap_or(to)).as_bytes())?;
            file.flush()?;
        }
    }
    mind::fs::rename(&path(from), &path(to))?;
    if same { if exists(&old) { mind::fs::rename(&path(&old), &path(&new))?; } } else { let _ = mind::fs::remove(&path(&old)); }
    Dir::open(PLACE)?.flush()
}

fn exists(name: &str) -> bool { mind::fs::metadata(&path(name)).is_ok() }

// Whether there is a recording of that name, of whatever kind: two would have their marks in one file.
fn taken(name: &str) -> bool { names::split(name).is_some_and(|(stem, _)| names::KINDS.iter().any(|&kind| exists(&names::part(stem, 1, kind)))) }

fn kind(name: &str) -> &'static str { names::split(name).map_or(names::WAV, |(_, kind)| kind) }

// What the user asks of the list: a new name, the trash and back. `sure`: what was asked to be removed for good, once.
fn manage(view: &mut View, act: Act, sure: &mut Option<String>) {
    let asked_before = sure.take();
    if act == Act::Trash {
        let doing = if view.now.doing == Doing::Trash { Doing::Nothing } else { Doing::Trash };
        view.now = view::Now { doing, ..view::Now::default() };
        view.take(if doing == Doing::Trash { trash() } else { look() }, None);
        if doing == Doing::Trash { mind::println!("[REC] {} IN THE TRASH", view.kept.len()); }
        return;
    }
    let typed = matches!(act, Act::Named | Act::Leave).then(|| view.named()).flatten();
    let Some((name, title)) = view.chosen().map(|k| (k.name.clone(), k.title.clone())) else { return };
    let in_trash = view.now.doing == Doing::Trash;
    let done = match act {
        Act::Rename => { view.name(names::split(&title).map_or(title.as_str(), |(stem, _)| stem)); return; }
        Act::Named => match shelf::title(&typed.unwrap_or_default(), names::split(&name).map_or(names::WAV, |(_, kind)| kind)) {
            Ok(new) => carry(&name, &new).map(|()| { mind::println!("[REC] {} IS NOW {}", name, new); (Some(new.clone()), new) }),
            Err(why) => { view.said = String::from(why); return; }
        },
        Act::Delete if in_trash && asked_before.as_ref() != Some(&name) => { view.said = format!("{} cannot be got back then: once more to remove it", title); *sure = Some(name); return; }
        Act::Delete if in_trash => discard(&name).map(|()| { mind::println!("[REC] {} REMOVED FOR GOOD", title); (None, format!("{} is removed", title)) }),
        Act::Delete => mind::fs::mkdir(&path(shelf::TRASH)).and_then(|()| {
            let to = shelf::free(&shelf::thrown(mind::rtc::local_date_time().map(|(date, _)| date), &name), |to| taken(&format!("{}/{}", shelf::TRASH, to)));
            carry(&name, &format!("{}/{}", shelf::TRASH, to))
        }).map(|()| { mind::println!("[REC] {} INTO THE TRASH", name); (None, format!("{} is in the trash for {} days", name, shelf::DAYS)) }),
        Act::Restore => { let to = shelf::free(&title, taken); carry(&name, &to).map(|()| { mind::println!("[REC] {} BACK FROM THE TRASH", to); (None, format!("{} is back", to)) }) }
        _ => return,
    };
    match done {
        // The cursor goes with a recording renamed, and stays where it was when one is gone.
        Ok((at, said)) => { view.take(if in_trash { trash() } else { look() }, at.as_deref()); view.said = said; }
        Err(mind::fs::Error::Exists) => view.said = String::from("there is a recording of that name"),
        Err(error) => { mind::println!("[REC] {}: {:?}", name, error); view.said = format!("not done: {:?}", error); }
    }
}

fn read_notes(name: &str, ms: u64) -> Notes {
    let mut text = alloc::vec![0; 64 << 10];
    let size = File::open(&path(name)).and_then(|mut file| file.read(&mut text)).unwrap_or(0);
    Notes::read(&text[..size], ms).unwrap_or_else(|_| { mind::println!("[REC] {}: NOT READ", name); Notes::default() })
}

/// A recording's sound: its format, its frames and the bytes they take in the file.
struct Length { format: wav::Format, frames: u64, bytes: u64 }

// A recording as its header has it, if it is whole.
fn whole(name: &str) -> Result<Option<Length>, mind::fs::Error> {
    let (state, size) = state(name)?;
    Ok(match state {
        State::Whole(format, frames) => Some(Length { format, frames, bytes: sound(name, format, frames, size) }),
        // One completed after a cut, or still being written, says how much there is of it.
        State::Cut(format, frames) if kind(name) != names::WAV && frames > 0 => Some(Length { format, frames, bytes: sound(name, format, frames, size) }),
        _ => None,
    })
}

fn sound(name: &str, format: wav::Format, frames: u64, size: u64) -> u64 {
    match kind(name) { names::FLAC => size - flacenc::HEADER as u64, names::OPUS => size - opus::HEADER as u64, _ => frames * format.frame() as u64 }
}

fn state(name: &str) -> Result<(State, u64), mind::fs::Error> {
    let (mut head, file) = ([0; wav::HEADER], File::open(&path(name))?);
    let size = file.size() as u64;
    if kind(name) == names::OPUS { return Ok((speech::state(&Reel(file), size), size)); }
    let got = file.read_at(0, &mut head)?;
    Ok((if kind(name) == names::FLAC { stream::state(&head[..got], size) } else { wav::state(&head[..got], size) }, size))
}

// The end of the last whole block or page of a stream whose stop never came, and the frames up to it.
fn last(name: &str) -> Result<Option<(u64, u64)>, mind::fs::Error> {
    let file = File::open(&path(name))?;
    let size = file.size() as u64;
    if kind(name) == names::OPUS { return Ok(speech::last(&Reel(file), size).map(|(end, frames, _)| (end, frames))); }
    Ok(stream::Reader::open(Reel(file), size).and_then(|mut reader| reader.last()))
}

// The recording `name`, completed if its stop never came; None: no sound in it, or not `rec`'s.
fn complete(name: &str) -> Result<Option<Length>, mind::fs::Error> {
    let (state, size) = state(name)?;
    let empty = || { mind::fs::remove(&path(name))?; mind::println!("[REC] {}: CUT BEFORE ANY SOUND WAS IN IT, REMOVED", name); Ok(None) };
    let (format, said) = match state {
        State::Whole(..) => return whole(name),
        State::Other => return Ok(None),
        State::Empty => return empty(),
        State::Cut(format, frames) => (format, frames),
    };
    let kind = kind(name);
    let (end, frames) = if kind == names::WAV { (wav::HEADER as u64 + said * format.frame() as u64, said) } else {
        match last(name)? {
            // Completed before, and nothing was written since.
            Some((end, frames)) if end == size && frames == said => return whole(name),
            Some(last) => last,
            None if size < if kind == names::FLAC { flacenc::HEADER + flacenc::LONGEST } else { opus::HEADER + opus::PAGE } as u64 => return empty(),
            None => { mind::println!("[REC] {}: NO WHOLE BLOCK OF SOUND NEAR ITS END, LEFT AS IT IS", name); return Ok(None); }
        }
    };
    let mut file = File::open_mode(&path(name), MODE_WRITE)?;
    // One that has grown meanwhile is still being written.
    if end < size && file.size() as u64 == size { file.truncate(end as usize)?; }
    match kind {
        names::FLAC => file.write_at(0, &flacenc::head(format.rate, format.channels, &flacenc::Whole { frames, ..Default::default() })).map(|_| ())?,
        // Its pages count the frames: with what a cut left of one gone, nothing is to be written.
        names::OPUS => {}
        _ => file.write_at(0, &wav::header(format, Some((end - wav::HEADER as u64) as u32))).map(|_| ())?,
    }
    file.flush()?;
    mind::println!("[REC] {}: ITS STOP NEVER CAME, COMPLETED WITH {} MS", name, frames * 1000 / format.rate as u64);
    Ok(Some(Length { format, frames, bytes: sound(name, format, frames, end) }))
}

// The kind of files the user chose in the list, kept beside the recordings; WAV until then.
fn chosen_kind() -> &'static str {
    let mut text = [0; 64];
    let size = File::open(&path(CHOICES)).and_then(|mut file| file.read(&mut text)).unwrap_or(0);
    core::str::from_utf8(&text[..size]).ok().and_then(|text| names::kind(text.trim().strip_prefix("format=")?)).unwrap_or(names::WAV)
}

fn keep_kind(kind: &str) -> Result<(), mind::fs::Error> {
    let mut file = File::create(&path(CHOICES))?;
    file.write(format!("format={}\n", &kind[1..]).as_bytes())?;
    file.flush()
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
    mind::about!("rec — a voice recorder: the microphone into WAV, FLAC or Opus files in data/recordings/.\nUsage: rec [TIME] [--mono|--stereo] [--format wav|flac|opus] [--split TIME] [--wav FILE]\nR records, Space pauses (the microphone is let go) and goes on, M marks the place, S stops, Q or Esc stops and closes; the words of the bottom line do the same by a press. With TIME (30, 90s, 5m, 2h) it records at once, for that long, and ends. A file is 16-bit at 48 kHz, named by the date and time it began (2026-12-13_1423_07.wav): WAV has the sound as it is, FLAC the same sound in fewer bytes, OPUS speech alone in 3 KB a second; F in the list goes from one to the next, which is remembered, and --format says it for one run. It has one channel where both carry the same sound, or as --mono or --stereo says; after an hour, or --split, it goes on in a new one (…-2.wav) with nothing lost between. Sound is written every second, so a power cut loses at most the last one, and the next start completes the file. The marks, and where sound was lost, are kept beside it (.json). It stops by itself when the disk has only its reserve left: a twentieth of it, at most 256 MB.\nThe list has the recordings there are. Enter, or a press on the one under the cursor, plays it: Space pauses, the left and right arrows go 10 s back and on, - and + play it from half to twice as fast at the same pitch, B and N go from mark to mark, a press on the bar goes to that place, S stops. N gives a recording another name, D puts it into the trash, where it stays for 30 days, T shows the trash: R brings one back, D pressed twice removes it for good.\n--wav records a 48 kHz WAV file at its own pace instead of the microphone, for tests.");
    let Some(mut options) = options(mind::process::args_str()) else { mind::println!("USAGE: {}", USAGE); return };
    let mut input = match options.wav.as_deref().map_or(Ok(Input::Microphone), Input::file) { Ok(input) => input, Err(why) => { mind::println!("[REC] {}", why.to_uppercase()); return; } };
    let mut view = View::open(boot);
    if !view.shows() && options.seconds.is_none() { mind::println!("[REC] NO SCREEN: SAY FOR HOW LONG ({})", USAGE); return; }
    let mut session = None;
    match confine() {
        Ok(()) => {
            trash();
            let kind = *options.kind.get_or_insert_with(chosen_kind);
            view.records = names::called(kind);
            view.take(look(), None);
            mind::println!("[REC] {} RECORDINGS IN {}", view.kept.len(), PLACE);
            if options.seconds.is_some() {
                match Session::begin(&mut input, &options) { Ok(begun) => session = Some(begun), Err(why) => { mind::println!("[REC] {}", why.to_uppercase()); return; } }
            }
        }
        Err(why) => { mind::println!("[REC] {}", why.to_uppercase()); if !view.shows() || options.seconds.is_some() { return; } view.said = why; }
    }
    let (mut drawn, mut playing, mut sure) = (0, None::<Playing>, None);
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
            let mut last = String::new();
            if let Some(ended) = session.take() { (view.said, last) = ended.end(&mut input, &why); }
            if options.seconds.is_some() || act == Some(Act::Quit) { break; }
            view.now = view::Now::default();
            view.take(look(), Some(&last));
            view.draw();
        } else if let (Some(act), None) = (act, &session) {
            // The list, and the recording played from it.
            match act {
                Act::Play | Act::Stop => {
                    if let Some(was) = playing.take() { was.end(); view.now = view::Now::default(); }
                    if act == Act::Play { if let Some(name) = view.chosen().map(|k| k.name.clone()) {
                        match Playing::open(&name) { Ok(begun) => playing = Some(begun), Err(why) => { mind::println!("[REC] {}", why.to_uppercase()); view.said = why; } }
                    } }
                }
                Act::Format => {
                    let kind = names::next(options.kind.unwrap_or(names::WAV));
                    (options.kind, view.records) = (Some(kind), names::called(kind));
                    mind::println!("[REC] RECORDS {} FROM NOW ON", view.records);
                    if let Err(error) = keep_kind(kind) { view.said = format!("{} until rec is closed: the choice is not kept: {:?}", view.records, error); }
                }
                act => match &mut playing { Some(playing) => view.said = playing.asked(act), None => manage(&mut view, act, &mut sure) },
            }
            view.draw();
        }
        if act == Some(Act::Quit) { break; }
        // Whether the next turn may wait.
        let mut rest = playing.is_none();
        if let Some(on) = &mut playing {
            match on.turn() {
                Ok((false, idle)) => { rest = idle; if act.is_some() || now_ms() >= drawn + DRAW_MS && !on.held { drawn = now_ms(); on.show(&mut view); } }
                ended => {
                    if let Err(why) = ended { mind::println!("[REC] {}", why.to_uppercase()); view.said = why; }
                    if let Some(on) = playing.take() { on.end(); }
                    view.now = view::Now::default();
                    view.draw();
                }
            }
        }
        match &mut session {
            Some(session) => {
                if act.is_some() || now_ms() >= drawn + DRAW_MS && !session.paused { drawn = now_ms(); session.show(&mut view); }
                // With more to write, the microphone is read again at once.
                if session.paused { mind::time::sleep(50); } else if !session.behind { mind::time::sleep(10); }
            }
            None if playing.is_some() => if rest { mind::time::sleep(10); },
            None => { mind::time::sleep(50); }
        }
    }
    if let Some(on) = playing { on.end(); }
    mind::input::pointer(false);
    mind::println!("[REC] DONE");
}
