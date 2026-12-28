//! A recording: the frames as Motion JPEG and the microphone's sound beside them in an AVI, in one file, in segments
//! named by a list, or in files named by the date and time, the next begun as one grows too large (205-APP-0196,
//! 267-APP-0282).
use crate::stream::Shape;
use crate::{segments, shots, sound};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::avi::{self, Index};
use mind::fs::{File, MODE_CREATE, MODE_NEW, MODE_TRUNCATE, MODE_WRITE};
use mind::idl::video::Frame;
use mind::jpeg::{Encoder, Rows};

/// A file past this many bytes is followed by another: many a reader goes no further than 2 GB of an AVI.
const SPLIT: usize = 1900 << 20;

// The microphone's capture beside a recording (-a, 205-APP-0196): its rate, the samples taken into blocks, the time it
// began on the monotonic clock, as the frames' times are, and what it gave.
pub struct Capture { rate: u32, blocks: sound::Blocks, began_ns: u64, last_ns: u64, chunks: usize, overflows: u32, after_us: Option<i64>, read: Vec<i16>, pcm: Vec<u8> }

// The microphone is given back however the recording ends.
impl Drop for Capture { fn drop(&mut self) { let _ = mind::audio::record_stop(); } }

impl Capture {
    pub fn start() -> Result<Self, String> {
        mind::audio::record_start().map_err(|e| format!("the microphone cannot be opened ({:?}): no capture device, or another program records", e))?;
        let rate = mind::audio::info().map_or(48_000, |info| info.rate as u32);
        let now = mind::time::monotonic_ns();
        Ok(Self { rate, blocks: sound::Blocks::new(2), began_ns: now, last_ns: now, chunks: 0, overflows: 0, after_us: None, read: alloc::vec![0; 8192], pcm: Vec::new() })
    }

    // What the microphone gave since the last call, as whole blocks in `self.pcm`; the first call lines it up with the
    // first frame's time and limits it to the frames' length.
    fn gather(&mut self, first_us: u64, frames: u32, fps: u8) -> Result<(), String> {
        if self.after_us.is_none() {
            self.after_us = Some((self.began_ns / 1000) as i64 - first_us as i64);
            self.blocks.limit(frames as u64 * self.rate as u64 / fps.max(1) as u64);
            self.blocks.align(sound::offset(first_us, self.began_ns, self.rate), &mut self.pcm);
        }
        let mut lost_at = None;
        loop {
            let (got, overflow) = mind::audio::record_read(&mut self.read).map_err(|e| format!("the microphone: {:?}", e))?;
            if overflow { self.overflows += 1; lost_at.get_or_insert(self.pcm.len()); }
            if got == 0 { break; }
            self.blocks.take(&self.read[..got], &mut self.pcm);
            self.last_ns = mind::time::monotonic_ns();
            // A read short of the buffer emptied what the gateway held: a microphone that never pauses cannot keep
            // the frames waiting.
            if got < self.read.len() { break; }
        }
        // The gateway dropped samples: as many as the clock says are missing, past what the device may hold unread
        // (20 ms), come back as silence where they were lost, so the sound after them keeps its time.
        if let Some(at) = lost_at {
            self.last_ns = mind::time::monotonic_ns();
            let behind = sound::behind(self.last_ns - self.began_ns, self.rate, self.blocks.read + self.blocks.lost, self.rate as u64 / 50);
            self.blocks.fill(behind, &mut self.pcm, at);
        }
        Ok(())
    }

    fn summary(&self) -> sound::Summary {
        sound::Summary { written: self.blocks.written, short: self.blocks.short(), lost: self.blocks.lost, rate: self.rate, chunks: self.chunks, overflows: self.overflows,
                         capture_after_frame_us: self.after_us.unwrap_or(0), drift_us: sound::drift_us(self.blocks.read + self.blocks.lost, self.rate, self.last_ns - self.began_ns),
                         over_us: (self.last_ns - self.began_ns) / 1000 }
    }
}

// One file of a recording: all of it, or with -g a segment, and its first frame in the whole recording.
struct Part { file: File, index: Index, path: String, first_frame: u64 }

impl Part {
    fn failed(&self, e: mind::fs::Error) -> String { format!("{}: {:?}", self.path, e) }

    // A chunk of a frame (`sound` false) or of sound written after those before it, padded to an even length.
    fn put(&mut self, sound: bool, data: &[u8]) -> Result<(), String> {
        let (at, chunk) = if sound { self.index.add_sound(data.len() as u32) } else { self.index.add(data.len() as u32) };
        let file = &mut self.file;
        let written = file.write_at(at, &chunk).and_then(|_| if data.is_empty() { Ok(0) } else { file.write_at(at + 8, data) })
            .and_then(|_| if data.len() % 2 == 1 { file.write_at(at + 8 + data.len(), &[0]) } else { Ok(0) });
        written.map(drop).map_err(|e| self.failed(e))
    }

    // The index after the chunks and the header that counts them: the file whole. Its length.
    fn finish(&mut self, shape: Shape) -> Result<usize, String> {
        let table = self.index.index();
        self.file.write_at(self.index.end(), &table).map_err(|e| self.failed(e))?;
        self.file.write_at(0, &avi::header(shape.width as u32, shape.height as u32, shape.rate as u32, &self.index, true)).map_err(|e| self.failed(e))?;
        self.file.flush().map_err(|e| self.failed(e))?;
        Ok(self.index.end() + table.len())
    }
}

/// The files a recording goes into: one of this path; segments of so many frames, listed by the file of this path; or
/// files of a directory named after a stem, each as large as `SPLIT` lets it be.
pub enum Files { One(String), Listed(String, u32), Named(&'static str, String) }

// A recording under way: the frames it is to have, the sound beside them, and its files. A part ends after `ends` frames
// and the sound of their time, which comes after them, so the part before stays open until its sound has come; then it
// is whole and its line goes to the list, if there is one. `made`: the paths of the files so far.
struct Recording { parts: Vec<Part>, total: u32, files: Files, capture: Option<Capture>, shape: Shape, ends: Option<u32>, list: Option<(File, usize)>, made: Vec<String>, bytes: usize }

impl Recording {
    fn start(files: Files, frames: u32, shape: Shape, capture: Option<Capture>) -> Result<Self, String> {
        let mut recording = Recording { parts: Vec::new(), total: frames, files, capture, shape, ends: None, list: None, made: Vec::new(), bytes: 0 };
        if let Files::Listed(path, _) = &recording.files {
            let failed = |e: mind::fs::Error| format!("{}: {:?}", path, e);
            let (rate, channels) = recording.capture.as_ref().map_or((0, 0), |c| (c.rate, 2));
            let head = segments::Head { width: shape.width as u32, height: shape.height as u32, fps: shape.rate.max(1) as u32, rate, channels }.line();
            let mut list = File::create(path).map_err(failed)?;
            list.write_at(0, head.as_bytes()).map_err(failed)?;
            list.flush().map_err(failed)?;
            recording.list = Some((list, head.len()));
        }
        recording.open(0)?;
        Ok(recording)
    }

    // The frames written in all.
    fn written(&self) -> u32 { self.parts.last().map_or(0, |p| p.first_frame as u32 + p.index.frames.len() as u32) }

    // The next file, its header first with the counts it has.
    fn open(&mut self, first_frame: u64) -> Result<(), String> {
        let (path, mode) = match &self.files {
            Files::One(path) => (path.clone(), MODE_TRUNCATE),
            Files::Listed(path, _) => (segments::segment_path(path, self.made.len()), MODE_TRUNCATE),
            Files::Named(dir, stem) => (format!("{}/{}.avi", dir, shots::free(stem, |stem| File::open(&format!("{}/{}.avi", dir, stem)).is_ok())), MODE_NEW),
        };
        let index = self.capture.as_ref().map_or_else(Index::default, |c| Index::with_sound(avi::Sound { rate: c.rate, channels: 2 }));
        let mut file = File::open_mode(&path, MODE_WRITE | MODE_CREATE | mode).map_err(|e| format!("{}: {:?}", path, e))?;
        file.write_at(0, &avi::header(self.shape.width as u32, self.shape.height as u32, self.shape.rate as u32, &index, false)).map_err(|e| format!("{}: {:?}", path, e))?;
        self.ends = match self.files { Files::Listed(_, frames) => Some(frames), _ => None };
        self.made.push(path.clone());
        self.parts.push(Part { file, index, path, first_frame });
        Ok(())
    }

    // A frame's chunk (empty: the picture before it again), in a new part once the last one has its frames. One that has
    // grown as large as it may ends a second later, so that the sound already read ahead of the frames is its own.
    fn frame(&mut self, data: &[u8]) -> Result<(), String> {
        let next = match (self.ends, self.parts.last()) { (Some(n), Some(last)) if last.index.frames.len() as u32 >= n => Some(last.first_frame + n as u64), _ => None };
        if let Some(first_frame) = next {
            self.open(first_frame)?;
            self.settle()?;
        }
        let Some(part) = self.parts.last_mut() else { return Err(String::from("no file is open")) };
        part.put(false, data)?;
        if self.ends.is_none() && matches!(self.files, Files::Named(..)) && part.index.end() > SPLIT { self.ends = Some(part.index.frames.len() as u32 + self.shape.rate as u32); }
        Ok(())
    }

    // Where part `i`'s sound ends, in samples of the whole recording: where the next part's first frame begins, the
    // last segment's included, which the sound can reach before its frames do.
    fn sound_end(&self, i: usize) -> u64 {
        let next = match (self.parts.get(i + 1), self.parts.get(i), self.ends) {
            (Some(next), _, _) => next.first_frame,
            (None, Some(last), Some(n)) => last.first_frame + n as u64,
            _ => return u64::MAX,
        };
        self.capture.as_ref().map_or(u64::MAX, |capture| segments::sample_of(next, capture.rate, self.shape.rate as u32))
    }

    // What the microphone gave since the last read: each open file gets the samples of its own frames' time, one chunk
    // a read; samples past the last open segment wait for the next one.
    fn sound(&mut self, first_us: u64, fps: u8) -> Result<(), String> {
        let total = self.total;
        let Some(capture) = self.capture.as_mut() else { return Ok(()) };
        capture.gather(first_us, total, fps)?;
        if capture.pcm.is_empty() { return Ok(()); }
        let pcm = core::mem::take(&mut capture.pcm);
        // The samples held are the last ones written: where the first of them is in the whole recording.
        let at = capture.blocks.written - (pcm.len() / 4) as u64;
        let ends: Vec<u64> = (0..self.parts.len()).map(|i| self.sound_end(i)).collect();
        let (mut used, mut chunks) = (0, 0);
        for (i, take) in segments::shares(at, (pcm.len() / 4) as u64, &ends).into_iter().enumerate() {
            if take == 0 { continue; }
            self.parts[i].put(true, &pcm[used..used + take as usize * 4])?;
            (used, chunks) = (used + take as usize * 4, chunks + 1);
        }
        if let Some(capture) = self.capture.as_mut() { capture.chunks += chunks; capture.pcm = pcm; capture.pcm.drain(..used); }
        self.settle()
    }

    // The parts before the last whose sound has come up to their end are whole: closed and listed.
    fn settle(&mut self) -> Result<(), String> {
        while self.parts.len() > 1 && self.capture.as_ref().is_none_or(|c| c.blocks.written >= self.sound_end(0)) {
            let part = self.parts.remove(0);
            self.close(part)?;
        }
        Ok(())
    }

    // A part made whole; with -g its line added to the list, which is flushed, so a cut after it keeps it.
    fn close(&mut self, mut part: Part) -> Result<(), String> {
        let length = part.finish(self.shape)?;
        self.bytes += length;
        let Some((list, len)) = self.list.as_mut() else { return Ok(()) };
        let rate = self.capture.as_ref().map_or(0, |c| c.rate);
        let line = segments::Segment {
            name: String::from(segments::file_name(&part.path)), first_frame: part.first_frame, frames: part.index.frames.len() as u32,
            first_sample: if rate > 0 { segments::sample_of(part.first_frame, rate, self.shape.rate as u32) } else { 0 }, samples: part.index.samples() as u64, bytes: length as u64,
        }.line();
        *len += list.write_at(*len, line.as_bytes()).map_err(|e| format!("the list: {:?}", e))?;
        list.flush().map_err(|e| format!("the list: {:?}", e))
    }

    // The sound up to the end of the frames written: what the microphone still holds is read, for at most a second; what
    // it did not give by then the summary says.
    fn sound_to_end(&mut self, first_us: u64, fps: u8) -> Result<(), String> {
        self.sound(first_us, fps)?;
        let frames = self.written() as u64;
        let Some(capture) = self.capture.as_mut() else { return Ok(()) };
        capture.blocks.limit(frames * capture.rate as u64 / fps.max(1) as u64);
        let deadline = mind::time::monotonic_ns() + 1_000_000_000;
        while self.capture.as_ref().is_some_and(|c| c.blocks.short() > 0) && mind::time::monotonic_ns() < deadline {
            mind::time::sleep(10);
            self.sound(first_us, fps)?;
        }
        Ok(())
    }

    // Every open part made whole: the bytes of all of them.
    fn finish(&mut self) -> Result<usize, String> {
        while !self.parts.is_empty() {
            let part = self.parts.remove(0);
            self.close(part)?;
        }
        Ok(self.bytes)
    }
}

/// A recording being filled, a frame at a time. Frames come numbered at the rate; a reader that fell behind gets the
/// latest one, so their times stay on the rate's grid (start + (n - 1) / rate) whatever the reader's speed. A recording
/// keeps camera time: a number it did not get is the picture before it again (an empty chunk), as `record` keeps screen
/// time.
pub struct Film { recording: Recording, encoder: Encoder, rows: Rows, jpeg: Vec<u8>, start: Frame, last: Option<Frame>, on_grid: bool, pictures: u32 }

impl Film {
    /// Begins with `frame`, the first it is to have, of `frames` in all.
    pub fn start(files: Files, frames: u32, shape: Shape, capture: Option<Capture>, frame: Frame) -> Result<Self, String> {
        Ok(Self { recording: Recording::start(files, frames, shape, capture)?, encoder: Encoder::new(crate::QUALITY), rows: Rows::default(), jpeg: Vec::new(), start: frame, last: None, on_grid: true, pictures: 0 })
    }

    /// The microphone is read: before and after each slow step, a frame's showing and its encoding, as the gateway holds
    /// a third of a second or so (205-APP-0196).
    pub fn sound(&mut self) -> Result<(), String> { self.recording.sound(self.start.timestamp_us, self.recording.shape.rate) }

    /// The next frame there is; true: the recording has all it is to have.
    pub fn take(&mut self, frame: Frame, pixels: &[u32]) -> Result<bool, String> {
        let (start, shape) = (self.start, self.recording.shape);
        let rec = &mut self.recording;
        // Both times are rounded to microseconds.
        let due_us = frame.sequence.saturating_sub(start.sequence) as u64 * 1_000_000 / shape.rate.max(1) as u64;
        self.on_grid &= self.last.is_none_or(|l| frame.sequence > l.sequence) && frame.timestamp_us.saturating_sub(start.timestamp_us).abs_diff(due_us) <= 1;
        self.last = Some(frame);
        // The numbers between the last picture and this one: the last picture again.
        while rec.written() < rec.total && start.sequence + rec.written() != frame.sequence { rec.frame(&[])?; }
        if rec.written() < rec.total {
            self.jpeg.clear();
            self.encoder.encode_again(pixels, None, shape.width, shape.height, shape.width, &mut self.rows, &mut self.jpeg);
            rec.frame(&self.jpeg)?;
            self.pictures += 1;
        }
        self.sound()?;
        Ok(self.recording.written() >= self.recording.total)
    }

    /// The files so far.
    pub fn files(&self) -> &[String] { &self.recording.made }
    /// What it has by now: its milliseconds, and its bytes.
    pub fn so_far(&self) -> (u64, u64) {
        let rec = &self.recording;
        (rec.written() as u64 * 1000 / rec.shape.rate.max(1) as u64, (rec.bytes + rec.parts.iter().map(|part| part.index.end()).sum::<usize>()) as u64)
    }

    /// The recording made whole, all its frames there or not; what is said of it.
    pub fn end(mut self) -> Result<String, String> {
        self.recording.sound_to_end(self.start.timestamp_us, self.recording.shape.rate)?;
        let (written, shape) = (self.recording.written(), self.recording.shape);
        let length = self.recording.finish()?;
        let rec = &self.recording;
        let sound = rec.capture.as_ref().map_or(String::new(), |c| format!("; {}", c.summary().line()));
        let early = if written < rec.total && rec.total != u32::MAX { format!(", ENDED EARLY OF {}", rec.total) } else { String::new() };
        let (path, parts) = match &rec.files {
            Files::One(path) => (path, String::new()),
            Files::Listed(path, frames) => (path, format!(" IN {} SEGMENTS OF {} FRAMES", rec.made.len(), frames)),
            Files::Named(..) => (&rec.made[0], if rec.made.len() > 1 { format!(" IN {} FILES, {} THE LAST", rec.made.len(), rec.made[rec.made.len() - 1]) } else { String::new() }),
        };
        Ok(format!("VIDEO {}: {} FRAMES ({} PICTURES){} {}X{} AT {}/S, SEQUENCE {}..{}, TIMESTAMPS {}, {} BYTES{}{}", path, written, self.pictures, early, shape.width, shape.height, shape.rate,
                   self.start.sequence, self.start.sequence + written.max(1) - 1, if self.on_grid { "ON THE RATE" } else { "OFF THE RATE" }, length, parts, sound))
    }
}
