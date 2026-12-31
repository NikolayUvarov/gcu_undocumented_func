// A file read whole and opened, and the one after it: read and opened by a thread of its own while the one before it plays
// (268-APP-0388), so that neither the disk nor the tables of a decoder and of a filter take time from the sound.
use crate::level::{Level, Levels};
use crate::source::Source;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use mind::abi::{CAP_GRANT, CAP_READ, CAP_WRITE};
use mind::fs::{Error, File};
use mind::ipc::{drop_cap, mint};
use mind::mem::Pages;
use mind::resample::Resampler;
use mind::thread::{spawn_with_stack, JoinHandle};

/// The largest file read.
const MAX_FILE: usize = 160 << 20;
/// Memory for a decoder's blocks and a resampler's table.
pub const QUOTA: usize = 8 << 20;
/// Read at once: the file service answers other calls between two reads.
const READ: usize = 256 << 10;
const STACK: usize = 256 << 10;

/// A file read whole and opened; `level`: of each stream in it; `filter`: one for its rate, and the milliseconds it took.
pub struct Track { pub index: usize, pub path: String, pub source: Source<'static>, pub rate: u32, pub total: u64, pub level: Vec<Level>, pub filter: Option<(Resampler, u64)>, pages: Pages }

impl Track {
    fn open(index: usize, path: String, pages: Pages, size: usize) -> Result<Self, String> {
        // The source reads the pages while the track has both: fields are dropped in their order, the pages last, and
        // nothing writes them any more.
        let bytes: &'static [u8] = unsafe { core::slice::from_raw_parts(pages.as_slice().as_ptr(), size.min(pages.len())) };
        let source = Source::open(bytes, QUOTA).map_err(|refusal| refusal.describe().to_ascii_uppercase())?;
        Ok(Self { index, path, rate: source.rate(), total: source.frames(), level: Vec::new(), filter: None, source, pages })
    }

    /// How loud it plays, from its tags as `levels` asks.
    pub fn set_level(&mut self, levels: Levels) { self.level = (0..self.source.links().0).map(|link| self.source.level(levels, link)).collect(); }

    // The whole file at once, with nothing playing.
    fn load(index: usize, path: String) -> Result<Self, String> {
        let (file, size, pages) = prepare(&path, MAX_FILE)?;
        let pages = pages.ok_or_else(|| String::from("NO MEMORY FOR IT"))?;
        let size = read(&file, &pages, size, &AtomicBool::new(false))?;
        Self::open(index, path, pages, size)
    }

    /// The memory the file after it may take: with it, one file of the largest size less a second decoder.
    pub fn room(&self) -> usize { (MAX_FILE - QUOTA).saturating_sub(self.pages.len()) }

    /// Makes the filter for its rate unless `ready`, the device's rate first, has the rate.
    fn make_filter(&mut self, ready: [u32; 3]) {
        if ready.contains(&self.rate) { return; }
        let started = mind::time::monotonic_ns();
        self.filter = Resampler::new(self.rate, ready[0], 2, QUOTA).ok().map(|made| (made, (mind::time::monotonic_ns() - started) / 1_000_000));
    }
}

// A file to read, its size and pages for it, when they fit in `room` bytes and there is memory.
fn prepare(path: &str, room: usize) -> Result<(File, usize, Option<Pages>), String> {
    let file = File::open(path).map_err(|e| alloc::format!("CANNOT OPEN IT: {:?}", e))?;
    let size = file.size();
    if size > MAX_FILE { return Err(alloc::format!("{} BYTES, OVER {} MIB", size, MAX_FILE >> 20)); }
    let pages = if size <= room { Pages::new(size.max(1)) } else { None };
    Ok((file, size, pages))
}

// The file service fills the pages, READ bytes a call, until the end or `stop`; how many bytes the file had.
fn read(file: &File, pages: &Pages, size: usize, stop: &AtomicBool) -> Result<usize, String> {
    let lent = pages.share().map_err(|e| alloc::format!("CANNOT SHARE ITS PAGES: {:?}", e))?;
    let (mut at, mut result) = (0, Ok(()));
    while at < size && !stop.load(Ordering::Relaxed) {
        let length = if at + READ < pages.len() { READ } else { 0 }; // 0: to the end
        let filled = mint(lent, CAP_READ | CAP_WRITE | CAP_GRANT, at, length).map_err(Error::from).and_then(|part| { let filled = file.fill(at as u64, part); let _ = drop_cap(part); filled });
        match filled {
            Ok(n) => { at += n as usize; if (n as usize) < READ { break; } }
            Err(error) => { result = Err(alloc::format!("CANNOT READ IT: {:?}", error)); break; }
        }
    }
    let _ = drop_cap(lent);
    result.map(|()| at.min(size))
}

// What the thread gives back. Nothing in it is shared: the thread that made it has ended when it is taken.
struct Made(Result<Track, String>);
unsafe impl Send for Made {}

/// A file being read by its thread, which ends early once this is dropped.
pub struct Loading { index: usize, done: Arc<AtomicBool>, stop: Arc<AtomicBool>, thread: Option<JoinHandle<Made>> }

impl Loading {
    // None: there is no thread to be had.
    fn start(index: usize, path: &str, file: File, size: usize, pages: Pages, ready: [u32; 3]) -> Option<Self> {
        let (done, stop, path) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), String::from(path));
        let (said, asked) = (done.clone(), stop.clone());
        let thread = spawn_with_stack(STACK, move || {
            let made = read(&file, &pages, size, &asked).and_then(|size| if asked.load(Ordering::Relaxed) { Err(String::new()) } else { Track::open(index, path, pages, size) });
            let made = made.map(|mut track| { track.make_filter(ready); track });
            said.store(true, Ordering::Release);
            Made(made)
        }).ok()?;
        Some(Self { index, done, stop, thread: Some(thread) })
    }

    // The track, waited for if need be.
    fn end(mut self) -> Result<Track, String> { self.thread.take().map_or_else(|| Err(String::new()), |thread| thread.join().0) }
}

impl Drop for Loading {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() { drop(thread.join()); }
    }
}

/// The file that comes after the one playing. `Later`: it does not fit beside that one, and is read when its turn comes.
pub enum Ahead { Nothing, Loading(Loading), Ready(Track), Refused(usize, String), Later(usize) }

impl Ahead {
    fn index(&self) -> Option<usize> {
        match self { Ahead::Nothing => None, Ahead::Loading(loading) => Some(loading.index), Ahead::Refused(index, _) | Ahead::Later(index) => Some(*index), Ahead::Ready(track) => Some(track.index) }
    }

    /// Whether a file is being read.
    pub fn reads(&self) -> bool { matches!(self, Ahead::Loading(_)) }

    /// Starts to read file `index`, which may take `room` bytes, or takes it from its thread; `ready`: the rates that need no
    /// new filter, the device's first. False: there is nothing to do for it now.
    pub fn step(&mut self, index: usize, path: &str, room: usize, ready: [u32; 3]) -> bool {
        if self.index() != Some(index) {
            *self = Ahead::Nothing; // its memory first
            *self = match prepare(path, room) {
                Ok((file, size, Some(pages))) => Loading::start(index, path, file, size, pages, ready).map_or(Ahead::Later(index), Ahead::Loading),
                Ok(_) => Ahead::Later(index),
                Err(why) => Ahead::Refused(index, why),
            };
            return true;
        }
        if !matches!(self, Ahead::Loading(loading) if loading.done.load(Ordering::Acquire)) { return false; }
        if let Ahead::Loading(loading) = core::mem::replace(self, Ahead::Nothing) {
            *self = match loading.end() { Ok(track) => Ahead::Ready(track), Err(why) => Ahead::Refused(index, why) };
        }
        true
    }

    /// The track when it is ready.
    pub fn ready(&mut self, index: usize) -> Option<Track> {
        match core::mem::replace(self, Ahead::Nothing) { Ahead::Ready(track) if track.index == index => Some(track), other => { *self = other; None } }
    }

    /// File `index` whose turn it is: as it was made ready, or read now.
    pub fn take(&mut self, index: usize, path: &str) -> Result<Track, String> {
        match core::mem::replace(self, Ahead::Nothing) {
            Ahead::Ready(track) if track.index == index => Ok(track),
            Ahead::Refused(refused, why) if refused == index => Err(why),
            Ahead::Loading(loading) if loading.index == index => loading.end(),
            other => { drop(other); Track::load(index, String::from(path)) }
        }
    }
}
