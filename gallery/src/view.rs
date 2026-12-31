//! One picture on the whole frame (267-APP-0281): fitted, or at a size of its own and moved, turned as its camera says; or
//! a video (267-APP-0283), whose picture is the frame that is due; or a picture that moves (267-APP-0389, 000-APP-0391).
use crate::album::File;
use crate::canvas::{Canvas, GROUND};
use crate::exif::Turn;
use crate::film::{clock, Film};
use crate::names;
use crate::look::{paint, Look};
use crate::reading::{now_ms, Moving, Picture, Read, Work};
use crate::wire::Ask;
use alloc::format;
use alloc::string::String;
use mind::apart::Bytes;
use mind::picture::shrunk;

/// The most dots of a picture held: 24 megapixels, 96 MB. A larger one is held shrunk to so many.
const HELD: usize = 24_000_000;
/// What is read in less is waited for: most pictures come at once, the one before them stays till then.
const SOON_MS: u32 = 300;

pub struct View {
    file: File, /** The file's bytes, while they are not being read and more dots may be asked for. */ data: Option<Bytes>,
    picture: Option<Picture>, why: String, /** How it is shown, and by how many quarters by hand. */ turn: Turn, by_hand: u8, pub look: Look, pub film: Option<Film>, pub moving: Option<Moving>,
    /** What is being read: since when, in nanoseconds, and whether it is all that can be had. */ work: Option<(Work, u64, bool)>,
    /** No more dots can be had. */ all: bool,
}

// The most dots held of a picture so large.
fn most((w, h): (usize, usize)) -> (usize, usize) {
    if w * h <= HELD { return (w, h); }
    let across = ((HELD as u64 * w as u64 / h as u64).isqrt() as usize).max(1);
    shrunk((w, h), (across, (HELD / across).max(1)))
}

// The sign that a video can be played, over the middle of its picture: a triangle on a dark square.
fn mark(canvas: &mut Canvas, (x, y): (usize, usize), room: usize) {
    let half = (room / 6).min(36);
    let screen = canvas.screen();
    screen.fill(x.saturating_sub(half), y.saturating_sub(half), 2 * half, 2 * half, GROUND);
    for row in 0..half { screen.fill(x.saturating_sub(half / 3), y + row - half / 2, row.min(half - row) * 5 / 3, 1, crate::canvas::TEXT); }
}

/// The largest file read before it is asked for: its bytes are held beside those of the one shown.
const AHEAD: u32 = 16 << 20;

/// A picture that the user may come to next, read before it is asked for (267-APP-0397): being read since when, in nanoseconds, or
/// read in so many milliseconds. One that could not be read is neither, and is tried again when it is shown.
pub struct Ahead { file: File, area: (usize, usize), by_hand: u8, work: Option<(Work, u64)>, read: Option<(Read, u64)> }

impl Ahead {
    /// It is read from now on. A video is not: it is opened by its index alone; nor is what is too large.
    pub fn new(file: File, area: (usize, usize), by_hand: u8) -> Self {
        let work = if names::is_video(&file.path) || file.size > AHEAD { None } else { asked(&file, area, by_hand).ok().map(|work| (work, mind::time::monotonic_ns())) };
        Self { file, area, by_hand, work, read: None }
    }
    /// It is that of this file, to be shown so.
    pub fn is(&self, file: &File, area: (usize, usize), by_hand: u8) -> bool { (&self.file, self.area, self.by_hand) == (file, area, by_hand) }
    pub fn busy(&self) -> bool { self.work.is_some() }
    /// Waits for it, so many milliseconds at most.
    pub fn wait(&mut self, ms: u32) {
        let Some((work, since)) = self.work.take() else { return };
        match work.wait(ms) {
            Err(work) => self.work = Some((work, since)),
            Ok(Err(_)) => {}
            Ok(Ok(read)) => { self.read = Some((read, (mind::time::monotonic_ns() - since) / 1_000_000)); mind::println!("[GALLERY] READ AHEAD: {}", self.file.path); }
        }
    }
}

// A picture's file is to be read, and of it as many dots as fit into `area` the way it is shown.
fn asked(file: &File, area: (usize, usize), by_hand: u8) -> Result<Work, String> {
    Work::file(&file.path, Ask::Picture { most: Turn::default().on(by_hand).size(area), upright: true })
}

impl View {
    /// It is read from now on, or was `ahead`, and there if that takes no time; `by_hand` are the quarters the user turned it by before.
    pub fn open(file: &File, area: (usize, usize), by_hand: u8, ahead: Option<Ahead>) -> Self {
        let mut view = Self { file: file.clone(), data: None, picture: None, why: String::new(), turn: Turn::default().on(by_hand), by_hand, look: Look::new((1, 1), area), film: None, moving: None, work: None, all: false };
        match ahead {
            Some(Ahead { read: Some((read, ms)), .. }) => view.came(Ok(read), ms, false),
            Some(Ahead { work: Some((work, since)), .. }) => view.begin(Ok(work), since, false),
            _ => view.begin(if names::is_video(&file.path) { Work::film(&file.path) } else { asked(file, area, by_hand) }, mind::time::monotonic_ns(), false),
        }
        view
    }

    fn begin(&mut self, work: Result<Work, String>, since: u64, all: bool) {
        match work {
            Ok(work) => {
                self.work = Some((work, since, all));
                if !self.wait(SOON_MS) { mind::println!("[GALLERY] {}: BEING READ{}", self.file.path, self.work.as_ref().and_then(|work| work.0.pid()).map_or(String::new(), |pid| format!(" BY PID={}", pid))); }
            }
            Err(why) => self.refuse(&why),
        }
    }

    /// Something of it is still being read.
    pub fn busy(&self) -> bool { self.work.is_some() }

    /// Waits for what is being read, so many milliseconds at most; whether anything came of it.
    pub fn wait(&mut self, ms: u32) -> bool {
        let Some((work, since, all)) = self.work.take() else { return false };
        let read = match work.wait(ms) { Ok(read) => read, Err(work) => { self.work = Some((work, since, all)); return false; } };
        self.came(read, (mind::time::monotonic_ns() - since) / 1_000_000, all);
        true
    }

    // What was read in `ms` milliseconds is what is shown.
    fn came(&mut self, read: Result<Read, String>, ms: u64, all: bool) {
        match read {
            Ok(Read::Film(file, movie, frames)) => {
                self.look = Look::new(self.turn.size((movie.width, movie.height)), self.look.area()).filling();
                self.film = Some(Film::new(&self.file.path, file, movie, frames));
                self.on();
            }
            Ok(Read::Picture(picture, data)) => {
                if self.picture.is_none() { self.turn = picture.exif.turn.on(self.by_hand); self.look = Look::new(self.turn.size(picture.stored), self.look.area()); }
                self.all = all || picture.coarse;
                if picture.of > 1 { self.moving = Some(Moving::new(data, &picture)); } else { self.data = (!self.all).then_some(data); }
                self.why.clear();
                mind::println!("[GALLERY] {}: {} {}x{}, {}x{} DOTS OF IT READ IN {} MS{}", self.file.path, picture.kind, picture.stored.0, picture.stored.1, picture.width, picture.height, ms, if picture.coarse { ", DAMAGED" } else { "" });
                self.picture = Some(picture);
                if let Some(moving) = &mut self.moving {
                    moving.go();
                    mind::println!("[GALLERY] MOVES: {} PICTURES, {}", moving.moves.of, moving.moves.times().map_or(String::from("FOR EVER"), |times| format!("{} TIMES", times)));
                }
            }
            Err(why) => self.refuse(&why),
        }
    }

    // The picture `at` of the moving one is held from now on; whether it could be read. One that could not is where it ends.
    fn take(&mut self, at: usize) -> bool {
        let to = if self.look.fitted() { self.turn.size(self.look.area()) } else { (HELD, HELD) };
        let Some(moving) = &mut self.moving else { return false };
        if let Err(why) = moving.take(at, to, &mut self.picture) {
            mind::println!("[GALLERY] {}: PICTURE {} OF {}: {}", self.file.path, at + 1, moving.moves.of, why.to_uppercase());
            moving.moves.ends(at);
            return false;
        }
        true
    }

    // The next picture of the moving one, if it is due.
    fn moved(&mut self) -> bool {
        let Some(at) = self.moving.as_mut().and_then(|moving| moving.moves.next(now_ms())) else { return false };
        let there = self.take(at);
        if let (Some(moving), true) = (&mut self.moving, there) { moving.shown(at); }
        there
    }

    /// The moving picture stands, or goes on.
    pub fn play(&mut self) {
        let Some(moving) = &mut self.moving else { return };
        if moving.moves.goes() { moving.moves.stop(); } else { moving.go(); }
        mind::println!("[GALLERY] {} PICTURE {}", if moving.moves.goes() { "MOVES FROM" } else { "STANDS AT" }, moving.moves.at + 1);
    }

    /// It stands, a picture further on or back.
    pub fn step(&mut self, by: isize) {
        let Some(at) = self.moving.as_mut().map(|moving| moving.moves.step(by)) else { return };
        if !self.take(at) { return; }
        if let Some(moving) = &mut self.moving { moving.shown(at); }
        mind::println!("[GALLERY] STANDS AT PICTURE {}", at + 1);
    }

    /// Whether something moves in it by itself, and the milliseconds until it is to be looked at again.
    pub fn wait_ms(&self) -> Option<u64> { match (&self.film, &self.moving) { (Some(film), _) => film.wait(), (_, Some(moving)) => moving.moves.wait(now_ms()), _ => None } }

    /// The picture of the video or of the moving one that is due is read, if it is not the one held; whether there is another one.
    pub fn on(&mut self) -> bool {
        if self.moving.is_some() { return self.moved(); }
        let to = self.turn.size(if self.look.fitted() { self.look.area() } else { most((HELD, HELD)) });
        let Some(frame) = self.film.as_mut().and_then(Film::due) else { return false };
        let Some(film) = &mut self.film else { return false };
        match film.take(frame, to) {
            Ok(picture) => { let before = self.picture.replace(picture); film.done(before); self.why.clear(); true }
            // The one before it stays.
            Err(why) => { if self.picture.is_none() { self.refuse(&why); } false }
        }
    }

    /// Reads as many dots of the picture as it is shown with, if those held are fewer: these stay until it has them.
    pub fn sharpen(&mut self) {
        if let Some(film) = &mut self.film {
            let wanted = self.turn.size(self.look.total());
            if self.picture.as_ref().is_some_and(|held| held.width < wanted.0.min(held.stored.0) || held.height < wanted.1.min(held.stored.1)) { film.again(); self.on(); }
            return;
        }
        let Some(held) = &self.picture else { return };
        let (most, wanted) = (most(held.stored), self.turn.size(self.look.total()));
        if held.width >= wanted.0.min(most.0) && held.height >= wanted.1.min(most.1) { return; }
        if let Some(moving) = &self.moving { let at = moving.moves.at; self.take(at); return; }
        let to = if self.look.fitted() { self.turn.size(self.look.area()) } else { most };
        // While it is read, or once all of it is, its bytes are not here.
        if let Some(data) = self.data.take() { self.begin(Work::picture(data, Ask::Picture { most: to, upright: false }), mind::time::monotonic_ns(), !self.look.fitted()); }
    }

    /// A video's file is closed.
    pub fn let_go(&mut self) { self.film = None; if names::is_video(&self.file.path) { self.work = None; } }

    fn refuse(&mut self, why: &str) { mind::println!("[GALLERY] {}: {}", self.file.path, why.to_uppercase()); self.why = String::from(why); }

    /// Turned on by a quarter, clockwise.
    pub fn turned(&mut self) {
        (self.turn, self.by_hand) = (self.turn.on(1), (self.by_hand + 1) & 3);
        if let Some(picture) = &self.picture { self.look.turned(self.turn.size(picture.stored)); }
    }

    /// The picture could be read.
    pub fn there(&self) -> bool { self.picture.is_some() }

    /// The file has another name.
    pub fn renamed(&mut self, file: &File) { self.file = file.clone(); }

    /// Puts the picture into the upper part of the frame, `area` of it; returns the place it took.
    pub fn draw(&mut self, canvas: &mut Canvas, area: (usize, usize)) -> (usize, usize, usize, usize) {
        self.look.resize(area);
        self.sharpen();
        canvas.screen().fill(0, 0, area.0, area.1, GROUND);
        self.paint(canvas, area)
    }

    /// Puts the picture there alone, where the one before it was.
    pub fn paint(&self, canvas: &mut Canvas, area: (usize, usize)) -> (usize, usize, usize, usize) {
        let Some(picture) = &self.picture else {
            let text = if self.busy() { "it is being read" } else { &self.why };
            let width = (text.chars().count() * 8).min(area.0);
            canvas.text((area.0 - width) / 2, area.1 / 2, area.0, text, crate::canvas::TEXT);
            return (0, 0, 0, 0);
        };
        let (x, y, w, h) = self.look.part();
        let stride = canvas.width;
        paint(picture.dots(), (picture.width, picture.height), self.turn, self.look.total(), self.look.from(), &mut canvas.pixels()[y * stride + x..], stride, (w, h));
        if self.film.as_ref().is_some_and(|film| !film.plays() && (film.place() == 0 || film.over())) { mark(canvas, (x + w / 2, y + h / 2), w.min(h)); }
        (x, y, w, h)
    }

    /// What is said of it: its name, its size and kind, how large it is shown, when and with what it was taken.
    pub fn about(&self) -> String {
        let name = crate::names::part(&self.file.path).1;
        let Some(picture) = &self.picture else { return String::from(name) };
        if let Some(film) = &self.film {
            let sound = match (&film.movie.sound, film.movie.mute) { (Some(_), _) => "with sound", (None, Some(why)) => why, _ => "without sound" };
            let speed = if film.speed() == 100 { String::new() } else { format!("   {}x", mind::stretch::times(film.speed())) };
            return format!("{}   {} / {}{}   {}×{}   {}   {} %   {}{}", name, clock(film.place()), clock(film.movie.length()), speed, film.movie.width, film.movie.height, film.rate(), self.look.percent(), sound, if film.movie.whole { "" } else { ", cut before its end" });
        }
        let size = self.turn.size(picture.stored);
        let moves = self.moving.as_ref().map_or(String::new(), |moving| { let moves = &moving.moves; if moves.goes() { format!(", {} pictures", moves.of) } else { format!(", picture {} of {}", moves.at + 1, moves.of) } });
        let mut text = format!("{}   {}×{} {}{}   {} %", name, size.0, size.1, picture.kind, moves, self.look.percent());
        if picture.coarse { text.push_str(", damaged: an eighth of its size"); }
        if let Some(((year, month, day), (hour, minute, _))) = picture.exif.taken { text += &format!("   taken {}-{:02}-{:02} {:02}:{:02}", year, month, day, hour, minute); }
        if !picture.exif.camera.is_empty() { text += &format!("   {}", picture.exif.camera); }
        if self.busy() { text.push_str("   being read at this size"); } else if !self.why.is_empty() { text.push_str("   not to be read at this size"); }
        text
    }
}
