//! camera as an application (267-APP-0282): the camera's picture, a shutter with a self-timer, photos and videos kept by
//! the date and time they were taken at, each with a file beside it that says where they come from.
use crate::buttons::{Buttons, Press};
use crate::canvas::{foot, Canvas, BRIGHT, DIM, GROUND, TEXT, TEXT_LINE};
use crate::place::Place;
use crate::recording::{Capture, Files, Film};
use crate::shots::{self, Kind, Taken};
use crate::stream::{Buffer, Cameras, Shape};
use crate::{bmp_file, names, repair};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_STOREFS, SLOT_VFS};
use mind::fs::{self, Dir, File, MODE_CREATE, MODE_NEW, MODE_WRITE};
use mind::idl::video::Frame;
use mind::input::Input;
use mind::ipc::Endpoint;
use mind::jpeg::Encoder;
use mind::keys::{Code, Key};

/// The quality of a photo; a video's frames are smaller.
const QUALITY: u8 = 92;
/// The clients of the photos' and the videos' directories, once every wider one is given up.
const SCOPES: [usize; 2] = [SLOT_VFS, SLOT_STOREFS];
/// The part of the disk left free, and the most that is, as `rec` does.
const RESERVE_PART: u64 = 20;
const RESERVE_MOST: u64 = 256 << 20;
/// A video ends when no more than this is left to it.
const LAST: u64 = 2 << 20;
/// A key held repeats itself: a shutter pressed again sooner is the same press.
const HELD_MS: u64 = 600;
/// And one pressed while a photo or a video was written comes within this of its end.
const QUEUED_MS: u64 = 100;
/// How long the picture's edge is lit after a photo.
const FLASH_MS: u64 = 250;
const RED: u32 = 0xFF_5050;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Act { Shutter, Kind, Timer, Mode(bool), Camera, Format, Sound, Back, Quit }

const PHOTO: Buttons<Act> = &[("Space photo", Act::Shutter), ("V video", Act::Kind), ("T timer", Act::Timer), ("M size", Act::Mode(true)), ("N camera", Act::Camera), ("F format", Act::Format), ("Q close", Act::Quit)];
const VIDEO: Buttons<Act> = &[("Space record", Act::Shutter), ("V photo", Act::Kind), ("T timer", Act::Timer), ("M size", Act::Mode(true)), ("N camera", Act::Camera), ("A sound", Act::Sound), ("Q close", Act::Quit)];
const COUNTING: Buttons<Act> = &[("Space cancel", Act::Shutter), ("Q close", Act::Quit)];
const RECORDING: Buttons<Act> = &[("Space stop", Act::Shutter), ("Q close", Act::Quit)];

/// The height under the picture, in whole rows of cells: two lines of text, and as many lines of buttons as any state
/// needs, so that the picture stays where it is.
fn bars(width: usize) -> usize { (2 * TEXT_LINE + [PHOTO, VIDEO, COUNTING, RECORDING].map(|b| foot(b, width)).into_iter().max().unwrap_or(0)).next_multiple_of(16) }

fn now_ms() -> u64 { mind::time::monotonic_ns() / 1_000_000 }

struct App<'a> {
    canvas: Canvas, cameras: &'a mut Cameras,
    kind: Kind, /** What a photo and a video are taken in, and the stream's. */ shapes: [Shape; 2], shape: Shape, /** The size was asked for: it stays with another camera. */ asked: bool,
    place: Place, timer: u64, bmp: bool, sound: bool,
    /// When the timer runs out; the shutter's last press; until when the picture's edge is lit.
    due: Option<u64>, pressed: Option<u64>, flash: u64,
    /// A video about to begin with the next frame, the microphone on; the one under way, how many of its files are told of.
    begins: Option<(Option<Capture>, Option<Taken>)>, film: Option<Film>, taken: Option<Taken>, told: usize,
    /// Why nothing can be kept; what the disk has room for, and when it was asked.
    kept: Result<(), String>, room: u64, asked_ms: u64,
    said: String, /** What the lines under the picture showed last. */ drawn: (String, String, String, u32), button: Press, photos: u32, videos: u32,
}

/// Runs until it is closed; `asked`: the size and rate the command line names. Returns what it did.
pub fn run(boot: &'static BootInfo, cameras: &mut Cameras, asked: Option<Shape>) -> Result<String, String> {
    let kept = confine();
    if kept.is_ok() { complete(); }
    let shapes = [Kind::Photo, Kind::Video].map(|kind| asked.unwrap_or_else(|| best(cameras, kind)));
    let shape = shapes[Kind::Photo as usize];
    let (shape, mut buffer) = cameras.open(shape)?;
    let size = shots::window((shape.width, shape.height), (boot.width, boot.height), bars);
    let Some(canvas) = Canvas::open(boot, size, &cameras.title()) else { return Err(String::from("no screen")) };
    cameras.opened(shape);
    let said = match &kept { Ok(()) => String::new(), Err(why) => why.clone() };
    let mut app = App {
        canvas, cameras, kind: Kind::Photo, shapes, shape, asked: asked.is_some(), place: Place::new((1, 1), 1, 1, true), timer: 0, bmp: false, sound: true,
        due: None, pressed: None, flash: 0, begins: None, film: None, taken: None, told: 0, kept, room: 0, asked_ms: 0,
        said, drawn: Default::default(), button: Press::default(), photos: 0, videos: 0,
    };
    app.lay();
    let result = app.live(&mut buffer);
    app.stop("");
    mind::input::pointer(false);
    result.map(|frames| format!("SHOWN {} FRAMES, {} PHOTOS AND {} VIDEOS TAKEN", frames, app.photos, app.videos))
}

// The size and rate for a photo or a video by the camera's modes, or the most it says it gives.
fn best(cameras: &Cameras, kind: Kind) -> Shape {
    let modes = cameras.modes.iter().enumerate().filter(|(_, m)| m.offered).map(|(i, m)| (m.width as usize, m.height as usize, m.rate, i));
    shots::best(modes, kind).map_or_else(|| cameras.most(), |index| Shape::of(&cameras.modes[index]))
}

// Every wider client of the files is given up for one of the photos' directory and one of the videos' (MC-3.1).
fn confine() -> Result<(), String> {
    if mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT { return Err(String::from("nothing can be kept: no client that writes files was lent")); }
    let failed = |e| format!("nothing can be kept: {:?}", e);
    let dirs = [Kind::Photo, Kind::Video].map(|kind| Dir::create(kind.place()));
    for slot in SCOPES { let _ = mind::ipc::drop_cap(slot); }
    let made = dirs.into_iter().zip(SCOPES).try_for_each(|(dir, slot)| dir.and_then(|dir| dir.scope(true, slot)).map(drop).map_err(failed));
    let _ = mind::ipc::drop_cap(SLOT_FILE);
    made
}

// The files named from now on are those of this kind's directory.
fn within(kind: Kind) { fs::use_scope(Endpoint(SCOPES[kind as usize]), kind.place()); }

fn path(kind: Kind, name: &str) -> String { format!("{}/{}", kind.place(), name) }

// What the disk has free, less what is left to the system.
fn room(kind: Kind) -> Result<u64, fs::Error> {
    let volume = Dir::open(kind.place())?.volume()?;
    Ok(volume.free.saturating_sub((volume.bytes / RESERVE_PART).min(RESERVE_MOST)))
}

// The videos whose end never came, the power gone or the window closed, are made whole; one that still grows is another
// program's, and is left alone.
fn complete() {
    within(Kind::Video);
    let mut cut = Vec::new();
    let _ = fs::list(Kind::Video.place(), |e| if !e.is_dir && e.name_str().ends_with(".avi") { cut.push((path(Kind::Video, e.name_str()), e.size as usize)); });
    cut.retain(|(path, _)| repair::cut(path));
    if cut.is_empty() { return; }
    mind::time::sleep(1000);
    for (path, size) in cut {
        if File::open(&path).map_or(true, |file| file.size() != size) { continue; }
        match repair::repair(&path) {
            Ok(repaired) if repaired.frames == 0 => {
                for path in [&path, &shots::beside(&path)] { let _ = fs::remove(path); }
                mind::println!("[CAMERA] {}: CUT BEFORE ITS FIRST PICTURE, REMOVED", path);
            }
            Ok(repaired) => mind::println!("[CAMERA] {}", repaired.line(&path)),
            Err(why) => mind::println!("[CAMERA] {}", why),
        }
    }
}

// Writes a new file whole, or leaves none.
fn write(path: &str, bytes: &[u8]) -> Result<(), fs::Error> {
    let mut file = File::open_mode(path, MODE_WRITE | MODE_CREATE | MODE_NEW)?;
    let written = file.write_at(0, bytes).and_then(|_| file.flush());
    if written.is_err() { drop(file); let _ = fs::remove(path); }
    written
}

impl App<'_> {
    // What a frame of the stream goes into, after another size of the window or of the stream.
    fn lay(&mut self) {
        let area = self.area();
        self.place = Place::new(area, self.shape.width, self.shape.height, true);
        self.canvas.screen().clear(GROUND);
        self.drawn = Default::default();
        self.lines();
        self.canvas.show_all();
    }

    fn area(&self) -> (usize, usize) { (self.canvas.width, self.canvas.height.saturating_sub(bars(self.canvas.width)).max(1)) }

    fn live(&mut self, buffer: &mut Buffer) -> Result<u32, String> {
        let mut frames = 0;
        loop {
            let (frame, pixels) = match buffer.read(self.shape.bytes()) {
                Ok(read) => read,
                Err(_) if self.cameras.followed => { *buffer = self.alone()?; self.lay(); continue; }
                Err(why) => return Err(why),
            };
            frames += 1;
            if let Some((capture, taken)) = self.begins.take() { self.begin(capture, taken, frame); }
            self.filming(Film::sound);
            if self.canvas.resized() { self.lay(); }
            self.draw(pixels);
            self.filming(|film| { film.sound()?; film.take(frame, pixels).map(drop) });
            self.notes();
            let mut acts = Vec::new();
            while let Some(input) = mind::input::read_input() { acts.extend(self.asked(input)); }
            if self.due.is_some_and(|at| now_ms() >= at) { self.due = None; self.shoot(frame, pixels); }
            for act in acts {
                if act == Act::Quit { return Ok(frames); }
                match self.act(act) {
                    Asked::Nothing => {}
                    Asked::Quit => return Ok(frames),
                    Asked::Shot => self.shoot(frame, pixels),
                    // The frame just drawn went with the stream it was of.
                    Asked::Stream(new) => { *buffer = new; self.lay(); break; }
                }
            }
            self.lines();
            mind::windowed::flush();
        }
    }

    // The program whose stream was followed gave the camera back: a video ends whole, and the camera is this program's.
    fn alone(&mut self) -> Result<Buffer, String> {
        mind::println!("[CAMERA] THE STREAM FOLLOWED ENDED");
        self.stop("the other program's stream ended");
        let (shape, buffer) = self.cameras.again(self.shapes[self.kind as usize])?;
        self.shape = shape;
        self.cameras.opened(shape);
        Ok(buffer)
    }

    // The picture in its place, the seconds left over it, its edge lit after a photo.
    fn draw(&mut self, pixels: &[u32]) {
        let (now, stride) = (now_ms(), self.canvas.width);
        self.place.draw(pixels, self.shape.width, self.canvas.pixels(), stride);
        let (x, y, w, h) = (self.place.x0, self.place.y0, self.place.columns.len(), self.place.rows.len());
        let screen = self.canvas.screen();
        if let Some(due) = self.due {
            let text = format!("{}", due.saturating_sub(now).div_ceil(1000).max(1));
            let scale = (h / 24).clamp(2, 24);
            let (left, top) = (x + w.saturating_sub(text.len() * 8 * scale) / 2, y + h.saturating_sub(8 * scale) / 2);
            for (shift, colour) in [(scale / 2, 0), (0, 0xFF_FFFF)] { screen.text(left + shift, top + shift, text.as_bytes(), scale, colour, None); }
        }
        if now < self.flash { let e = 6.min(w / 2).min(h / 2); for (x, y, w, h) in [(x, y, w, e), (x, y + h - e, w, e), (x, y, e, h), (x + w - e, y, e, h)] { screen.fill(x, y, w, h, 0xFF_FFFF); } }
        self.canvas.show(x, y, w, h);
        mind::windowed::flush();
    }

    // The lines under the picture, when they say something else.
    fn lines(&mut self) {
        let (state, right, colour) = match (&self.film, self.due) {
            (Some(film), _) => {
                let (ms, bytes) = film.so_far();
                let left = if ms < 2000 { format!("{} left", names::size(self.room)) } else { names::left(self.room.saturating_mul(ms) / (bytes.max(1) * 1000)) };
                (format!("● {} · {}", names::clock(ms), names::size(bytes)), left, RED)
            }
            (None, Some(due)) => (format!("{} in {} s", if self.kind == Kind::Photo { "A photo" } else { "Recording" }, due.saturating_sub(now_ms()).div_ceil(1000).max(1)), String::new(), BRIGHT),
            _ => {
                if self.kept.is_ok() && now_ms() >= self.asked_ms { self.look(); }
                (shots::state(self.kind, self.bmp, self.sound, self.timer), if self.kept.is_ok() { format!("{} left", names::size(self.room)) } else { String::new() }, TEXT)
            }
        };
        let said = if self.said.is_empty() { format!("{}, {}", self.cameras.name(), self.cameras.mode_text) } else { self.said.clone() };
        let shown = (state, right, said, colour);
        if shown == self.drawn { return; }
        let (width, height, top) = (self.canvas.width, self.canvas.height, self.area().1);
        self.canvas.screen().fill(0, top, width, height.saturating_sub(top), GROUND);
        let tail = shown.1.chars().count() * 8;
        self.canvas.text(8, top + 2, width.saturating_sub(tail + 24), &shown.0, colour);
        self.canvas.text(width.saturating_sub(tail + 8), top + 2, tail, &shown.1, DIM);
        self.canvas.text(8, top + TEXT_LINE + 2, width.saturating_sub(16), &shown.2, if self.said.is_empty() { DIM } else { BRIGHT });
        let buttons = self.buttons();
        self.canvas.buttons(buttons);
        self.drawn = shown;
        self.canvas.show(0, top, width, height - top);
    }

    fn buttons(&self) -> Buttons<Act> {
        if self.film.is_some() || self.begins.is_some() { RECORDING } else if self.due.is_some() { COUNTING } else if self.kind == Kind::Photo { PHOTO } else { VIDEO }
    }

    // The room on the disk, asked once a second.
    fn look(&mut self) { within(self.kind); (self.room, self.asked_ms) = (room(self.kind).unwrap_or(0), now_ms() + 1000); }

    fn asked(&mut self, input: Input) -> Option<Act> {
        let key = match input {
            Input::Key(event) => Key::from_event(event.to_word())?,
            Input::Pointer(pointer) => {
                self.canvas.point();
                if !self.button.down(pointer.buttons & 1 != 0) { return None; }
                let at = self.canvas.at(&pointer);
                return if at.1 < self.area().1 { Some(Act::Shutter) } else { self.canvas.button(self.buttons(), at) };
            }
        };
        match key.code() {
            Code::Enter => Some(Act::Shutter),
            Code::Esc => Some(Act::Back),
            Code::Tab => Some(Act::Camera),
            _ => match key.latin()? {
                ' ' => Some(Act::Shutter),
                'q' | 'Q' => Some(Act::Quit), 'v' | 'V' => Some(Act::Kind), 't' | 'T' => Some(Act::Timer), 'n' | 'N' => Some(Act::Camera),
                'm' => Some(Act::Mode(true)), 'M' => Some(Act::Mode(false)),
                'f' | 'F' if self.kind == Kind::Photo => Some(Act::Format), 'a' | 'A' if self.kind == Kind::Video => Some(Act::Sound),
                _ => None,
            },
        }
        // A shutter held down is one press of it.
        .filter(|&act| act != Act::Shutter || self.pressed.replace(now_ms()).is_none_or(|before| now_ms() - before >= HELD_MS))
    }

    // Something was written, which may have taken longer than a key held is known for: the presses that waited are the one before.
    fn written(&mut self) { self.pressed = self.pressed.map(|pressed| pressed.max((now_ms() + QUEUED_MS).saturating_sub(HELD_MS))); }

    fn act(&mut self, act: Act) -> Asked {
        let busy = self.film.is_some() || self.begins.is_some();
        match act {
            Act::Quit => return Asked::Quit,
            Act::Shutter | Act::Back if busy => self.stop(""),
            Act::Shutter | Act::Back if self.due.is_some() => { self.due = None; self.said = String::from("the timer is stopped"); mind::println!("[CAMERA] THE TIMER IS STOPPED"); }
            Act::Back => return Asked::Quit,
            Act::Shutter => {
                if let Err(why) = &self.kept { self.said = why.clone(); return Asked::Nothing; }
                if self.timer == 0 { return Asked::Shot; }
                (self.due, self.said) = (Some(now_ms() + self.timer * 1000), String::new());
                mind::println!("[CAMERA] A {} IN {} S", self.kind.word().to_uppercase(), self.timer);
            }
            _ if busy || self.due.is_some() => {}
            Act::Timer => { self.timer = shots::next_timer(self.timer); self.said.clear(); }
            Act::Format => { self.bmp = !self.bmp; self.said.clear(); }
            Act::Sound => { self.sound = !self.sound; self.said.clear(); }
            Act::Kind => {
                self.kind = self.kind.other();
                (self.asked_ms, self.said) = (0, String::new());
                mind::println!("[CAMERA] {}S NOW", self.kind.word().to_uppercase());
                let shape = self.shapes[self.kind as usize];
                if shape != self.shape && !self.cameras.followed { return self.reshape(shape); }
            }
            Act::Mode(_) if self.cameras.followed => self.said = String::from("another program holds the camera, and chose its size"),
            Act::Mode(forward) => match self.cameras.step(forward) {
                Some(shape) => return self.reshape(shape),
                None => { mind::println!("[CAMERA] ONE MODE ONLY: {} OFFERS {} OF {} MODES", self.cameras.name(), self.cameras.offered().iter().filter(|o| **o).count(), self.cameras.modes.len()); self.said = String::from("the camera has one size only"); }
            },
            Act::Camera => {
                let (asked, before, kind) = (self.asked, self.shape, self.kind);
                match self.cameras.next(before, |cameras| if asked { before } else { best(cameras, kind) }) {
                    Ok((shape, buffer)) => {
                        self.shapes = if asked { [before; 2] } else { [Kind::Photo, Kind::Video].map(|kind| best(self.cameras, kind)) };
                        self.shape = shape;
                        self.said.clear();
                        return Asked::Stream(buffer);
                    }
                    Err(why) => self.said = why,
                }
            }
        }
        Asked::Nothing
    }

    // The stream at another size and rate, which this kind is taken in from now on.
    fn reshape(&mut self, shape: Shape) -> Asked {
        match self.cameras.reshape(self.shape, shape) {
            Ok((got, buffer)) => { (self.shape, self.shapes[self.kind as usize]) = (got, shape); self.said.clear(); Asked::Stream(buffer) }
            Err(why) => { self.said = format!("{}x{} at {}/s did not open: {}", shape.width, shape.height, shape.rate, why); Asked::Nothing }
        }
    }

    // The shutter: the frame on the screen is the photo; a video begins with the next one, the microphone on by then.
    fn shoot(&mut self, frame: Frame, pixels: &[u32]) {
        let taken = mind::rtc::local_date_time();
        if self.kind == Kind::Photo {
            self.said = match self.photo(frame, pixels, taken) {
                Ok(name) => { (self.photos, self.flash) = (self.photos + 1, now_ms() + FLASH_MS); format!("{} is kept", name) }
                Err(why) => { mind::println!("[CAMERA] NO PHOTO: {}", why); format!("not kept: {}", why) }
            };
            self.asked_ms = 0;
            self.written();
            return;
        }
        self.look();
        self.said.clear();
        if self.room < LAST { self.said = String::from("the disk is full"); return; }
        let capture = if self.sound { Capture::start().map_err(|why| { mind::println!("[CAMERA] NO SOUND: {}", why); self.said = String::from("without sound: no microphone, or another program has it"); }).ok() } else { None };
        self.begins = Some((capture, taken));
    }

    fn photo(&self, frame: Frame, pixels: &[u32], taken: Option<Taken>) -> Result<String, String> {
        within(Kind::Photo);
        let (width, height) = (self.shape.width, self.shape.height);
        let bytes = if self.bmp { bmp_file(pixels, width, height) } else {
            let mut jpeg = Vec::new();
            Encoder::new(QUALITY).encode(pixels, width, height, width, &mut jpeg);
            shots::insert(&mut jpeg, &shots::exif(self.cameras.name(), taken));
            jpeg
        };
        if room(Kind::Photo).map_err(|e| format!("{:?}", e))? < bytes.len() as u64 { return Err(String::from("the disk is full")); }
        let name = format!("{}.{}", stem(Kind::Photo, taken), if self.bmp { "bmp" } else { "jpg" });
        let path = path(Kind::Photo, &name);
        write(&path, &bytes).map_err(|e| format!("{}: {:?}", path, e))?;
        mind::println!("[CAMERA] PHOTO {}: {}X{}, FRAME {}, {} BYTES", path, width, height, frame.sequence, bytes.len());
        self.tell(Kind::Photo, &path, taken);
        Ok(name)
    }

    // What is known of a photo or a video, in a file beside it. The picture is what counts: without the file it is kept.
    fn tell(&self, kind: Kind, path: &str, taken: Option<Taken>) {
        let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
        let text = shots::told(kind, name, self.cameras.name(), &self.cameras.mode_text, (self.shape.width, self.shape.height), taken, mind::rtc::zone().minutes());
        let beside = shots::beside(path);
        // One of an earlier picture, thrown away since, gives way.
        let _ = fs::remove(&beside);
        if let Err(error) = write(&beside, text.as_bytes()) { mind::println!("[CAMERA] {}: {:?}", beside, error); }
    }

    fn begin(&mut self, capture: Option<Capture>, taken: Option<Taken>, frame: Frame) {
        within(Kind::Video);
        let sound = if capture.is_some() { "WITH SOUND" } else { "NO SOUND" };
        match Film::start(Files::Named(Kind::Video.place(), stem(Kind::Video, taken)), u32::MAX, self.shape, capture, frame) {
            Ok(film) => { mind::println!("[CAMERA] RECORDING {}, {}", film.files()[0], sound); (self.film, self.taken, self.told) = (Some(film), taken, 0); }
            Err(why) => { mind::println!("[CAMERA] NO VIDEO: {}", why); self.said = format!("not recorded: {}", why); }
        }
        self.written();
    }

    // A step of the video under way, which ends when it fails or the disk is full.
    fn filming(&mut self, step: impl FnOnce(&mut Film) -> Result<(), String>) {
        let Some(film) = &mut self.film else { return };
        if let Err(why) = step(film) { self.stop(&why); return; }
        if now_ms() >= self.asked_ms { self.look(); if self.room < LAST { self.stop("the disk is full"); } }
    }

    // The video's files not told of yet.
    fn notes(&mut self) {
        while let Some(path) = self.film.as_ref().and_then(|film| film.files().get(self.told)).cloned() { self.told += 1; self.tell(Kind::Video, &path, self.taken); }
    }

    // The video ends, `why` when it was not asked to, and is made whole.
    fn stop(&mut self, why: &str) {
        self.begins = None;
        let Some(film) = self.film.take() else { return };
        within(Kind::Video);
        if !why.is_empty() { mind::println!("[CAMERA] THE VIDEO ENDS: {}", why); }
        let name = film.files().last().map_or("", |path| path.rsplit_once('/').map_or(path.as_str(), |(_, name)| name));
        let name = String::from(name);
        let said = match film.end() {
            Ok(done) => { mind::println!("[CAMERA] {}", done); self.videos += 1; format!("{} is kept", name) }
            Err(error) => { mind::println!("[CAMERA] {} IS NOT COMPLETE: {}", name, error); format!("{} is not complete: {}", name, error) }
        };
        self.said = if why.is_empty() { said } else { format!("{}; {}", why, said) };
        self.asked_ms = 0;
        self.written();
    }
}

/// What an act leaves to the loop that holds the frame and its buffer.
enum Asked { Nothing, Quit, Shot, Stream(Buffer) }

// The name of what is taken now, without its ending: the date and time, or a number on a machine with no clock; one no
// photo or video has, whatever its format, as each has a file beside it of the same name.
fn stem(kind: Kind, taken: Option<Taken>) -> String {
    let used = |stem: &str| ["jpg", "bmp", "avi"].iter().any(|ending| File::open(&path(kind, &format!("{}.{}", stem, ending))).is_ok());
    match taken {
        Some((date, seconds)) => shots::free(&names::stem(date, seconds), used),
        None => (1..).map(|n| format!("{}-{:03}", kind.word(), n)).find(|stem| !used(stem)).unwrap_or_default(),
    }
}
