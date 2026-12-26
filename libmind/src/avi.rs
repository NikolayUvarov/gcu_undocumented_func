//! An AVI file with one Motion JPEG stream (issue 093) and, for a recorder, a 16-bit PCM sound stream beside it
//! (205-APP-0196): the header before the chunks, the frames as `00dc` chunks and the sound as `01wb` chunks in the order
//! they were written, the `idx1` index after them. The header has a fixed size, so a writer puts it first with the counts
//! it has, appends the chunks, and writes it again with the final counts. A frame of no bytes repeats the one before
//! (players show the previous frame for it). A file cut before its index (the power gone, the program killed) is read
//! again chunk by chunk (`scan`) and given its index and header. No system calls: tests/jpeg_host.rs.
use alloc::vec::Vec;

/// Bytes before the first chunk of a file without sound: RIFF, the `hdrl` list (avih, strl with strh and strf) and the
/// `movi` list's header.
pub const HEADER: usize = 224;
/// Where the `movi` list's fourcc is in a file without sound; `idx1` offsets count from it (the first chunk is at 4).
pub const MOVI: usize = HEADER - 4;
/// What the sound stream's `strl` list adds to the header.
const SOUND_LIST: usize = 100;

/// The sound stream: 16-bit PCM, `channels` interleaved, `rate` samples a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound { pub rate: u32, pub channels: u16 }

impl Sound {
    /// Bytes of one sample of every channel.
    pub fn block(self) -> u32 { self.channels as u32 * 2 }
    pub fn bytes_per_second(self) -> u32 { self.rate * self.block() }
}

/// The header's length for a file with `sound` or without.
pub const fn header_len(sound: Option<Sound>) -> usize { HEADER + if sound.is_some() { SOUND_LIST } else { 0 } }

/// The chunks written so far: the frames' and the sound's offsets (from `movi`) and sizes, for the index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index { pub frames: Vec<(u32, u32)>, pub movi: u32, pub largest: u32, pub sound: Option<Sound>, pub blocks: Vec<(u32, u32)>, pub largest_block: u32 }

impl Index {
    /// An index for a file with a sound stream.
    pub fn with_sound(sound: Sound) -> Self { Self { sound: Some(sound), ..Self::default() } }

    /// Where the first chunk goes.
    pub fn start(&self) -> usize { header_len(self.sound) }

    /// A frame of `len` bytes is appended: where its chunk goes in the file, and the chunk's 8-byte header (its data,
    /// then a pad byte when `len` is odd, follow).
    pub fn add(&mut self, len: u32) -> (usize, [u8; 8]) {
        self.largest = self.largest.max(len);
        let at = self.chunk(len);
        self.frames.push(at);
        self.place(at, *b"00dc")
    }

    /// A block of sound of `len` bytes (whole samples of every channel) is appended, as a frame is.
    pub fn add_sound(&mut self, len: u32) -> (usize, [u8; 8]) {
        self.largest_block = self.largest_block.max(len);
        let at = self.chunk(len);
        self.blocks.push(at);
        self.place(at, *b"01wb")
    }

    // The next chunk's offset (from `movi`, as the index counts) and size; `movi` moves past it.
    fn chunk(&mut self, len: u32) -> (u32, u32) {
        let at = (self.movi + 4, len);
        self.movi += 8 + len + (len & 1);
        at
    }

    // Where the chunk at `offset` (from `movi`) is in the file, and its header.
    fn place(&self, (offset, len): (u32, u32), fourcc: [u8; 4]) -> (usize, [u8; 8]) {
        let mut chunk = [0u8; 8];
        chunk[..4].copy_from_slice(&fourcc);
        chunk[4..].copy_from_slice(&len.to_le_bytes());
        (self.start() + offset as usize - 4, chunk)
    }

    /// The samples of every channel written so far.
    pub fn samples(&self) -> u32 { self.sound.map_or(0, |s| self.blocks.iter().map(|b| b.1).sum::<u32>() / s.block()) }

    /// The `idx1` chunk, in the file's order: each sound block and each frame a key frame, a repeated frame (no bytes) not.
    pub fn index(&self) -> Vec<u8> {
        let count = self.frames.len() + self.blocks.len();
        let mut out = Vec::with_capacity(8 + 16 * count);
        out.extend_from_slice(b"idx1");
        out.extend_from_slice(&(16 * count as u32).to_le_bytes());
        let (mut frames, mut blocks) = (self.frames.iter().peekable(), self.blocks.iter().peekable());
        loop {
            let frame = match (frames.peek(), blocks.peek()) {
                (Some(f), Some(b)) => f.0 < b.0,
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => break,
            };
            let (fourcc, &(offset, len)) = if frame { (b"00dc", frames.next().unwrap()) } else { (b"01wb", blocks.next().unwrap()) };
            out.extend_from_slice(fourcc);
            out.extend_from_slice(&(if len > 0 || !frame { 0x10u32 } else { 0 }).to_le_bytes()); // AVIIF_KEYFRAME
            out.extend_from_slice(&offset.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
        }
        out
    }

    /// Where `idx1` goes: after the last chunk.
    pub fn end(&self) -> usize { self.start() + self.movi as usize }

    /// What makes a file of `len` bytes that ends with these chunks or goes on past them whole: where it is written, and the
    /// index, after the padding byte of the last chunk where the file was cut before it.
    pub fn rest(&self, len: usize) -> (usize, Vec<u8>) {
        let mut out = alloc::vec![0; self.end().saturating_sub(len)];
        let at = self.end() - out.len();
        out.append(&mut self.index());
        (at, out)
    }
}

fn put(out: &mut Vec<u8>, words: &[u32]) { for w in words { out.extend_from_slice(&w.to_le_bytes()); } }

/// The header for `width` × `height` frames at `fps`, with the chunks of `index` and its sound stream if it has one
/// (and, when `indexed`, the `idx1` chunk after them counted in the RIFF size).
pub fn header(width: u32, height: u32, fps: u32, index: &Index, indexed: bool) -> Vec<u8> {
    let frames = index.frames.len() as u32;
    let chunks = frames + index.blocks.len() as u32;
    let idx1 = if indexed { 8 + 16 * chunks } else { 0 };
    let start = index.start() as u32;
    let riff = (start - 8) + index.movi + idx1;
    let sound = index.sound;
    let mut out = Vec::with_capacity(start as usize);
    out.extend_from_slice(b"RIFF");
    put(&mut out, &[riff]);
    out.extend_from_slice(b"AVI LIST");
    put(&mut out, &[192 + if sound.is_some() { SOUND_LIST as u32 } else { 0 }]);
    out.extend_from_slice(b"hdrlavih");
    // avih: µs per frame, max bytes per second, padding, flags (AVIF_HASINDEX), frames, initial frames, streams,
    // suggested buffer, width, height, four reserved.
    let per_second = index.largest * fps + sound.map_or(0, Sound::bytes_per_second);
    put(&mut out, &[56, 1_000_000 / fps.max(1), per_second, 0, if indexed { 0x10 } else { 0 }, frames, 0, 1 + sound.is_some() as u32,
                    index.largest.max(index.largest_block), width, height, 0, 0, 0, 0]);
    out.extend_from_slice(b"LIST");
    put(&mut out, &[116]);
    out.extend_from_slice(b"strlstrh");
    put(&mut out, &[56]);
    out.extend_from_slice(b"vidsMJPG");
    // flags, priority and language, initial frames, scale, rate, start, length, suggested buffer, quality, sample size.
    put(&mut out, &[0, 0, 0, 1, fps, 0, frames, index.largest, u32::MAX, 0]);
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(width as u16).to_le_bytes());
    out.extend_from_slice(&(height as u16).to_le_bytes());
    out.extend_from_slice(b"strf");
    // BITMAPINFOHEADER: size, width, height, planes and bit count, compression, image size, two densities, colours.
    put(&mut out, &[40, 40, width, height, 1 | 24 << 16]);
    out.extend_from_slice(b"MJPG");
    put(&mut out, &[width * height * 3, 0, 0, 0, 0]);
    if let Some(sound) = sound {
        out.extend_from_slice(b"LIST");
        put(&mut out, &[SOUND_LIST as u32 - 8]);
        out.extend_from_slice(b"strlstrh");
        put(&mut out, &[56]);
        out.extend_from_slice(b"auds\0\0\0\0");
        // As for the frames, a block of samples of every channel the unit: scale, rate in bytes, length in blocks.
        put(&mut out, &[0, 0, 0, sound.block(), sound.bytes_per_second(), 0, index.samples(), index.largest_block, u32::MAX, sound.block(), 0, 0]);
        out.extend_from_slice(b"strf");
        // PCMWAVEFORMAT: PCM, channels, samples a second, bytes a second, block, bits a sample.
        put(&mut out, &[16]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&sound.channels.to_le_bytes());
        put(&mut out, &[sound.rate, sound.bytes_per_second()]);
        out.extend_from_slice(&(sound.block() as u16).to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
    }
    out.extend_from_slice(b"LIST");
    put(&mut out, &[4 + index.movi]);
    out.extend_from_slice(b"movi");
    debug_assert_eq!(out.len(), start as usize);
    out
}

/// What a file's header says: the frames' size and rate, its sound stream, and whether its index was written, as the last
/// thing a writer does. Only this writer's layout is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape { pub width: u32, pub height: u32, pub fps: u32, pub sound: Option<Sound>, pub indexed: bool }

/// The shape of the file whose first bytes are `head` (at least `header_len(Some(..))`, or the whole file if shorter);
/// None for a file this writer did not write.
pub fn shape(head: &[u8]) -> Option<Shape> {
    let word = |at: usize| head.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let half = |at: usize| head.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    if head.get(..4)? != b"RIFF" || head.get(8..16)? != b"AVI LIST" || head.get(20..28)? != b"hdrlavih" { return None; }
    if head.get(96..112)? != b"strlstrh\x38\0\0\0vids" || head.get(112..116)? != b"MJPG" { return None; }
    let (width, height, streams, fps) = (word(64)?, word(68)?, word(56)?, word(132)?);
    let sound = match streams {
        1 => None,
        2 => {
            let at = HEADER - 12;
            if head.get(at..at + 4)? != b"LIST" || head.get(at + 8..at + 24)? != b"strlstrh\x38\0\0\0auds" { return None; }
            if head.get(at + 76..at + 84)? != b"strf\x10\0\0\0" || half(at + 84)? != 1 || half(at + 98)? != 16 { return None; }
            let sound = Sound { channels: half(at + 86)?, rate: word(at + 88)? };
            if sound.channels == 0 || sound.rate == 0 { return None; }
            Some(sound)
        }
        _ => return None,
    };
    let start = header_len(sound);
    (head.get(start - 12..start - 8)? == b"LIST" && head.get(start - 4..start)? == b"movi" && fps > 0).then_some(Shape { width, height, fps, sound, indexed: word(44)? & 0x10 != 0 })
}

/// The index of a file of `len` bytes read again from its chunks, for one cut before its index was written: every whole
/// `00dc` and `01wb` chunk from the first on, up to the first that is cut short or is something else (the `idx1` of a
/// whole file). Of the last one the padding byte may be missing (`Index::rest`). `read(offset, buffer)` reads the file there and returns the bytes read.
pub fn scan(shape: &Shape, len: usize, read: &mut dyn FnMut(usize, &mut [u8]) -> usize) -> Index {
    let mut index = Index { sound: shape.sound, ..Index::default() };
    let mut head = [0u8; 8];
    loop {
        let at = index.end();
        if at + 8 > len || read(at, &mut head) < 8 { return index; }
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        if (at + 8).saturating_add(size as usize) > len { return index; }
        match &head[..4] {
            b"00dc" => { index.add(size); }
            b"01wb" if shape.sound.is_some_and(|s| size % s.block() == 0) => { index.add_sound(size); }
            _ => return index,
        }
    }
}
