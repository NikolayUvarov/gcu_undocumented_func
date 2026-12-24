//! A recording under way (269-APP-0270): the microphone's sound taken as it comes, written a piece at a time, so that
//! the microphone is never left waiting for long, and flushed every second, so that a cut loses at most the last one; one
//! channel where both carry the same; a new file at every `limit`, with no sound lost between two; as WAV, as FLAC
//! (269-APP-0272), whose blocks are its pieces, or as Opus (269-APP-0273), whose pages are written. What it writes to is a
//! trait: tests/rec_host.rs cuts it after every flush.
use crate::names;
use crate::notes::{Notes, MOST};
use crate::wav::{header, Format, HEADER};
use mind::flacenc::{self, Encoder};
use mind::opus::enc::{self as opus, Stream};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

/// A file is written in pieces that end at multiples of this in it: what `vfs_server` takes in one call, whole sectors.
pub const PIECE: usize = 16 << 10;

/// Where a recording is written.
pub trait Disk {
    type Error;
    /// A new file `name` that begins with `header`.
    fn begin(&mut self, name: &str, header: &[u8]) -> Result<(), Self::Error>;
    /// More sound at the file's end.
    fn add(&mut self, sound: &[u8]) -> Result<(), Self::Error>;
    /// All the sound added is on the medium when this returns.
    fn flush(&mut self) -> Result<(), Self::Error>;
    /// The file is whole, and on the medium: `part` takes the place of its bytes from `at` on, and what is past `size` goes.
    fn end(&mut self, at: u64, part: &[u8], size: u64) -> Result<(), Self::Error>;
    /// The text beside the recording `name`; None: there is none any more.
    fn notes(&mut self, name: &str, text: Option<&str>) -> Result<(), Self::Error>;
}

/// What a file's sound is written by.
enum Coder { Plain, Flac(Encoder), Opus(Box<Stream>) }

/// The file being written: its format, the frames in it, its bytes of sound, and what writes it.
struct Open { format: Format, frames: u64, size: u64, coder: Coder }

pub struct Tape {
    stem: String, rate: u32, limit: u64, kind: &'static str,
    // The channels: as asked for, or as the sound shows once some is written.
    asked: Option<u16>, channels: Option<u16>,
    // Left and right samples not written yet; the frames written since the last flush.
    held: Vec<i16>, loose: u64, open: Option<Open>, part: usize, before: u64, bytes: u64,
    // The frames of this file the user marked, and those the microphone's sound was lost at; whether they are written.
    marks: Vec<u64>, lost: Vec<u64>, kept: bool, noted: bool,
    pub all_marks: usize, pub all_lost: usize,
}

impl Tape {
    /// `kind`: what its files end with, one of `names::KINDS`. `limit`: the frames one file takes at most. `channels`:
    /// 1 or 2, or None to go by the sound.
    pub fn new(stem: String, kind: &'static str, rate: u32, channels: Option<u16>, limit: u64) -> Self {
        Self { stem, kind, rate, limit: limit.max(1), asked: channels, channels, held: Vec::new(), loose: 0, open: None, part: 1, before: 0, bytes: 0, marks: Vec::new(), lost: Vec::new(), kept: true, noted: false, all_marks: 0, all_lost: 0 }
    }

    /// The file being written, or the one the next sound begins.
    pub fn name(&self) -> String { names::part(&self.stem, self.part, self.kind) }
    /// The last file begun: at the end the recording's only one, or its last.
    pub fn last(&self) -> String { names::part(&self.stem, self.files().max(1), self.kind) }
    pub fn channels(&self) -> Option<u16> { self.channels }
    /// The files begun.
    pub fn files(&self) -> usize { self.part - 1 + self.open.is_some() as usize }
    /// Bytes written, of all files.
    pub fn bytes(&self) -> u64 { self.bytes }
    // The frames a coder takes at a time; None: as many as there are.
    fn block(&self) -> Option<usize> { match self.kind { names::FLAC => Some(flacenc::BLOCK), names::OPUS => Some(opus::BLOCK), _ => None } }

    /// The bytes a second of sound takes, by what is written so far.
    pub fn second(&self) -> u64 {
        let format = Format { rate: self.rate, channels: self.channels.unwrap_or(2) };
        let frames = self.before + self.frames();
        if frames < self.rate as u64 { format.second() } else { (self.bytes as u128 * self.rate as u128 / frames as u128).max(1) as u64 }
    }
    fn frames(&self) -> u64 { self.open.as_ref().map_or(0, |open| open.frames) }
    fn here(&self) -> u64 { self.frames() + self.held.len() as u64 / 2 }
    /// The recording's length so far.
    pub fn ms(&self) -> u64 { self.at_ms(self.before + self.here()) }
    fn at_ms(&self, frames: u64) -> u64 { frames * 1000 / self.rate as u64 }

    /// The place reached is marked; false when this file has as many marks as are kept.
    pub fn mark(&mut self) -> bool {
        if self.marks.len() >= MOST { return false; }
        (self.kept, self.all_marks) = (false, self.all_marks + 1);
        self.marks.push(self.here());
        true
    }

    /// Sound was lost at the place reached.
    pub fn note_lost(&mut self) {
        self.all_lost += 1;
        if self.lost.len() < MOST { self.kept = false; self.lost.push(self.here()); }
    }

    /// Left and right samples as they come.
    pub fn take(&mut self, samples: &[i16]) { self.held.extend_from_slice(&samples[..samples.len() & !1]); }

    /// Milliseconds of sound not written yet.
    pub fn behind(&self) -> u64 { self.at_ms(self.held.len() as u64 / 2) }

    /// Writes one piece, if a whole one is held; whether it was. The caller sees to the microphone between two.
    pub fn work<D: Disk>(&mut self, disk: &mut D) -> Result<bool, D::Error> {
        let held = self.held.len() as u64 / 2;
        // The first second says how many channels there are.
        if self.channels.is_none() && held < self.limit.min(self.rate as u64) { return Ok(false); }
        if held < self.piece(self.heard()).min(self.limit - self.frames()) { return Ok(false); }
        self.write(disk)?;
        Ok(true)
    }

    /// What is held is written too, and every mark: at a pause. Less than a coder's block (85 ms of FLAC, 60 ms of Opus)
    /// stays held, as only a stream's last may be short.
    pub fn rest<D: Disk>(&mut self, disk: &mut D) -> Result<(), D::Error> {
        let least = self.block().unwrap_or(1);
        while self.held.len() / 2 >= least { self.write(disk)?; }
        self.speech(disk, |stream, bytes| stream.page(bytes))?;
        self.settle_all(disk)
    }

    // More of the file's sound, coded, onto the disk.
    fn add<D: Disk>(&mut self, disk: &mut D, bytes: &[u8]) -> Result<(), D::Error> {
        let Some(open) = &mut self.open else { return Ok(()) };
        if bytes.is_empty() { return Ok(()); }
        disk.add(bytes)?;
        open.size += bytes.len() as u64;
        self.bytes += bytes.len() as u64;
        Ok(())
    }

    // What `make` has the file's Opus stream write. What the disk does not take is none of the stream's: it can be made again.
    fn speech<D: Disk>(&mut self, disk: &mut D, make: impl FnOnce(&mut Stream, &mut Vec<u8>)) -> Result<(), D::Error> {
        let Some(Open { coder: Coder::Opus(stream), .. }) = &mut self.open else { return Ok(()) };
        let (before, mut bytes) = (stream.clone(), Vec::new());
        make(stream, &mut bytes);
        let added = self.add(disk, &bytes);
        if added.is_err() { if let Some(Open { coder: Coder::Opus(stream), .. }) = &mut self.open { *stream = before; } }
        added
    }

    fn settle_all<D: Disk>(&mut self, disk: &mut D) -> Result<(), D::Error> {
        if self.loose > 0 { self.settle(disk)?; }
        self.keep_notes(disk, true)
    }

    /// The recording ends: its last file is whole. False when there is no sound in it, and so no file.
    pub fn finish<D: Disk>(&mut self, disk: &mut D) -> Result<bool, D::Error> {
        while !self.held.is_empty() { self.write(disk)?; }
        self.settle_all(disk)?;
        self.close(disk, true)?;
        Ok(self.files() > 0)
    }

    /// The disk failed or is full: the file ends with what is in it, what is held is lost.
    pub fn give_up<D: Disk>(&mut self, disk: &mut D) -> Result<bool, D::Error> {
        self.held.clear();
        // What Opus has not given yet is lost too.
        if let Some(Open { coder: Coder::Opus(stream), frames, .. }) = &mut self.open { *frames = stream.paged(); }
        self.end(disk, true)?;
        Ok(self.files() > 0)
    }

    // The channels as far as is known: both the same is one microphone; nothing but zeros says nothing, so both are kept.
    fn heard(&self) -> u16 {
        self.channels.unwrap_or_else(|| if differ(&self.held) || self.held.iter().all(|&s| s == 0) { 2 } else { 1 })
    }

    // The frames up to the next place in the file where a piece ends, or to its limit.
    fn piece(&self, channels: u16) -> u64 {
        if let Some(block) = self.block() { return block as u64; }
        let frame = channels as usize * 2;
        let at = HEADER + self.frames() as usize * frame;
        (((at / PIECE + 1) * PIECE - at) / frame) as u64
    }

    // A piece of what is held, or all of it if it is less, into the file, which is begun if there is none and whole once
    // it has all it takes.
    fn write<D: Disk>(&mut self, disk: &mut D) -> Result<(), D::Error> {
        let mut channels = self.heard();
        let next = |tape: &Self, channels| tape.piece(channels).min(tape.limit - tape.frames()).min(tape.held.len() as u64 / 2) as usize;
        // One microphone that turns out to be two: the sound goes on in a file of both, from this piece on.
        if self.asked.is_none() && channels == 1 && differ(&self.held[..next(self, 1) * 2]) {
            channels = 2;
            self.close(disk, false)?;
        }
        self.channels = Some(channels);
        let frames = next(self, channels);
        let taken = &self.held[..frames * 2];
        let sound: Vec<i16> = if channels == 2 { taken.to_vec() } else { taken.chunks_exact(2).map(|f| ((f[0] as i32 + f[1] as i32) / 2) as i16).collect() };
        if self.open.is_none() {
            let format = Format { rate: self.rate, channels };
            let (coder, head) = match self.kind {
                names::FLAC => (Coder::Flac(Encoder::new(self.rate, channels)), flacenc::head(self.rate, channels, &flacenc::Whole::default()).to_vec()),
                names::OPUS => {
                    let serial = mind::ogg::crc32(0, self.name().as_bytes());
                    (Coder::Opus(Box::new(Stream::new(channels as usize, serial))), opus::head(channels as u8, serial))
                }
                _ => (Coder::Plain, header(format, None).to_vec()),
            };
            disk.begin(&self.name(), &head)?;
            self.open = Some(Open { format, frames: 0, size: 0, coder });
        }
        let Some(open) = &mut self.open else { return Ok(()) };
        let mut bytes = Vec::with_capacity(sound.len() * 2);
        match &mut open.coder {
            Coder::Flac(coder) => {
                let before = coder.count.clone();
                coder.block(&sound, &mut bytes);
                // A block the disk does not take is none of the stream's: its sound is still held.
                let added = self.add(disk, &bytes);
                if added.is_err() { if let Some(Open { coder: Coder::Flac(coder), .. }) = &mut self.open { coder.count = before; } }
                added?;
            }
            Coder::Opus(_) => self.speech(disk, |stream, bytes| stream.block(&sound, bytes))?,
            Coder::Plain => { bytes.extend(sound.iter().flat_map(|s| s.to_le_bytes())); self.add(disk, &bytes)?; }
        }
        if let Some(open) = &mut self.open { open.frames += frames as u64; }
        self.loose += frames as u64;
        self.held.drain(..frames * 2);
        if self.frames() >= self.limit { return self.close(disk, false); }
        // Another piece would make it more than a second.
        let piece = self.block().unwrap_or(PIECE / (channels as usize * 2));
        if self.loose + piece as u64 > self.rate as u64 { self.settle(disk)?; }
        Ok(())
    }

    // The sound written is on the medium, and the marks in it beside it.
    fn settle<D: Disk>(&mut self, disk: &mut D) -> Result<(), D::Error> {
        disk.flush()?;
        self.loose = 0;
        self.keep_notes(disk, false)
    }

    // The marks of the sound that is in the file, beside it; `last`: at its very end too, as no file follows.
    fn keep_notes<D: Disk>(&mut self, disk: &mut D, last: bool) -> Result<(), D::Error> {
        if self.open.is_none() || self.kept { return Ok(()); }
        let frames = self.frames();
        let within = |list: &[u64]| list.iter().filter(|&&at| at < frames || last && at == frames).map(|&at| self.at_ms(at)).collect::<Vec<u64>>();
        let notes = Notes { marks: within(&self.marks), lost: within(&self.lost) };
        self.kept = notes.marks.len() == self.marks.len() && notes.lost.len() == self.lost.len();
        if notes.is_empty() && !self.noted { return Ok(()); }
        self.noted = !notes.is_empty();
        let name = self.name();
        disk.notes(&name, (!notes.is_empty()).then(|| notes.text(&name)).as_deref())
    }

    // The file is whole; the next sound begins another, with the marks that stand in it.
    fn close<D: Disk>(&mut self, disk: &mut D, last: bool) -> Result<(), D::Error> {
        self.speech(disk, |stream, bytes| stream.finish(bytes))?;
        self.end(disk, last)
    }

    // The file ends with what the disk took of it.
    fn end<D: Disk>(&mut self, disk: &mut D, last: bool) -> Result<(), D::Error> {
        if self.open.is_none() { return Ok(()); }
        self.kept = false;
        let notes = self.keep_notes(disk, last);
        let Some(open) = self.open.take() else { return Ok(()) };
        self.loose = 0;
        for list in [&mut self.marks, &mut self.lost] {
            list.retain(|&at| at > open.frames || !last && at == open.frames);
            list.iter_mut().for_each(|at| *at -= open.frames);
        }
        (self.before, self.part, self.kept, self.noted) = (self.before + open.frames, self.part + 1, self.marks.is_empty() && self.lost.is_empty(), false);
        match &open.coder {
            Coder::Flac(coder) => disk.end(0, &coder.whole(), flacenc::HEADER as u64 + open.size)?,
            // Its last page is marked as the stream's last.
            Coder::Opus(stream) => { let (at, page) = stream.last().unwrap_or_default(); disk.end(at, &page, opus::HEADER as u64 + open.size)? }
            Coder::Plain => disk.end(0, &header(open.format, Some(open.size as u32)), HEADER as u64 + open.size)?,
        }
        notes
    }
}

fn differ(samples: &[i16]) -> bool { samples.chunks_exact(2).any(|f| f[0] != f[1]) }
