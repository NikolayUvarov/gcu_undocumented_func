//! The decoders of files from anywhere, fed with changed samples (500-ASR-0019): sound (ALAC in MP4, FLAC, MP3, Ogg Vorbis and
//! Opus), pictures (PNG, BMP, JPEG, EXIF), AVI video, ZIP archives and OpenType fonts. None may panic, end the memory it was
//! given or run without an end, and what they say of a file has to agree with what they give. tests/fuzz_inputs.rs has the loop.
#![allow(dead_code)]
extern crate alloc;

#[path = "../libmind/src/alac.rs"]
mod alac;
#[path = "../libmind/src/avi.rs"]
mod avi;
#[path = "../libmind/src/bmp.rs"]
mod bmp;
#[path = "../libmind/src/cff.rs"]
mod cff;
#[path = "../libmind/src/exif.rs"]
mod exif;
#[path = "../libmind/src/flac.rs"]
mod flac;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[path = "../libmind/src/movie.rs"]
mod movie;
#[path = "../libmind/src/mp3.rs"]
mod mp3;
#[path = "../libmind/src/mp4.rs"]
mod mp4;
#[path = "../libmind/src/ogg.rs"]
mod ogg;
#[path = "../libmind/src/opentype.rs"]
mod opentype;
#[path = "../libmind/src/opus.rs"]
mod opus;
#[path = "../libmind/src/picture.rs"]
mod picture;
#[path = "../libmind/src/png.rs"]
mod png;
#[path = "../libmind/src/resample.rs"]
mod resample;
#[path = "../libmind/src/vorbis.rs"]
mod vorbis;
#[path = "../libmind/src/zip.rs"]
mod zip;

mod fuzz_inputs;
use fuzz_inputs::{fuzz, Random};

/// The memory a decoder may take, as `play` gives it.
const QUOTA: usize = 4 * 1024 * 1024;
/// A picture's limit in bytes of its decoder's memory.
const LIMIT: usize = 8 * 1024 * 1024;

/// The files of a directory of samples with one of these endings that `good` accepts, the small ones: a change then falls on a
/// header more often.
fn samples(directory: &str, endings: &[&str], most: usize, good: fn(&[u8]) -> bool) -> Vec<Vec<u8>> {
    let mut names: Vec<_> = std::fs::read_dir(format!("tests/data/{directory}")).unwrap().map(|f| f.unwrap().path()).collect();
    names.sort();
    let read: Vec<Vec<u8>> = names.iter().filter(|p| endings.iter().any(|e| p.to_string_lossy().ends_with(e))).map(|p| std::fs::read(p).unwrap()).filter(|b| b.len() <= most && good(b)).collect();
    assert!(!read.is_empty(), "no samples in {directory}");
    read
}

/// The most blocks a changed file is played for.
const BLOCKS: usize = 40;

/// Plays a decoder from the start and from three places of `random`: a block holds what it says for each channel.
macro_rules! play {
    ($decoder:expr, $next:ident, $channels:expr, $total:expr, $random:expr) => {{
        let mut decoder = $decoder;
        let (channels, total) = ($channels(&decoder), $total(&decoder));
        assert!(channels > 0, "a sound of no channels");
        for turn in 0..4 {
            if turn > 0 { let any = $random.next() % total.saturating_add(1); let at = *$random.pick(&[0, total / 2, total.saturating_sub(1), total, u64::MAX, any]); let _ = decoder.seek(at); }
            for _ in 0..BLOCKS {
                let Some(block) = decoder.$next() else { break };
                for channel in 0..channels { let _ = decoder.samples(channel)[..block.samples].iter().fold(0i64, |a, &s| a + s as i64); }
            }
        }
    }};
}

#[test]
fn sound_files_play_or_end() {
    const WORDS: &[&[u8]] = &[b"OggS\0\x04", b"OggS\0\x01", b"OggS\0\0", b"\x01vorbis", b"\x03vorbis", b"\x05vorbis", b"OpusHead\x01", b"OpusTags", b"METADATA_BLOCK_PICTURE=", b"fLaC", b"\xFF\xF8", b"\xFF\xFB\x90\x44", b"ID3\x03\0\0\0\0\0\x7F", b"APIC", b"Xing", b"LAME3.100", b"TAG", b"stsz", b"stco", b"stsc", b"moov", b"\0\0\0\x08free", b"\xFF\xFF\xFF\xFF", b"\0\0\0\0", b"\0"];
    let long = 30 * 1024;
    fuzz("alac", 500_0101, 1200, &samples("alac", &[".m4a", ".mov"], long, |b| alac::Decoder::new(b, QUOTA).is_ok()), WORDS, |input, random| {
        let Ok(decoder) = alac::Decoder::new(input, QUOTA) else { return false };
        for name in ["title", "artist", "album", "\u{A9}nam"] { let _ = decoder.tag(name); }
        let _ = decoder.picture();
        play!(decoder, next_block, |d: &alac::Decoder| d.info().channels as usize, |d: &alac::Decoder| d.info().total, random);
        true
    });
    fuzz("flac", 500_0102, 1200, &samples("flac", &[".flac"], long, |b| flac::Decoder::new(b, QUOTA).is_ok()), WORDS, |input, random| {
        let Ok(decoder) = flac::Decoder::new(input, QUOTA) else { return false };
        let _ = (decoder.comment("title"), decoder.picture());
        play!(decoder, next_frame, |d: &flac::Decoder| d.info().channels as usize, |d: &flac::Decoder| d.info().total, random);
        true
    });
    fuzz("mp3", 500_0103, 150, &samples("mp3", &[".mp3"], long, |b| mp3::Decoder::new(b, QUOTA).is_ok()), WORDS, |input, random| {
        let Ok(decoder) = mp3::Decoder::new(input, QUOTA) else { return false };
        let _ = (decoder.tag("title"), decoder.picture());
        play!(decoder, next_frame, |d: &mp3::Decoder| d.info().channels as usize, |d: &mp3::Decoder| d.info().total, random);
        true
    });
}

/// The pages' checksums made right again, in most inputs: without them a change ends at the page's check.
fn sealed(input: &[u8], random: &mut Random) -> Vec<u8> {
    let mut bytes = input.to_vec();
    if random.below(4) == 0 { return bytes; }
    let mut at = 0;
    while let Some(found) = bytes[at..].windows(4).position(|w| w == b"OggS") {
        let start = at + found;
        at = start + 4;
        let Some(&count) = bytes.get(start + 26) else { break };
        let Some(lacing) = bytes.get(start + 27..start + 27 + count as usize) else { continue };
        let end = start + 27 + count as usize + lacing.iter().map(|&n| n as usize).sum::<usize>();
        if end > bytes.len() { continue; }
        bytes[start + 22..start + 26].fill(0);
        let sum = ogg::crc32(0, &bytes[start..end]);
        bytes[start + 22..start + 26].copy_from_slice(&sum.to_le_bytes());
    }
    bytes
}

#[test]
fn ogg_files_play_or_end() {
    const WORDS: &[&[u8]] = &[b"\x01vorbis", b"\x03vorbis", b"\x05vorbis", b"BCV", b"OpusHead\x01", b"OpusTags", b"METADATA_BLOCK_PICTURE=", b"\xFF\xFF\xFF\xFF", b"\0\0\0\0", b"\0", b"\xFF", b"\x80", b"\x03\x3F", b"\xFF\xFE"];
    fuzz("vorbis", 500_0104, 700, &samples("vorbis", &[".ogg"], 30 * 1024, |b| vorbis::Decoder::new(b, QUOTA).is_ok()), WORDS, |input, random| {
        let bytes = sealed(input, random);
        let Ok(decoder) = vorbis::Decoder::new(&bytes, QUOTA) else { return false };
        let _ = (decoder.tag("title"), decoder.picture(), decoder.after(), decoder.lost(), decoder.junk());
        play!(decoder, next_block, |d: &vorbis::Decoder| d.info().channels as usize, |d: &vorbis::Decoder| d.info().total, random);
        true
    });
    fuzz("opus", 500_0105, 100, &samples("opus", &[".opus"], 30 * 1024, |b| opus::ogg::Decoder::new(b, QUOTA).is_ok()), WORDS, |input, random| {
        let bytes = sealed(input, random);
        let Ok(mut decoder) = opus::ogg::Decoder::new(&bytes, QUOTA) else { return false };
        let _ = (decoder.tag("title"), decoder.picture(), decoder.after(), decoder.lost(), decoder.junk());
        let (channels, total) = (decoder.info().channels as usize, decoder.info().total);
        for turn in 0..3 {
            if turn > 0 { let _ = decoder.seek(*random.pick(&[0, total / 2, total, u64::MAX])); }
            for _ in 0..BLOCKS {
                let Some(block) = decoder.next_block() else { break };
                for index in [0, block.samples / 2, block.samples.saturating_sub(1)] { for channel in 0..channels { if index < block.samples { let _ = decoder.sample(index, channel); } } }
            }
        }
        true
    });
    // Packets by themselves, as a call or a stream gives them, lost ones between.
    let packets: Vec<Vec<u8>> = samples("opus", &[".opus"], 30 * 1024, |b| opus::ogg::Decoder::new(b, QUOTA).is_ok()).iter().filter_map(|file| ogg_packets(file).into_iter().nth(6)).collect();
    fuzz("opus-packet", 500_0106, 1000, &packets, WORDS, |input, random| {
        let channels = 1 + random.below(2);
        let mut decoder = opus::Decoder::new(channels);
        let mut pcm = vec![0i16; 5760 * channels];
        let size = *random.pick(&[120, 240, 480, 960, 1920, 2880, 5760]);
        let whole = decoder.decode(Some(&input[..input.len().min(1500)]), &mut pcm, 5760).is_ok_and(|n| n <= 5760);
        for _ in 0..4 {
            let packet = if random.below(4) == 0 { None } else { Some(&input[..input.len().min(1500)]) };
            if let Ok(n) = decoder.decode(packet, &mut pcm[..size * channels], size) { assert!(n <= size, "{n} samples in a room for {size}"); }
        }
        whole
    });
}

/// The packets of the first stream of an Ogg file.
fn ogg_packets(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut packets = ogg::Packets::new(ogg::page(bytes, 0).unwrap().serial, 0, bytes.len());
    let mut all = Vec::new();
    let mut data = Vec::new();
    while packets.next(bytes, Some(&mut data)).is_some() { all.push(core::mem::take(&mut data)); }
    all
}

/// Every row a decoder gives lies in the picture whose size it returns.
fn rows(input: &[u8], random: &mut Random) -> bool {
    if random.below(4) == 0 { let _ = rows_within(input, random.below(64 * 1024), random); }
    rows_within(input, LIMIT, random)
}

fn rows_within(input: &[u8], limit: usize, random: &mut Random) -> bool {
    let size = picture_size(input);
    let mut good = false;
    let mut seen: Vec<(usize, usize)> = Vec::new();
    let mut check = |name: &str, answer: Result<(usize, usize), ()>, seen: &mut Vec<(usize, usize)>| {
        if let Ok((width, height)) = answer {
            assert!(width > 0 && height > 0, "{name}: a picture of {width} x {height}");
            for &(y, w) in seen.iter() { assert!(y < height && w == width, "{name}: row {y} of {w} in {width} x {height}"); }
            if name != "preview" { assert_eq!(size, Some((width, height)), "{name}: its size by its header"); }
            good = true;
        }
        seen.clear();
    };
    let answer = png::decode(input, 0xFF_FFFF, limit, &mut |y, row| seen.push((y, row.len()))).map_err(|_| ()); check("png", answer, &mut seen);
    let answer = bmp::decode(input, limit, &mut |y, row| seen.push((y, row.len()))).map_err(|_| ()); check("bmp", answer, &mut seen);
    let answer = jpegdec::decode(input, limit, &mut |y, row| seen.push((y, row.len()))).map_err(|_| ()); check("jpeg", answer, &mut seen);
    let answer = jpegdec::progressive(input, limit, &mut |y, row| seen.push((y, row.len()))).map_err(|_| ()); check("progressive", answer, &mut seen);
    let answer = jpegdec::preview(input, limit, &mut |y, row| seen.push((y, row.len()))).map_err(|_| ()); check("preview", answer, &mut seen);
    let _ = jpegdec::inks(input, limit, *random.pick(&[None, Some(false), Some(true)]), &mut |_, _, _| {});
    good
}

fn picture_size(input: &[u8]) -> Option<(usize, usize)> { png::size(input).or_else(|| bmp::size(input)).or_else(|| jpegdec::size(input)) }

/// The checksums of a PNG's chunks made right again.
fn chunked(input: &[u8]) -> Vec<u8> {
    let mut bytes = input.to_vec();
    let mut at = 8;
    while let Some(head) = bytes.get(at..at + 8) {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let Some(end) = at.checked_add(8 + len).filter(|&end| end + 4 <= bytes.len()) else { break };
        let sum = zip::crc32_update(0xFFFF_FFFF, &bytes[at + 4..end]) ^ 0xFFFF_FFFF;
        bytes[end..end + 4].copy_from_slice(&sum.to_be_bytes());
        at = end + 4;
    }
    bytes
}

#[test]
fn pictures_are_drawn_or_refused() {
    const PNG: &[&[u8]] = &[b"IHDR", b"IDAT", b"IEND", b"PLTE", b"tRNS", b"\0\0\0\0", b"\0\0\0\x01", b"\x7F\xFF\xFF\xFF", b"\x10", b"\x03", b"\x01", b"\x78\x9C"];
    fuzz("png", 500_0111, 2500, &samples("images", &[".png"], 20 * 1024, |b| png::decode(b, 0, LIMIT, &mut |_, _| {}).is_ok()), PNG, |input, random| if input.starts_with(b"\x89PNG") && random.below(4) > 0 { rows(&chunked(input), random) } else { rows(input, random) });
    fuzz("bmp", 500_0112, 2500, &samples("images", &[".bmp"], 20 * 1024, |b| bmp::decode(b, LIMIT, &mut |_, _| {}).is_ok()), &[b"BM", b"\x28\0\0\0", b"\xFF\xFF\xFF\xFF", b"\0\0\0\x80", b"\x01\0\x08\0", b"\x03\0\0\0", b"\0\0\0\0"], rows);
    const JPEG: &[&[u8]] = &[b"\xFF\xD8", b"\xFF\xD9", b"\xFF\xC0\0\x11\x08", b"\xFF\xC2\0\x11\x08", b"\xFF\xC4", b"\xFF\xDA\0\x0C\x03", b"\xFF\xDB\0\x43\0", b"\xFF\xDD\0\x04\0\x01", b"\xFF\xD0", b"\xFF\0", b"\xFF\xFF", b"\0\0", b"\x44", b"\x11", b"\x3F\0"];
    fuzz("jpeg", 500_0113, 1500, &samples("images", &[".jpg"], 12 * 1024, |b| jpegdec::progressive(b, LIMIT, &mut |_, _| {}).is_ok() || jpegdec::decode(b, LIMIT, &mut |_, _| {}).is_ok()), JPEG, rows);
    const TIFF: &[&[u8]] = &[b"Exif\0\0", b"II*\0\x08\0\0\0", b"MM\0*\0\0\0\x08", b"\x12\x01\x03\0", b"\x69\x87\x04\0", b"\x03\x90\x02\0\x14\0\0\0", b"2026:12:31 23:59:60\0", b"0000:00:00 00:00:00\0", b"\xFF\xFF\xFF\xFF", b"\0\0\0\0", b"\xFF\xE1"];
    fuzz("exif", 500_0114, 20_000, &samples("images", &["exif.jpg"], 64 * 1024, |_| true), TIFF, |input, _| {
        let read = exif::read(input);
        assert!(read.turn.quarters < 4 && !read.camera.chars().any(char::is_control), "{:?}", read.camera);
        read.taken.is_some()
    });
}

fn read_at(bytes: &[u8], at: usize, out: &mut [u8]) -> usize { let from = bytes.get(at..).unwrap_or(&[]); let n = from.len().min(out.len()); out[..n].copy_from_slice(&from[..n]); n }

#[test]
fn films_are_read_or_refused() {
    const WORDS: &[&[u8]] = &[b"RIFF", b"AVI ", b"LIST", b"hdrl", b"avih", b"strl", b"strh", b"strf", b"vids", b"auds", b"MJPG", b"movi", b"00dc", b"01wb", b"idx1", b"indx", b"ix00", b"JUNK", b"rec ", b"OpenDML", b"\xFF\xFF\xFF\xFF", b"\0\0\0\0", b"\x01\0\0\0", b"\0\0\0\x80"];
    fuzz("movie", 500_0121, 6000, &samples("video", &[".avi"], 512 * 1024, |b| movie::Movie::open(b.len(), &mut |at, out| read_at(b, at, out)).is_ok()), WORDS, |input, random| {
        let mut read = |at: usize, out: &mut [u8]| read_at(input, at, out);
        if let Some(shape) = avi::shape(&input[..input.len().min(1024)]) {
            let index = avi::scan(&shape, input.len(), &mut read);
            assert!(index.end() <= input.len() + 1, "chunks after the file's end");
            let _ = (index.index(), index.rest(input.len()), index.samples());
        }
        let _ = movie::Movie::unpacked(input);
        let Ok(movie) = movie::Movie::open(input.len(), &mut read) else { return false };
        assert!(movie.rate > 0 && movie.scale > 0 && movie.width > 0 && movie.height > 0);
        for piece in movie.frames.iter().chain(movie.sound.iter().flat_map(|s| &s.pieces)) { assert!(piece.at as usize + piece.len as usize <= input.len(), "a piece outside the file"); }
        for us in [0, movie.length() / 2, movie.length(), u64::MAX, random.next()] { let n = movie.at(us); assert!(n < movie.frames.len().max(1)); let _ = (movie.picture(n), movie.time(n)); }
        if let Some(track) = &movie.sound {
            for at in [0, track.samples() / 2, track.samples(), u64::MAX, random.next()] {
                if let Some(piece) = track.from(at) { let mut out = Vec::new(); track.stereo(&input[piece.at as usize..][..piece.len as usize], &mut out); assert!(out.len() % 2 == 0); }
            }
        }
        // What `play` keeps of a film it opened once reads back as it was.
        let kept = movie::Movie::unpacked(&movie.packed()).expect("the kept list reads back");
        assert!((kept.width, kept.height, kept.frames.len()) == (movie.width, movie.height, movie.frames.len()));
        true
    });
}

#[test]
fn archives_are_opened_or_refused() {
    const WORDS: &[&[u8]] = &[b"PK\x03\x04", b"PK\x01\x02", b"PK\x05\x06", b"PK\x06\x06", b"PK\x06\x07", b"PK\x07\x08", b"../", b"/", b"\\", b"\0", b"\x01\0", b"\x08\0", b"\xFF\xFF", b"\xFF\xFF\xFF\xFF", b"\0\0\0\0"];
    fuzz("zip", 500_0131, 8000, &samples("zip", &[".zip"], 128 * 1024, |b| zip::Archive::open(b, zip::Limits::default()).is_ok_and(|a| a.entries().any(|e| a.read(&e, &mut |_| true).is_ok()))), WORDS, |input, random| {
        let limits = zip::Limits::default();
        let archive = zip::Archive::open(input, limits);
        let mut source: &[u8] = input;
        let streamed = zip::StreamArchive::open(&mut source, limits);
        let mut read = 0;
        if let Ok(archive) = &archive {
            for entry in archive.entries().take(16) {
                assert!(!entry.name.split('/').any(|part| part == "..") && !entry.name.starts_with('/') && !entry.name.contains(['\\', '\0', ':']), "a name out of its directory: {:?}", entry.name);
                let mut bytes = 0usize;
                if archive.read(&entry, &mut |part| { bytes += part.len(); bytes < 1 << 20 }).is_ok() { read += 1; }
            }
        }
        if let Ok(archive) = &streamed {
            for entry in archive.entries().take(16) { let mut bytes = 0usize; let _ = archive.read(&mut source, &entry, &mut |part| { bytes += part.len(); bytes < 1 << 20 }); }
        }
        let mut bytes = 0usize;
        let at = random.below(input.len() + 1);
        let _ = (inflate::inflate(&input[at..], &mut |part| { bytes += part.len(); bytes < 1 << 20 }), inflate::zlib(&input[at..], &mut |_| true));
        read > 0
    });
}

/// A pen that only counts, and ends no earlier than the glyph.
#[derive(Default)]
struct Count(usize);
impl opentype::Pen for Count {
    fn move_to(&mut self, _: i32, _: i32) { self.0 += 1; }
    fn line_to(&mut self, _: i32, _: i32) { self.0 += 1; }
    fn quad_to(&mut self, _: i32, _: i32, _: i32, _: i32) { self.0 += 1; }
    fn curve_to(&mut self, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32) { self.0 += 1; }
    fn close(&mut self) { self.0 += 1; }
}

#[test]
fn fonts_are_drawn_or_refused() {
    let whole = std::fs::read("third_party/fonts/PTSerif-Regular.ttf").unwrap();
    // Changes fall on the font's list of tables and on the starts of its tables, where the numbers that lead elsewhere are.
    let tables: Vec<usize> = (0..u16::from_be_bytes([whole[4], whole[5]]) as usize).map(|n| u32::from_be_bytes(whole[12 + 16 * n + 8..][..4].try_into().unwrap()) as usize).collect();
    fuzz("font", 500_0141, 2500, &[whole.clone()], &[], |input, random| {
        let mut bytes = input.to_vec();
        for _ in 0..if input == whole { 0 } else { random.below(6) } {
            let at = *random.pick(&tables) + random.below(120);
            if let Some(two) = bytes.get_mut(at..at + 2) { two.copy_from_slice(&random.pick(&[0u16, 1, 0x7FFF, 0x8000, 0xFFFF, 0x00FF, 0x0100, 0x4000]).to_be_bytes()); }
        }
        let count = opentype::Font::count(&bytes);
        if random.below(8) == 0 { let _ = opentype::Font::new(bytes.clone(), random.below(count + 2)); }
        let Ok(font) = opentype::Font::new(bytes, 0) else { return false };
        let _ = (font.style(), font.measures(), font.by_name(b"A"), font.by_table(3, 1, 65), font.has_characters());
        let mut drawn = 0;
        for letter in ['A', 'g', 'Я', 'ё', '\u{0}', '\u{10FFFF}'] {
            let Some(glyph) = font.glyph(letter) else { continue };
            let mut pen = Count::default();
            drawn += font.outline(glyph, &mut pen) as usize;
            let _ = (font.advance(glyph), font.bearing(glyph));
        }
        for _ in 0..8 { let _ = font.outline(random.next() as u16, &mut Count::default()); }
        drawn > 0
    });
}
