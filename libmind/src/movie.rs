//! A video as a player reads it (267-APP-0283): Motion JPEG frames in an AVI file, and PCM sound beside them, as `camera`,
//! `record` and many cameras write them. The streams are found by the header's lists, whatever else is in it; the frames and
//! the sound by the index at the file's end or, in one cut before it, chunk by chunk. The header and the index alone are
//! read, through a function: a frame is then read by where it is. `mind::avi` writes such files, and reads its own to
//! repair them. No system calls: tests/movie_host.rs.
use alloc::vec::Vec;

/// The largest header and the most chunks taken: two million are nine hours at 30 frames a second with their sound.
const HEADER: usize = 1 << 20;
const MOST: usize = 1 << 21;
/// Entries of the index read at a time.
const ENTRIES: usize = 4096;
/// Why a sound is not played.
const MUTE: [&str; 4] = ["its sound is not PCM", "its sound has more than two channels", "its sound has an impossible rate", "its sound is not packed as PCM is"];

/// Bytes of the file: where they begin and how many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece { pub at: u32, pub len: u32 }

/// The sound: PCM of 8, 16 or 24 bits, one or two channels interleaved, `rate` samples of each a second.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track { pub rate: u32, pub channels: usize, pub bits: usize, pub pieces: Vec<Piece>, /** The sample each piece begins with. */ starts: Vec<u64>, samples: u64 }

impl Track {
    fn new(rate: u32, channels: usize, bits: usize) -> Result<Self, &'static str> {
        if ![8, 16, 24].contains(&bits) { return Err(MUTE[0]); }
        if !(1..=2).contains(&channels) { return Err(MUTE[1]); }
        if !(4000..=192_000).contains(&rate) { return Err(MUTE[2]); }
        Ok(Self { rate, channels, bits, pieces: Vec::new(), starts: Vec::new(), samples: 0 })
    }

    /// Bytes of one sample of every channel.
    pub fn block(&self) -> usize { self.channels * self.bits / 8 }
    /// The samples of each channel there are.
    pub fn samples(&self) -> u64 { self.samples }

    fn add(&mut self, piece: Piece) {
        let samples = piece.len as u64 / self.block() as u64;
        if samples > 0 { self.starts.push(self.samples); self.pieces.push(piece); self.samples += samples; }
    }

    /// Where in the file the samples from `sample` on are, up to the end of their piece.
    pub fn from(&self, sample: u64) -> Option<Piece> {
        if sample >= self.samples { return None; }
        let index = self.starts.partition_point(|&start| start <= sample) - 1;
        let (piece, skipped) = (self.pieces[index], ((sample - self.starts[index]) as usize * self.block()) as u32);
        let whole = piece.len - piece.len % self.block() as u32;
        Some(Piece { at: piece.at + skipped, len: whole - skipped })
    }

    /// The samples in `bytes`, stereo, in the 24 bits of `mind::resample`; what is less than one of every channel is left.
    pub fn stereo(&self, bytes: &[u8], out: &mut Vec<i32>) {
        for block in bytes.chunks_exact(self.block()) {
            let one = |channel: usize| match self.bits {
                8 => (block[channel] as i32 - 128) << 16,
                16 => (i16::from_le_bytes([block[channel * 2], block[channel * 2 + 1]]) as i32) << 8,
                _ => i32::from_le_bytes([0, block[channel * 3], block[channel * 3 + 1], block[channel * 3 + 2]]) >> 8,
            };
            out.extend([one(0), one(self.channels - 1)]);
        }
    }
}

/// A video: its size, `rate` / `scale` frames a second, and where each frame is, one of no bytes where the frame before it
/// goes on; its sound, or why that is not played; whether it was written to its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Movie { pub width: usize, pub height: usize, pub rate: u32, pub scale: u32, pub frames: Vec<Piece>, pub sound: Option<Track>, pub mute: Option<&'static str>, pub whole: bool }

/// Reads the file at a place into a buffer, and returns the bytes read.
pub type Read<'a> = &'a mut dyn FnMut(usize, &mut [u8]) -> usize;

fn word(bytes: &[u8], at: usize) -> u32 { bytes.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
fn half(bytes: &[u8], at: usize) -> u16 { bytes.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])) }

/// The chunks of a list held whole: each one's name and its bytes, as many as there are.
fn chunks(mut list: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    core::iter::from_fn(move || {
        let (head, rest) = list.split_at_checked(8)?;
        let len = (word(head, 4) as usize).min(rest.len());
        list = rest.get(len + (len & 1)..).unwrap_or(&[]);
        Some((&head[..4], &rest[..len]))
    })
}

/// What a chunk of the file is to the two streams, by its name: two digits of the stream's number and two letters of what
/// it holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Of { Frame, Sound, Other }

struct Streams { video: usize, sound: Option<usize> }

impl Streams {
    fn of(&self, name: &[u8]) -> Of {
        let number = match name { [a @ b'0'..=b'9', b @ b'0'..=b'9', ..] => (a - b'0') as usize * 10 + (b - b'0') as usize, _ => return Of::Other };
        match &name[2..4] {
            b"dc" | b"db" if number == self.video => Of::Frame,
            b"wb" if Some(number) == self.sound => Of::Sound,
            _ => Of::Other,
        }
    }
}

impl Movie {
    /// Reads the header and the index of a file of `len` bytes.
    pub fn open(len: usize, read: Read) -> Result<Self, &'static str> {
        let mut head = [0; 12];
        if read(0, &mut head) < 12 || head[..4] != *b"RIFF" || head[8..] != *b"AVI " { return Err("not an AVI file"); }
        let len = len.min(u32::MAX as usize);
        let (mut at, mut found, mut movi) = (12, None, None);
        let mut index = None;
        // The file's own lists; what comes after the frames may be cut away.
        while at + 8 <= len {
            let got = read(at, &mut head);
            if got < 8 { break; }
            let size = word(&head, 4) as usize;
            match (&head[..4], &head[8..got]) {
                (b"LIST", b"hdrl") if found.is_none() => {
                    if size > HEADER { return Err("its header is too large"); }
                    let mut list = alloc::vec![0; size.saturating_sub(4).min(len.saturating_sub(at + 12))];
                    let got = read(at + 12, &mut list);
                    list.truncate(got);
                    found = Some(Self::header(&list)?);
                }
                (b"LIST", b"movi") if movi.is_none() => movi = Some(at + 8),
                (b"idx1", _) if movi.is_some() => { index = Some((at + 8, size.min(len - at - 8))); break; }
                _ => {}
            }
            at = at.saturating_add(8 + size + (size & 1));
        }
        let (Some((mut movie, streams)), Some(movi)) = (found, movi) else { return Err("an AVI file with no video in it") };
        movie.whole = index.is_some_and(|index| movie.indexed(&streams, movi, index, len, read));
        if !movie.whole { movie.scan(&streams, movi + 4, len, read); }
        if movie.frames.iter().all(|frame| frame.len == 0) { return Err("a video without a picture"); }
        Ok(movie)
    }

    // What the header's lists say of the streams: the first Motion JPEG one, and the first of sound.
    fn header(list: &[u8]) -> Result<(Self, Streams), &'static str> {
        let (mut video, mut sound, mut mute, mut other, mut number) = (None, None, None, false, 0);
        let mut micros = 0;
        for (name, bytes) in chunks(list) {
            if name == b"avih" { micros = word(bytes, 0); }
            if name != b"LIST" || !bytes.starts_with(b"strl") { continue; }
            let (mut head, mut format) = (&[][..], &[][..]);
            for (name, bytes) in chunks(&bytes[4..]) { match name { b"strh" => head = bytes, b"strf" => format = bytes, _ => {} } }
            match head.get(..4) {
                Some(b"vids") if video.is_none() => {
                    let jpeg = |code: Option<&[u8]>| code.is_some_and(|code| code.eq_ignore_ascii_case(b"MJPG") || code.eq_ignore_ascii_case(b"JPEG"));
                    if jpeg(format.get(16..20)) || jpeg(head.get(4..8)) { video = Some((number, head, format)); } else { other = true; }
                }
                Some(b"auds") if sound.is_none() && mute.is_none() => match Self::track(format) { Ok(track) => sound = Some((number, track)), Err(why) => mute = Some(why) },
                _ => {}
            }
            number += 1;
        }
        let Some((video, head, format)) = video else { return Err(if other { "a video that is not Motion JPEG" } else { "an AVI file with no video in it" }) };
        let (width, height) = (word(format, 4) as usize, (word(format, 8) as i32).unsigned_abs() as usize);
        let (scale, rate) = match (word(head, 20), word(head, 24)) { (0, _) | (_, 0) => (micros, 1_000_000), stated => stated };
        let (sound, track) = match sound { Some((number, track)) => (Some(number), Some(track)), None => (None, None) };
        Ok((Self { sound: track, mute, ..Self::new((width, height), rate, scale)? }, Streams { video, sound }))
    }

    fn new((width, height): (usize, usize), rate: u32, scale: u32) -> Result<Self, &'static str> {
        if width == 0 || height == 0 || width > 16_384 || height > 16_384 { return Err("a video of an impossible size"); }
        // From a frame in ten seconds to a thousand in one.
        if scale == 0 || rate as u64 * 10 < scale as u64 || rate as u64 > scale as u64 * 1000 { return Err("a video of an impossible rate"); }
        Ok(Self { width, height, rate, scale, frames: Vec::new(), sound: None, mute: None, whole: false })
    }

    /// The bytes one is told in, from the worker that opened it (267-APP-0336).
    pub fn packed(&self) -> Vec<u8> {
        let (rate, channels, bits, sounds) = self.sound.as_ref().map_or((0, 0, 0, &[][..]), |sound| (sound.rate, sound.channels, sound.bits, &sound.pieces[..]));
        let mute = self.mute.map_or(0, |why| 1 + MUTE.iter().position(|&one| one == why).unwrap_or(0));
        let head = [self.width as u32, self.height as u32, self.rate, self.scale, self.whole as u32, mute as u32, self.frames.len() as u32, rate, channels as u32, bits as u32, sounds.len() as u32];
        let mut out = Vec::with_capacity((head.len() + 2 * (self.frames.len() + sounds.len())) * 4);
        for value in head.into_iter().chain(self.frames.iter().chain(sounds).flat_map(|piece| [piece.at, piece.len])) { out.extend_from_slice(&value.to_le_bytes()); }
        out
    }

    /// The one told in `bytes`, if there can be such a one: they are trusted no more than a file.
    pub fn unpacked(bytes: &[u8]) -> Option<Self> {
        let (head, rest) = bytes.split_at_checked(11 * 4)?;
        let head = |i: usize| word(head, i * 4);
        let (frames, sounds) = (head(6) as usize, head(10) as usize);
        if frames > MOST || sounds > MOST || rest.len() != (frames + sounds) * 8 { return None; }
        let mut movie = Self::new((head(0) as usize, head(1) as usize), head(2), head(3)).ok()?;
        (movie.whole, movie.mute) = (head(4) != 0, (head(5) as usize).checked_sub(1).and_then(|why| MUTE.get(why).copied()));
        if head(7) != 0 { movie.sound = Some(Track::new(head(7), head(8) as usize, head(9) as usize).ok()?); }
        for (i, piece) in rest.chunks_exact(8).enumerate() {
            let piece = Piece { at: word(piece, 0), len: word(piece, 4) };
            piece.at.checked_add(piece.len)?;
            movie.add(if i < frames { Of::Frame } else { Of::Sound }, piece);
        }
        movie.frames.iter().any(|frame| frame.len > 0).then_some(movie)
    }

    // The sound as WAVEFORMATEX describes it.
    fn track(format: &[u8]) -> Result<Track, &'static str> {
        // WAVE_FORMAT_EXTENSIBLE has the kind of its samples further on.
        let kind = match half(format, 0) { 0xFFFE => half(format, 24), kind => kind };
        let (channels, rate, bits) = (half(format, 2) as usize, word(format, 4), half(format, 14) as usize);
        if kind != 1 { return Err(MUTE[0]); }
        let track = Track::new(rate, channels, bits)?;
        if half(format, 12) as usize != track.block() { return Err(MUTE[3]); }
        Ok(track)
    }

    fn add(&mut self, of: Of, piece: Piece) {
        match of { Of::Frame => self.frames.push(piece), Of::Sound => if let Some(sound) = &mut self.sound { sound.add(piece); }, Of::Other => {} }
    }

    // The index: a name, flags, a place and a length for each chunk. False: it is not this file's, and nothing is taken.
    fn indexed(&mut self, streams: &Streams, movi: usize, (at, size): (usize, usize), len: usize, read: Read) -> bool {
        let (count, mut entries) = ((size / 16).min(MOST), alloc::vec![0; ENTRIES * 16]);
        // Places are counted from the list's name or, by some writers, from the file's start: as the first one is right.
        let mut base = None;
        for first in (0..count).step_by(ENTRIES) {
            let part = &mut entries[..(count - first).min(ENTRIES) * 16];
            let got = read(at + first * 16, part);
            for entry in part[..got].chunks_exact(16) {
                let of = streams.of(&entry[..4]);
                if of == Of::Other { continue; }
                let (place, bytes) = (word(entry, 8) as usize, word(entry, 12));
                if base.is_none() {
                    let mut name = [0; 8];
                    base = [movi, 0].into_iter().find(|base| read(base + place, &mut name) == 8 && name[..4] == entry[..4] && word(&name, 4) == bytes);
                }
                let Some(from) = base.map(|base| base + place + 8) else { return false };
                if from + bytes as usize > len { self.forget(); return false; }
                self.add(of, Piece { at: from as u32, len: bytes });
            }
        }
        !self.frames.is_empty()
    }

    fn forget(&mut self) { self.frames.clear(); if let Some(sound) = &mut self.sound { (sound.samples, sound.pieces, sound.starts) = (0, Vec::new(), Vec::new()); } }

    // Every whole chunk from `at` on, up to the first that is cut short or is something else.
    fn scan(&mut self, streams: &Streams, mut at: usize, len: usize, read: Read) {
        self.forget();
        let mut head = [0; 12];
        for _ in 0..MOST {
            if at + 8 > len || read(at, &mut head) < 8 { return; }
            let bytes = word(&head, 4);
            match &head[..4] {
                // A group of chunks to be read together.
                b"LIST" if head[8..] == *b"rec " => { at += 12; continue; }
                // OpenDML writes its indexes among the chunks.
                b"JUNK" | b"LIST" | [b'i', b'x', ..] => {}
                [b'0'..=b'9', b'0'..=b'9', ..] => {
                    if at + 8 + bytes as usize > len { return; }
                    self.add(streams.of(&head[..4]), Piece { at: at as u32 + 8, len: bytes });
                }
                _ => return,
            }
            at = at.saturating_add(8 + bytes as usize + (bytes & 1) as usize);
        }
    }

    /// When frame `n` is shown, in microseconds from the start; after the last one, the video's length.
    pub fn time(&self, n: usize) -> u64 { (n as u128 * self.scale as u128 * 1_000_000 / self.rate as u128) as u64 }
    pub fn length(&self) -> u64 { self.time(self.frames.len()) }

    /// The frame that shows at a time; the last one after the end.
    pub fn at(&self, us: u64) -> usize {
        let n = (us as u128 * self.rate as u128 / (self.scale as u128 * 1_000_000)) as usize;
        // `time` is rounded down: a frame shows from its own time on.
        let n = if self.time(n.saturating_add(1).min(self.frames.len())) <= us { n + 1 } else { n };
        n.min(self.frames.len().saturating_sub(1))
    }

    /// The frame whose picture frame `n` shows: its own or, when it has none, that of the last before it that has, or of
    /// the first after it at the video's start.
    pub fn picture(&self, n: usize) -> usize {
        let some = |n: &usize| self.frames[*n].len > 0;
        (0..=n.min(self.frames.len() - 1)).rev().find(some).or_else(|| (0..self.frames.len()).find(some)).unwrap_or(0)
    }
}
