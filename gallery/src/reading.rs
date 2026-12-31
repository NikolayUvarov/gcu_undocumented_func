//! Pictures and videos read by a worker (267-APP-0336, MC-11.11): it has the bytes of a file and nothing else of gallery's.
//! What it answers is checked (`wire`), and while it reads the user goes on, to another picture or out.
use crate::canvas::GROUND;
use crate::files;
use crate::moves::Moves;
use crate::wire::{self, Ask, Seen};
use alloc::format;
use alloc::string::String;
use mind::apart::{self, Bytes, Lost, Reader};
use mind::fs::File;
use mind::movie::Movie;
use mind::sys::Error;

/// The largest frame of a video read: a picture of 24 megapixels takes less.
const LARGEST: usize = 24 << 20;
/// A frame that takes longer is not waited for.
const FRAME_MS: u32 = 5000;

/// At the start of `main`: a worker lives and ends here.
pub fn serve() {
    let mut stage = None;
    apart::serve(|asked| {
        let answer = wire::answer(Ask::of_word(asked.question), asked.bytes, GROUND, &mut stage, |length| Movie::open(length, &mut |at, buffer| asked.read(at, buffer)));
        asked.answer(answer.length(), |out| answer.put(out))
    })
}

/// A picture that was read.
pub struct Picture { bytes: Bytes, seen: Seen }

impl Picture {
    fn of(bytes: Bytes) -> Result<Self, String> { let seen = wire::picture(bytes.as_slice())?; Ok(Self { bytes, seen }) }
    pub fn dots(&self) -> &[u32] { wire::dots(self.bytes.as_slice(), &self.seen) }
}
impl core::ops::Deref for Picture { type Target = Seen; fn deref(&self) -> &Seen { &self.seen } }

/// Something being read: a picture, whose file is held whole, or a video's index, for which the file is asked for pieces.
pub struct Work { reader: Reader, data: Bytes, film: Option<File> }

/// What was read: a picture, and its file's bytes; or a video, with the worker that goes on to its frames.
pub enum Read { Picture(Picture, Bytes), Film(File, Movie, Frames) }

impl Work {
    pub fn picture(data: Bytes, ask: Ask) -> Result<Self, String> { Ok(Self { reader: Reader::start(&data, ask.word()).map_err(why)?, data, film: None }) }
    pub fn film(path: &str) -> Result<Self, String> {
        let (file, data) = (files::open(path)?, Bytes::new(0).ok_or("not enough memory")?);
        Ok(Self { reader: Reader::start(&data, Ask::Index { length: file.size() }.word()).map_err(why)?, data, film: Some(file) })
    }

    pub fn pid(&self) -> u64 { self.reader.pid() }

    /// Waits for what comes of it, so many milliseconds at most; it itself: it still reads.
    pub fn wait(mut self, ms: u32) -> Result<Result<Read, String>, Self> {
        let mut failed = None;
        let answer = match &self.film {
            Some(file) => self.reader.wait_with(ms, &mut |at, buffer| file.read_at(at, buffer).unwrap_or_else(|error| { failed = Some(error); 0 })),
            None => self.reader.wait(ms),
        };
        let Some(answer) = answer else { return Err(self) };
        if let Some(error) = failed { return Ok(Err(format!("{:?}", error))); }
        let Self { reader, data, film } = self;
        Ok(answer.map_err(why).and_then(|answer| match film {
            Some(file) => Ok(Read::Film(file, wire::index(answer.as_slice())?, Frames { reader: Some(reader), data: Some(data), spare: None })),
            None => { drop(reader); Ok(Read::Picture(Picture::of(answer)?, data)) }
        }))
    }
}

/// A worker that reads a video's frames one after another; one that broke off is followed by another.
#[derive(Default)]
pub struct Frames { reader: Option<Reader>, /** Room for a frame's bytes, */ data: Option<Bytes>, /** and for its dots. */ spare: Option<Bytes> }

impl Frames {
    /// The picture of a frame, shrunk to fit in `to`.
    pub fn picture(&mut self, file: &File, movie: &Movie, frame: usize, to: (usize, usize)) -> Result<Picture, String> {
        self.read(file, movie, frame, to).map_err(|why| format!("frame {}: {}", frame, why))
    }
    fn read(&mut self, file: &File, movie: &Movie, frame: usize, to: (usize, usize)) -> Result<Picture, String> {
        let piece = movie.frames[frame];
        if piece.len as usize > LARGEST { return Err(format!("larger than {} MB", LARGEST >> 20)); }
        let mut data = Bytes::instead(self.data.take(), piece.len as usize).ok_or("not enough memory for it")?;
        let got = file.read_at(piece.at as usize, data.as_mut_slice());
        let data = &*self.data.insert(data);
        if got.map_err(|error| format!("{:?}", error))? < piece.len as usize { return Err(String::from("cut short")); }
        read(&mut self.reader, data, Ask::Picture { most: to, upright: false }, self.spare.take())
    }

    /// A picture shown no longer: the next one may have its room.
    pub fn done(&mut self, picture: Option<Picture>) { if let Some(picture) = picture { self.spare = Some(picture.bytes); } }
}

// What the worker answers about the bytes; one that broke off or is given up is there no longer, and the next is a new one.
fn read(kept: &mut Option<Reader>, data: &Bytes, ask: Ask, spare: Option<Bytes>) -> Result<Picture, String> {
    let mut reader = match kept.take() {
        Some(mut reader) => { reader.ask(data, ask.word(), spare).map_err(why)?; reader }
        None => Reader::start(data, ask.word()).map_err(why)?,
    };
    let answer = reader.wait(FRAME_MS).ok_or("it takes too long to read")?.map_err(why)?;
    *kept = Some(reader);
    Picture::of(answer)
}

/// A moving GIF or WebP (267-APP-0389, 000-APP-0391): its file's bytes, and the worker that keeps what its pictures are drawn on.
pub struct Moving { data: Bytes, reader: Option<Reader>, spare: Option<Bytes>, pub moves: Moves, /** How long the picture held is shown. */ pause: u32 }

impl Moving {
    /// The first picture of it was read.
    pub fn new(data: Bytes, first: &Picture) -> Self { Self { data, reader: None, spare: None, moves: Moves::new(first.of, first.repeats), pause: first.pause } }

    /// The picture `at` in place of `held`, shrunk to fit in `to`; whether it is there. If it cannot be read, the one held stays.
    pub fn take(&mut self, at: usize, to: (usize, usize), held: &mut Option<Picture>) -> Result<(), String> {
        let picture = read(&mut self.reader, &self.data, Ask::Moving { most: to, at }, self.spare.take())?;
        self.pause = picture.pause;
        self.spare = held.replace(picture).map(|before| before.bytes);
        Ok(())
    }

    /// The one held was shown from now on.
    pub fn shown(&mut self, at: usize) { self.moves.shown(at, now_ms(), self.pause); }
    pub fn go(&mut self) { self.moves.go(now_ms(), self.pause); }
}

/// The time in milliseconds by which pictures move.
pub fn now_ms() -> u64 { mind::time::monotonic_ns() / 1_000_000 }

fn why(lost: Lost) -> String {
    match lost {
        Lost::None(Error::Rights) => String::from("gallery reads pictures in a worker, and may start none here"),
        Lost::None(error) => format!("no worker could be started to read it: {:?}", error),
        Lost::Memory => String::from("there is not enough memory to read it"),
        Lost::Broken(exit) => { mind::println!("[GALLERY] READER ENDED: {:?}", exit); String::from(wire::BROKEN) }
    }
}
