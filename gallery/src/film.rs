//! A video alone (267-APP-0283): its file, the frame that is due, and the sound that goes with it. Frames that come due while
//! one is decoded are passed over, so that picture and sound stay together.
use crate::canvas::GROUND;
use crate::clock::Clock;
use crate::sound::{Heard, Sound};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::fs::File;
use mind::movie::Movie;
use mind::picture::Picture;

/// The largest frame read: a picture of 24 megapixels takes less.
const LARGEST: usize = 24 << 20;

pub struct Film {
    file: File, pub movie: Movie, sound: Option<Sound>, clock: Clock, data: Vec<u8>,
    /// The frame whose picture is held. How many were shown since it began to play, were passed over and could not be read.
    held: Option<usize>, shown: u32, passed: u32, bad: u32,
    /// It came to its end, and that is to be said once the last picture is there.
    ended: bool,
}

fn now() -> u64 { mind::time::monotonic_ns() }

/// Opens a video's file.
pub fn open(path: &str) -> Result<(File, Movie), String> {
    let file = File::open(path).map_err(|error| match error { mind::fs::Error::NotFound => String::from("no such file"), error => format!("{:?}", error) })?;
    let mut failed = None;
    let movie = Movie::open(file.size(), &mut |at, buffer| file.read_at(at, buffer).unwrap_or_else(|error| { failed = Some(error); 0 }));
    match failed { Some(error) => Err(format!("{:?}", error)), None => Ok((file, movie?)) }
}

/// Decodes the picture of a frame, shrunk to fit in `to`; `data` is lent for its bytes.
pub fn picture(file: &File, movie: &Movie, frame: usize, to: (usize, usize), data: &mut Vec<u8>) -> Result<Picture, String> {
    let piece = movie.frames[frame];
    if piece.len as usize > LARGEST { return Err(format!("frame {} is larger than {} MB", frame, LARGEST >> 20)); }
    data.resize(piece.len as usize, 0);
    if file.read_at(piece.at as usize, data).map_err(|error| format!("{:?}", error))? < data.len() { return Err(format!("frame {} is cut short", frame)); }
    Picture::decode(data, GROUND, to, &mut || {}).map_err(|why| format!("frame {}: {}", frame, why))
}

impl Film {
    pub fn open(path: &str) -> Result<Self, String> {
        let (file, mut movie) = open(path)?;
        let sound = match movie.sound.as_ref().map(Sound::new) { Some(Ok(sound)) => Some(sound), Some(Err(why)) => { mind::println!("[GALLERY] NO SOUND: {}", why.to_uppercase()); movie.mute = Some("no sound here"); None } None => None };
        let (seconds, of) = (movie.length() / 1_000_000, movie.length() / 1000 % 1000);
        let told = match (&movie.sound, movie.mute) { (Some(track), _) => format!("SOUND {} HZ, {} CHANNELS, {} BITS", track.rate, track.channels, track.bits), (None, Some(why)) => why.to_uppercase(), _ => String::from("NO SOUND") };
        mind::println!("[GALLERY] VIDEO {}: {}x{}, {} FRAMES AT {}, {}:{:02}.{:03}, {}{}", path, movie.width, movie.height, movie.frames.len(), rate(&movie).to_uppercase(), seconds / 60, seconds % 60, of, told, if movie.whole { "" } else { ", CUT BEFORE ITS END" });
        Ok(Self { file, movie, sound, clock: Clock::default(), data: Vec::new(), held: None, shown: 0, passed: 0, bad: 0, ended: false })
    }

    pub fn plays(&self) -> bool { self.clock.goes() }
    /// The place in it, in microseconds.
    pub fn place(&self) -> u64 { self.clock.place(now()).min(self.movie.length()) }
    pub fn over(&self) -> bool { !self.plays() && self.place() >= self.movie.length() }

    /// Goes on, or from the start when it was over.
    pub fn play(&mut self) {
        if self.over() { (self.clock, self.held) = (Clock::default(), None); }
        // The one it stood at is the first.
        (self.shown, self.passed, self.bad) = (self.held.is_some() as u32, 0, 0);
        self.go();
        mind::println!("[GALLERY] PLAYS FROM FRAME {}", self.movie.at(self.place()));
    }

    fn go(&mut self) {
        let at = self.place();
        if let (Some(sound), Some(track)) = (&mut self.sound, &self.movie.sound) { sound.start(at); sound.feed(track, &self.file); }
        self.clock.go(now());
    }

    fn halt(&mut self) { self.clock.stop(now()); if let Some(sound) = &mut self.sound { sound.stop(); } }

    pub fn pause(&mut self) {
        if !self.plays() { return; }
        self.halt();
        mind::println!("[GALLERY] PAUSED AT FRAME {}", self.movie.at(self.place()));
    }

    /// Goes to a place, and on from there if it plays.
    pub fn seek(&mut self, us: u64) {
        let plays = self.plays();
        if plays { self.halt(); }
        self.clock = Clock::stand(us.min(self.movie.length()));
        if plays { self.held = None; }
        if plays { self.go(); }
        mind::println!("[GALLERY] AT FRAME {}", self.movie.at(self.place()));
    }

    /// Goes so many microseconds on or back.
    pub fn skip(&mut self, by: i64) { self.seek(self.place().saturating_add_signed(by)); }

    /// Stands, a frame further on or back.
    pub fn step(&mut self, by: isize) {
        self.pause();
        self.seek(self.movie.time(self.movie.at(self.place()).saturating_add_signed(by).min(self.movie.frames.len() - 1)));
    }

    /// The sound is kept going and the clock in step with it; the frame whose picture is due, if it is not the one held.
    pub fn due(&mut self) -> Option<usize> {
        if self.plays() {
            if let (Some(sound), Some(track)) = (&mut self.sound, &self.movie.sound) {
                sound.feed(track, &self.file);
                if let Heard::Upto(heard) = sound.heard() { self.clock.keep(now(), heard, sound.buffer()); }
            }
            if self.place() >= self.movie.length() {
                self.halt();
                (self.clock, self.ended) = (Clock::stand(self.movie.length()), true);
            }
        }
        let due = self.movie.picture(self.movie.at(self.place()));
        if self.held == Some(due) { self.told(); return None; }
        Some(due)
    }

    /// The picture of a frame that is due; None: it cannot be read, and the one before it stays.
    pub fn take(&mut self, frame: usize, to: (usize, usize)) -> Result<Picture, String> {
        if let Some(held) = self.held.filter(|&held| held < frame) { self.passed += self.movie.frames[held + 1..frame].iter().filter(|frame| frame.len > 0).count() as u32; }
        self.held = Some(frame);
        let picture = picture(&self.file, &self.movie, frame, to, &mut self.data);
        match picture { Ok(_) => self.shown += 1, Err(_) => self.bad += 1 }
        self.told();
        picture
    }

    fn told(&mut self) {
        if !core::mem::take(&mut self.ended) { return; }
        mind::println!("[GALLERY] ENDED: {} FRAMES, {} PICTURES SHOWN, {} PASSED OVER, {} NOT TO BE READ, {} BREAKS IN THE SOUND", self.movie.frames.len(), self.shown, self.passed, self.bad, self.sound.as_ref().map_or(0, Sound::underruns));
    }

    pub fn rate(&self) -> String { rate(&self.movie) }

    /// The frame held is asked for again: in another size.
    pub fn again(&mut self) { self.held = None; }

    /// The milliseconds until something is to be done; None while it stands.
    pub fn wait(&self) -> Option<u64> {
        let place = self.place();
        self.plays().then(|| (self.movie.time(self.movie.at(place) + 1).saturating_sub(place)).div_ceil(1000).clamp(1, 100))
    }
}

impl Drop for Film { fn drop(&mut self) { if self.plays() { self.halt(); } } }

// The frames a second.
fn rate(movie: &Movie) -> String {
    let milli = (movie.rate as u64 * 1000 + movie.scale as u64 / 2) / movie.scale as u64;
    if milli % 1000 == 0 { format!("{}/s", milli / 1000) } else { format!("{}.{:03}/s", milli / 1000, milli % 1000) }
}

/// `1:02:03`, or `2:03` within the hour; rounded down.
pub fn clock(us: u64) -> String {
    let seconds = us / 1_000_000;
    if seconds < 3600 { format!("{}:{:02}", seconds / 60, seconds % 60) } else { format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60) }
}
