//! Host tests of the reader of videos (267-APP-0283, libmind/src/movie.rs): files ffmpeg wrote against what ffprobe reads of
//! them, the files of `mind::avi`'s writer with and without their index, and damaged ones.
#![allow(dead_code)]
extern crate alloc;
#[path = "../libmind/src/avi.rs"]
mod avi;
#[path = "../libmind/src/bmp.rs"]
mod bmp;
#[allow(dead_code)]
#[path = "../libmind/src/gif.rs"]
mod gif;
#[path = "../libmind/src/webp.rs"]
mod webp;
#[path = "../libmind/src/vp8.rs"]
mod vp8;
#[path = "../libmind/src/vp8_tables.rs"]
mod vp8_tables;
#[path = "../libmind/src/vp8l.rs"]
mod vp8l;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[path = "../libmind/src/movie.rs"]
mod movie;
#[path = "../libmind/src/picture.rs"]
mod picture;
#[path = "../libmind/src/png.rs"]
mod png;

use movie::{Movie, Piece};
use picture::Picture;

fn data(name: &str) -> Vec<u8> { std::fs::read(format!("tests/data/video/{name}")).unwrap() }

// Opens a file held whole, and counts how often and how much it is read.
fn open(file: &[u8]) -> (Result<Movie, &'static str>, usize, usize) {
    let (mut reads, mut bytes) = (0, 0);
    let movie = Movie::open(file.len(), &mut |at, buffer| {
        let there = file.get(at..).unwrap_or(&[]);
        let got = there.len().min(buffer.len());
        buffer[..got].copy_from_slice(&there[..got]);
        (reads, bytes) = (reads + 1, bytes + got);
        got
    });
    (movie, reads, bytes)
}

/// What ffprobe says of a file: the line for it, and its packets' kind, place, bytes and time.
type Told = (Vec<String>, Vec<(String, u32, u32, u64)>);
fn told() -> Vec<Told> {
    let mut files: Vec<Told> = Vec::new();
    for line in String::from_utf8(data("packets.txt")).unwrap().lines() {
        let words: Vec<&str> = line.split(' ').collect();
        if words[0] == "file" { files.push((words[1..].iter().map(|word| word.to_string()).collect(), Vec::new())); continue; }
        files.last_mut().unwrap().1.push((words[0].into(), words[1].parse().unwrap(), words[2].parse().unwrap(), words[3].parse().unwrap()));
    }
    files
}

#[test]
fn files_of_ffmpeg_are_read_as_ffprobe_reads_them() {
    let mut read = 0;
    for (file, packets) in told() {
        let bytes = data(&file[0]);
        let (movie, reads, taken) = open(&bytes);
        if file[1] != "mjpeg" { assert_eq!(movie, Err("a video that is not Motion JPEG"), "{file:?}"); continue; }
        let movie = movie.unwrap();
        assert_eq!(Movie::unpacked(&movie.packed()).as_ref(), Some(&movie), "{file:?}: told by a worker it is another one");
        assert!(movie.whole && taken < 24_000 && reads < 20, "{file:?}: {taken} bytes in {reads} reads");
        let (rate, scale) = file[4].split_once('/').unwrap();
        assert_eq!((movie.width.to_string(), movie.height.to_string()), (file[2].clone(), file[3].clone()));
        assert_eq!(movie.rate as u64 * scale.parse::<u64>().unwrap(), movie.scale as u64 * rate.parse::<u64>().unwrap(), "{file:?}");
        // ffprobe gives a packet by where its bytes begin.
        let pieces = |kind: &str| packets.iter().filter(|packet| packet.0 == kind).map(|packet| Piece { at: packet.1, len: packet.2 }).collect::<Vec<_>>();
        // A frame without bytes is no packet to ffprobe: ffmpeg writes one where the picture before it goes on.
        let own: Vec<usize> = (0..movie.frames.len()).filter(|&n| movie.frames[n].len > 0).collect();
        assert_eq!(own.iter().map(|&n| movie.frames[n]).collect::<Vec<_>>(), pieces("video"), "{file:?}");
        for (&n, packet) in own.iter().zip(packets.iter().filter(|packet| packet.0 == "video")) {
            assert!(movie.time(n).abs_diff(packet.3) <= 1, "{file:?}: frame {n} at {} and not {}", movie.time(n), packet.3);
            let jpeg = &bytes[movie.frames[n].at as usize..][..movie.frames[n].len as usize];
            let picture = Picture::decode(jpeg, 0, (1000, 1000), &mut || {}).unwrap();
            assert_eq!((picture.width, picture.height), (movie.width, movie.height), "{file:?}: frame {n}");
        }
        match &file[5][..] {
            "none" => assert!(movie.sound.is_none() && movie.mute.is_none()),
            "mp3" => assert_eq!((&movie.sound, movie.mute), (&None, Some("its sound is not PCM"))),
            _ if file[7] == "6" => assert_eq!((&movie.sound, movie.mute), (&None, Some("its sound has more than two channels"))),
            _ => {
                let sound = movie.sound.as_ref().unwrap();
                assert_eq!((sound.rate.to_string(), sound.channels.to_string()), (file[6].clone(), file[7].clone()));
                assert_eq!(sound.pieces, pieces("audio"));
                let mut sample = 0;
                for packet in packets.iter().filter(|packet| packet.0 == "audio") {
                    assert!((sample * 1_000_000 / sound.rate as u64).abs_diff(packet.3) <= 1);
                    assert_eq!(sound.from(sample), Some(Piece { at: packet.1, len: packet.2 }));
                    sample += packet.2 as u64 / sound.block() as u64;
                }
                assert_eq!((sound.samples(), sound.from(sample)), (sample, None));
            }
        }
        read += 1;
    }
    assert_eq!(read, 5);
}

#[test]
fn the_sound_is_a_sine() {
    // ffmpeg's `sine` is an eighth of full scale: 440 Hz at its rate; made stereo it is 3 dB lower in both channels.
    for name in ["mono8.avi", "ntsc24.avi"] {
        let (bytes, mut stereo) = (data(name), Vec::new());
        let sound = open(&bytes).0.unwrap().sound.unwrap();
        let level = (1 << 20) as f64 / (sound.channels as f64).sqrt();
        for piece in &sound.pieces { sound.stereo(&bytes[piece.at as usize..][..piece.len as usize], &mut stereo); }
        assert_eq!(stereo.len() as u64, sound.samples() * 2);
        for (n, both) in stereo.chunks(2).enumerate() {
            let sine = (n as f64 * 440.0 * std::f64::consts::TAU / sound.rate as f64).sin() * level;
            // Of 8 bits a sample is a 256th of the scale, and ffmpeg rounds it down; a mono one goes to both sides.
            let near = (1 << 10) as f64 + if sound.bits == 8 { 65_536.0 } else { 0.0 };
            assert!(both[0] == both[1] && (both[0] as f64 - sine).abs() <= near, "{name}: sample {n} is {} and not {sine}", both[0]);
        }
    }
}

// A file as `camera` writes it: `frames` gives each frame's bytes, none where it is the one before it again.
fn written(frames: &[Vec<u8>], sound: Option<avi::Sound>, index: bool) -> Vec<u8> {
    let mut chunks = sound.map_or_else(avi::Index::default, avi::Index::with_sound);
    let mut body = Vec::new();
    let mut put = |(at, head): (usize, [u8; 8]), bytes: &[u8], start: usize| {
        assert_eq!(at, start + body.len());
        body.extend_from_slice(&head);
        body.extend_from_slice(bytes);
        if bytes.len() & 1 == 1 { body.push(0); }
    };
    for (n, frame) in frames.iter().enumerate() {
        let start = chunks.start();
        put(chunks.add(frame.len() as u32), frame, start);
        if let Some(sound) = sound {
            let block: Vec<u8> = (0..sound.rate / 10 * sound.channels as u32).flat_map(|i| ((n as u32 * 100 + i) as i16).to_le_bytes()).collect();
            put(chunks.add_sound(block.len() as u32), &block, start);
        }
    }
    // A header without an index is the first one written, when nothing was there yet.
    let mut file = if index { avi::header(48, 32, 10, &chunks, true) } else { avi::header(48, 32, 10, &sound.map_or_else(avi::Index::default, avi::Index::with_sound), false) };
    file.extend_from_slice(&body);
    if index { file.extend_from_slice(&chunks.index()); }
    file
}

fn frames(count: usize) -> Vec<Vec<u8>> {
    (0..count).map(|n| {
        if n % 5 == 0 || n % 5 == 2 {
            let pixels: Vec<u32> = (0..48 * 32).map(|i| if i % 48 < n { 0xFF_FFFF } else { 0x20_40A0 }).collect();
            let mut out = Vec::new();
            jpeg::Encoder::new(80).encode(&pixels, 48, 32, 48, &mut out);
            out
        } else { Vec::new() }
    }).collect()
}

#[test]
fn what_camera_writes_is_read_whole_or_cut() {
    let frames = frames(23);
    for sound in [None, Some(avi::Sound { rate: 8000, channels: 2 }), Some(avi::Sound { rate: 48_000, channels: 1 })] {
        let whole = written(&frames, sound, true);
        let movie = open(&whole).0.unwrap();
        assert!(movie.whole);
        assert_eq!((movie.width, movie.height, movie.rate, movie.scale, movie.length()), (48, 32, 10, 1, 2_300_000));
        for (frame, piece) in frames.iter().zip(&movie.frames) { assert_eq!(&whole[piece.at as usize..][..piece.len as usize], &frame[..]); }
        assert_eq!(movie.frames.len(), 23);
        // An empty frame shows the picture before it.
        assert_eq!([0, 1, 2, 3, 4, 5, 22, 99].map(|n| movie.picture(n)), [0, 0, 2, 2, 2, 5, 22, 22]);
        if let (Some(track), Some(sound)) = (&movie.sound, sound) {
            assert_eq!((track.rate, track.channels, track.bits, track.samples()), (sound.rate, sound.channels as usize, 16, sound.rate as u64 / 10 * 23));
            // From the middle of the fourth piece.
            let piece = track.from(sound.rate as u64 / 10 * 3 + 7).unwrap();
            let mut stereo = Vec::new();
            track.stereo(&whole[piece.at as usize..][..piece.len as usize], &mut stereo);
            let first = 300 + 7 * sound.channels as i32;
            assert_eq!((stereo[0], stereo[1], stereo.len()), (first << 8, (first + sound.channels as i32 - 1) << 8, (sound.rate as usize / 10 - 7) * 2));
        } else { assert!(movie.sound.is_none() && movie.mute.is_none()); }
        // The same without its index, and cut anywhere: every whole chunk is there.
        let cut = written(&frames, sound, false);
        let read = open(&cut).0.unwrap();
        assert!(!read.whole);
        assert_eq!((&read.frames, &read.sound), (&movie.frames, &movie.sound));
        for len in (0..whole.len()).step_by(97).chain([cut.len() - 1, whole.len() - 1]) {
            let there = movie.frames.iter().take_while(|piece| (piece.at + piece.len) as usize <= len).count();
            match open(&cut[..len.min(cut.len())]).0 {
                Ok(read) => assert!(there > 0 && read.frames == movie.frames[..there] && !read.whole, "{len}"),
                Err(_) => assert_eq!(there, 0, "{len}"),
            }
            // A whole one that lost its end: its index is not there, or is not that of what is left.
            if let Ok(read) = open(&whole[..len]).0 { assert!(!read.whole && read.frames[..] == movie.frames[..there], "{len}"); }
        }
    }
}

/// How an OpenDML file is made: its chunks in parts, an `idx1` for the first, each stream's index before the chunks of a
/// part or after them; what its writer never came to write.
#[derive(Clone, Copy)]
struct Dml { idx1: bool, before: bool, indexes: bool, lengths: bool }

// Frames and sound in parts of so many frames each, and where each frame's and each block's bytes are.
fn in_parts(frames: &[Vec<u8>], each: usize, sound: Option<avi::Sound>, dml: Dml) -> (Vec<u8>, Vec<Piece>, Vec<Piece>) {
    let words = |words: &[u32]| words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>();
    let chunk = |name: &[u8], body: &[u8]| [name, &(body.len() as u32).to_le_bytes(), body, &vec![0; body.len() & 1]].concat();
    let count = frames.len().div_ceil(each);
    // Room for the places of the indexes, which are written once they are known.
    let room = |id: &[u8; 4], places: &[(usize, usize)]| {
        let mut body = [&[4, 0, 0, 0][..], &words(&[if dml.indexes { places.len() as u32 } else { 0 }]), id, &[0; 12]].concat();
        for &(at, len) in places { body.extend(words(&[at as u32, 0, len as u32, 1])); }
        body.resize(24 + 16 * (count + 3), 0);
        chunk(b"indx", &body)
    };
    let header = |places: &[Vec<(usize, usize)>; 2]| {
        let mut format = words(&[40, 48, 32, 1 | 24 << 16]);
        format.extend(b"MJPG");
        format.extend([0; 20]);
        let mut lists = chunk(b"avih", &words(&[100_000, 0, 0, 0x10, 0, 0, 2, 0, 48, 32, 0, 0, 0, 0]));
        let video = [&b"vidsMJPG"[..], &words(&[0, 0, 0, 1, 10, 0, 0, 0, 0, 0, 0, 0])].concat();
        lists.extend(chunk(b"LIST", &[b"strl".to_vec(), chunk(b"strh", &video), chunk(b"strf", &format), room(b"00dc", &places[0])].concat()));
        if let Some(sound) = sound {
            let format = [&words(&[1 | (sound.channels as u32) << 16, sound.rate, sound.bytes_per_second(), sound.block() | 16 << 16])[..]].concat();
            lists.extend(chunk(b"LIST", &[b"strl".to_vec(), chunk(b"strh", &[&b"auds"[..], &[0; 52]].concat()), chunk(b"strf", &format), room(b"01wb", &places[1])].concat()));
        }
        chunk(b"LIST", &[b"hdrl".to_vec(), lists].concat())
    };
    let (mut places, mut pieces) = ([Vec::new(), Vec::new()], [Vec::new(), Vec::new()]);
    let mut file = [&b"RIFF\0\0\0\0AVI "[..], &header(&places), &chunk(b"JUNK", &[0; 5])].concat();
    for (part, frames) in frames.chunks(each).enumerate() {
        let riff = if part == 0 { 0 } else { file.extend(b"RIFF\0\0\0\0AVIX"); file.len() - 12 };
        file.extend(b"LIST\0\0\0\0movi");
        let movi = file.len() - 4;
        let streams = 1 + sound.is_some() as usize;
        let sizes = 32 + 8 * frames.len();
        let room = file.len();
        if dml.before { file.resize(room + sizes * streams, 0); }
        let mut idx1 = Vec::new();
        let first = pieces.clone().map(|pieces: Vec<Piece>| pieces.len());
        for (n, frame) in frames.iter().enumerate() {
            let block: Vec<u8> = sound.map_or(Vec::new(), |sound| (0..sound.rate / 10 * sound.channels as u32).flat_map(|i| (((part * each + n) as u32 * 100 + i) as i16).to_le_bytes()).collect());
            for (of, bytes) in [frame, &block].into_iter().enumerate().take(streams) {
                idx1.extend([&[b"00dc", b"01wb"][of][..], &words(&[0x10, (file.len() - movi) as u32, bytes.len() as u32])].concat());
                pieces[of].push(Piece { at: file.len() as u32 + 8, len: bytes.len() as u32 });
                file.extend(chunk([b"00dc", b"01wb"][of], bytes));
            }
        }
        for of in 0..streams {
            // Counted from the part's own list, as ffmpeg does; a frame of no bytes is no key frame.
            let mut index = [&[b"ix00", b"ix01"][of][..], &words(&[sizes as u32 - 8, 2 | 1 << 24, frames.len() as u32]), [b"00dc", b"01wb"][of], &words(&[movi as u32, 0, 0])].concat();
            for piece in &pieces[of][first[of]..] { index.extend(words(&[piece.at - movi as u32, piece.len | if piece.len == 0 { 1 << 31 } else { 0 }])); }
            let at = if dml.before { room + of * sizes } else { file.len() };
            places[of].push((at, sizes));
            if dml.before { file[at..at + sizes].copy_from_slice(&index); } else { file.extend(index); }
        }
        if !dml.lengths && part + 1 == count { break; }
        let len = file.len() - movi;
        file[movi - 4..movi].copy_from_slice(&(len as u32).to_le_bytes());
        if part == 0 && dml.idx1 { file.extend(chunk(b"idx1", &idx1)); }
        let len = file.len() - riff - 8;
        file[riff + 4..riff + 8].copy_from_slice(&(len as u32).to_le_bytes());
    }
    let head = header(&places);
    file[12..12 + head.len()].copy_from_slice(&head);
    let [frames, blocks] = pieces;
    (file, frames, blocks)
}

#[test]
fn a_file_in_parts_is_read_whole_or_cut() {
    let frames = frames(23);
    for sound in [None, Some(avi::Sound { rate: 8000, channels: 2 })] { for each in [7, 23, 1] { for how in 0..16 {
        let dml = Dml { idx1: how & 1 == 0, before: how & 2 == 0, indexes: how & 4 == 0, lengths: how & 8 == 0 };
        let (file, pieces, blocks) = in_parts(&frames, each, sound, dml);
        let (movie, reads, taken) = open(&file);
        let movie = movie.unwrap();
        let what = format!("{each} frames in a part, {how}, sound {}", sound.is_some());
        assert_eq!(movie.frames, pieces, "{what}");
        assert_eq!(movie.sound.as_ref().map(|sound| &sound.pieces), sound.map(|_| &blocks), "{what}");
        if let (Some(track), Some(sound)) = (&movie.sound, sound) {
            assert_eq!(track.samples(), 23 * sound.rate as u64 / 10);
            for n in 0..23 { assert_eq!(track.from(n * sound.rate as u64 / 10), Some(blocks[n as usize])); }
        }
        // By its indexes, few reads and no chunk; it is whole when they or the lists' lengths say so.
        if dml.indexes && dml.lengths { assert!(movie.whole && reads <= 8 + 10 * 23usize.div_ceil(each) && taken < 9000 + 200 * 23usize.div_ceil(each), "{what}: {taken} bytes in {reads} reads"); }
        if !dml.indexes { assert_eq!(movie.whole, dml.idx1 && dml.lengths, "{what}"); }
        if each == 7 {
            // Cut anywhere, all that is there whole is played, and it is said not to be whole unless every frame is there.
            // Without the indexes a cut where a part ends is not seen.
            for len in (0..file.len()).step_by(131).chain([file.len() - 1]) {
                let there = pieces.iter().take_while(|piece| (piece.at + piece.len) as usize <= len).count();
                match open(&file[..len]).0 { Ok(read) => assert!((!read.whole || there == 23 || !dml.indexes && there % 7 == 0) && read.frames == pieces[..there], "{what}: cut at {len}: {} of {there}", read.frames.len()), Err(_) => assert_eq!(there, 0, "{what}: cut at {len}") }
            }
        }
    } } }
}

#[test]
#[ignore = "a file of ffmpeg's of over a gigabyte: MIND_FILE, and MIND_LIST, what ffprobe says of its packets"]
fn a_large_file_is_read_as_ffprobe_reads_it() {
    use std::os::unix::fs::FileExt;
    let file = std::fs::File::open(std::env::var("MIND_FILE").unwrap()).unwrap();
    let (mut reads, mut taken) = (0, 0);
    let movie = Movie::open(file.metadata().unwrap().len() as usize, &mut |at, buffer| { let got = file.read_at(buffer, at as u64).unwrap(); (reads, taken) = (reads + 1, taken + got); got }).unwrap();
    let list = std::fs::read_to_string(std::env::var("MIND_LIST").unwrap()).unwrap();
    let of = |kind: &str| list.lines().filter_map(|line| line.strip_prefix(kind)).map(|line| { let (len, at) = line.split_once(',').unwrap(); Piece { at: at.trim_end_matches(',').parse().unwrap(), len: len.parse().unwrap() } }).collect::<Vec<_>>();
    assert!(movie.whole);
    assert_eq!(movie.frames, of("video,"));
    assert_eq!(movie.sound.as_ref().unwrap().pieces, of("audio,"));
    println!("{} frames, {} pieces of sound, the last at {}, by {taken} bytes in {reads} reads", movie.frames.len(), movie.sound.unwrap().pieces.len(), movie.frames.last().unwrap().at);
}

#[test]
fn a_time_finds_its_frame() {
    let mut movie = open(&written(&frames(23), None, true)).0.unwrap();
    for (rate, scale) in [(10, 1), (30, 1), (30_000, 1001), (24_000, 1001), (15, 2), (1_000_000, 33_367), (1, 10)] {
        (movie.rate, movie.scale) = (rate, scale);
        for n in 0..23 {
            let time = movie.time(n);
            assert_eq!(movie.at(time), n, "{rate}/{scale}");
            assert_eq!(movie.at(movie.time(n + 1) - 1), n, "{rate}/{scale}");
        }
        assert_eq!((movie.at(movie.length()), movie.at(u64::MAX / 2)), (22, 22));
    }
}

#[test]
fn damaged_files_are_refused_or_read_in_part() {
    let mut seed = 0x1234_5678_9ABC_DEF1u64;
    let mut random = |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as usize % below };
    let mut files: Vec<Vec<u8>> = told().iter().map(|(file, _)| data(&file[0])).collect();
    for index in [true, false] { files.push(written(&frames(9), Some(avi::Sound { rate: 8000, channels: 2 }), index)); }
    for idx1 in [true, false] { files.push(in_parts(&frames(9), 4, Some(avi::Sound { rate: 8000, channels: 2 }), Dml { idx1, before: idx1, indexes: true, lengths: true }).0); }
    let (mut read, mut refused) = (0, 0);
    for file in &files {
        // The header and the index are what is read: that is where the damage goes.
        let index = file.windows(4).rposition(|word| word == b"idx1").unwrap_or(file.len() - 100);
        let indexes: Vec<usize> = (0..file.len() - 4).filter(|&at| [b"indx", b"ix00", b"ix01", b"AVIX", b"movi"].contains(&&file[at..at + 4].try_into().unwrap())).collect();
        for _ in 0..3000 {
            let mut bad = file.clone();
            for _ in 0..1 + random(4) {
                let at = if indexes.len() > 1 && random(2) == 0 { (indexes[random(indexes.len())] + random(60)).min(file.len() - 1) } else if random(2) == 0 { random(400) } else { index + random(file.len() - index) };
                if random(3) == 0 { let word = [0, 1, 0x7FFF_FFFF, u32::MAX, 0x8000_0000, file.len() as u32][random(6)]; if at + 4 <= bad.len() { bad[at..at + 4].copy_from_slice(&word.to_le_bytes()); } } else { bad[at] = random(256) as u8; }
            }
            if random(4) == 0 { bad.truncate(random(file.len())); }
            let Ok(movie) = open(&bad).0 else { refused += 1; continue };
            read += 1;
            let inside = |piece: &Piece| piece.at as usize + piece.len as usize <= bad.len();
            assert!(!movie.frames.is_empty() && movie.frames.iter().all(inside) && movie.width > 0 && movie.height > 0);
            assert!(movie.frames[movie.picture(movie.at(movie.length() / 2))].len > 0);
            if let Some(track) = &movie.sound {
                assert!(track.pieces.iter().all(inside));
                for _ in 0..8 { if let Some(piece) = track.from(random(track.samples() as usize + 2) as u64) { assert!(inside(&piece) && piece.len as usize >= track.block()); } }
            }
        }
    }
    assert!(read > 5000 && refused > 1000, "{read} read, {refused} refused");
    for (file, why) in [(&b""[..], "not an AVI file"), (b"RIFF\x04\0\0\0WAVE", "not an AVI file"), (b"RIFF\x04\0\0\0AVI ", "an AVI file with no video in it")] { assert_eq!(open(file).0, Err(why)); }
}

#[test]
fn an_index_that_is_told_is_checked() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as usize % below };
    let (mut taken, mut refused) = (0, 0);
    for sound in [None, Some(avi::Sound { rate: 8000, channels: 2 })] {
        let told = open(&written(&frames(5), sound, true)).0.unwrap().packed();
        for len in 0..told.len() { assert!(Movie::unpacked(&told[..len]).is_none()); }
        for _ in 0..20_000 {
            let mut bad = told.clone();
            for _ in 0..1 + random(3) { let at = random(bad.len() / 4) * 4; let word = [0, 1, 2, 24, 0x7FFF_FFFF, u32::MAX, 100_000, random(1 << 30) as u32][random(8)]; bad[at..at + 4].copy_from_slice(&word.to_le_bytes()); }
            let Some(movie) = Movie::unpacked(&bad) else { refused += 1; continue };
            taken += 1;
            assert!((1..=16_384).contains(&movie.width) && (1..=16_384).contains(&movie.height));
            assert!(movie.frames[movie.picture(movie.at(movie.length() / 2))].len > 0);
            if let Some(track) = &movie.sound { for _ in 0..8 { if let Some(piece) = track.from(random(track.samples().max(1) as usize) as u64) { assert!(piece.len as usize >= track.block() && piece.at.checked_add(piece.len).is_some()); } } }
        }
    }
    assert!(taken > 5000 && refused > 5000, "{taken} taken, {refused} refused");
}
