//! play's sources (268-APP-0255) on the host: WAV of each sample format read to the same 24-bit samples, chunks
//! skipped and a cut-short data chunk cut to whole frames, refusals named; FLAC read through mind::flac and MP3 through
//! mind::mp3 (268-APP-0256, its delay and padding trimmed), Ogg Vorbis through mind::vorbis (268-APP-0257, trimmed by its
//! granule positions) and Ogg Opus through mind::opus (268-APP-0258, its pre-skip dropped) to the samples the decoder
//! gives; more channels mixed to stereo without clipping; seeking in each. The player's own parts (268-APP-0259): the
//! order of its files with repeating and shuffling, the files a playlist names, and what a press on its screen asks for;
//! the last list and its place as kept and read back (268-APP-0260); and the sound of files that follow one another, made as
//! one (268-APP-0261), as loud as their tags ask (268-APP-0262). Apple Lossless through mind::alac (268-APP-0267). An Ogg file with a large cover in its comments (268-APP-0263).
extern crate alloc;

// source.rs and stream.rs name libmind as `mind`: here that is this crate, which holds the modules of libmind they use.
extern crate self as mind;

#[allow(dead_code)]
#[path = "../libmind/src/alac.rs"]
mod alac;
#[allow(dead_code)]
#[path = "../libmind/src/flac.rs"]
mod flac;
#[allow(dead_code)]
#[path = "../libmind/src/mp3.rs"]
mod mp3;
#[allow(dead_code)]
#[path = "../libmind/src/mp4.rs"]
mod mp4;
#[allow(dead_code)]
#[path = "../libmind/src/ogg.rs"]
mod ogg;
#[allow(dead_code)]
#[path = "../libmind/src/opus.rs"]
mod opus;
#[allow(dead_code)]
#[path = "../libmind/src/resample.rs"]
mod resample;
#[allow(dead_code)]
#[path = "../libmind/src/vorbis.rs"]
mod vorbis;
#[path = "../libmind/src/stretch.rs"]
#[allow(dead_code)]
mod stretch;

#[allow(dead_code)]
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[allow(dead_code)]
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[allow(dead_code)]
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[allow(dead_code)]
#[path = "../libmind/src/png.rs"]
mod png;
#[allow(dead_code)]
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
#[allow(dead_code)]
#[path = "../libmind/src/picture.rs"]
mod picture;

#[path = "../play/src/buttons.rs"]
mod buttons;
#[path = "../play/src/keep.rs"]
mod keep;
#[path = "../play/src/layout.rs"]
mod layout;
#[path = "../play/src/level.rs"]
mod level;
#[path = "../play/src/queue.rs"]
mod queue;
#[path = "../play/src/source.rs"]
mod source;
#[path = "../play/src/stream.rs"]
mod stream;

use picture::{block, Picture};
use buttons::{lines, place, Press};
use keep::{Call, Keep, PART};
use layout::{Act, Layout, CLOSE, LISTS, NAMING, NOTHING, PLAYING};
use level::{Level, Levels};
use queue::{is_playlist, is_sound, kept_as, place_read, place_text, playlist, Kept, Queue, Repeat, PLAYLIST_FILES};
use source::{clock, float24, stereo, Refusal, Source, LIMIT};
use stream::Stream;

fn wav(tag: u16, channels: u16, rate: u32, bits: u16, data: &[u8], extensible: bool, extra: &[u8]) -> Vec<u8> {
    let align = channels * bits / 8;
    let mut fmt = Vec::new();
    fmt.extend_from_slice(&(if extensible { 0xFFFE } else { tag }).to_le_bytes());
    fmt.extend_from_slice(&channels.to_le_bytes());
    fmt.extend_from_slice(&rate.to_le_bytes());
    fmt.extend_from_slice(&(rate * align as u32).to_le_bytes());
    fmt.extend_from_slice(&align.to_le_bytes());
    fmt.extend_from_slice(&bits.to_le_bytes());
    if extensible {
        fmt.extend_from_slice(&22u16.to_le_bytes());
        fmt.extend_from_slice(&bits.to_le_bytes());
        fmt.extend_from_slice(&3u32.to_le_bytes());
        fmt.extend_from_slice(&tag.to_le_bytes());
        fmt.extend_from_slice(&[0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
    }
    let mut body = b"WAVE".to_vec();
    body.extend_from_slice(b"fmt ");
    body.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
    body.extend_from_slice(&fmt);
    body.extend_from_slice(extra);
    body.extend_from_slice(b"data");
    body.extend_from_slice(&(data.len() as u32).to_le_bytes());
    body.extend_from_slice(data);
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&(body.len() as u32).to_le_bytes());
    file.extend_from_slice(&body);
    file
}

fn read_all(source: &mut Source) -> Vec<i32> {
    let (mut all, mut chunk) = (Vec::new(), vec![0; 2 * 37]);
    loop { let n = source.read(&mut chunk); if n == 0 { break; } all.extend_from_slice(&chunk[..n * 2]); }
    all
}

// The same stereo frames in each format: 24-bit values with their low bits clear where the format holds fewer.
const FRAMES: &[(i32, i32)] = &[(0, 0), (LIMIT & !0xFFFF, -(LIMIT & !0xFFFF) - 0x10000), (0x120000, -0x340000), (-0x800000, 0x7F0000)];

fn encode(bits: u16, float: bool) -> Vec<u8> {
    let mut data = Vec::new();
    for &(l, r) in FRAMES {
        for s in [l, r] {
            match (bits, float) {
                (8, _) => data.push(((s >> 16) + 128) as u8),
                (16, _) => data.extend_from_slice(&((s >> 8) as i16).to_le_bytes()),
                (24, _) => data.extend_from_slice(&s.to_le_bytes()[..3]),
                (_, false) => data.extend_from_slice(&(s << 8).to_le_bytes()),
                (_, true) => data.extend_from_slice(&((s as f32) / 8_388_608.0).to_le_bytes()),
            }
        }
    }
    data
}

#[test]
fn each_wav_format_gives_the_same_samples() {
    let expected: Vec<i32> = FRAMES.iter().flat_map(|&(l, r)| [l, r]).collect();
    for (tag, bits, float) in [(1, 8, false), (1, 16, false), (1, 24, false), (1, 32, false), (3, 32, true)] {
        for extensible in [false, true] {
            let file = wav(tag, 2, 44_100, bits, &encode(bits, float), extensible, b"LIST\x04\x00\x00\x00abcd");
            let mut source = Source::open(&file, 1 << 20).unwrap();
            assert_eq!((source.kind(), source.rate(), source.channels(), source.bits(), source.float(), source.frames()), ("WAV", 44_100, 2, bits as u32, float, 4));
            let got = read_all(&mut source);
            assert_eq!(got, expected, "tag {tag} bits {bits} extensible {extensible}");
        }
    }
}

#[test]
fn floating_point_is_read_in_integers() {
    // 1.0 is one step past 24-bit full scale and is held at it; -1.0 is the lowest sample.
    let cases = [(0.0f32, 0), (-0.0, 0), (1.0, LIMIT), (-1.0, -LIMIT - 1), (0.5, 0x400000), (-0.25, -0x200000), (2.5, LIMIT), (-3e9, -LIMIT - 1), (1e-30, 0), (0.6e-7, 1), (0.5e-7, 0), (f32::INFINITY, LIMIT), (f32::NEG_INFINITY, -LIMIT - 1), (f32::NAN, 0)];
    for (value, want) in cases {
        assert_eq!(float24(value.to_bits()), want, "{value}");
    }
    for i in 0..10_000 {
        let value = (i as f32 * 0.000_199_7) - 1.0;
        assert!((float24(value.to_bits()) as f64 - (value as f64 * 8_388_608.0)).abs() <= 1.0, "{value}");
    }
}

#[test]
fn mono_and_cut_short_data() {
    let samples: Vec<u8> = [100i16, -200, 300].iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut file = wav(1, 1, 8_000, 16, &samples, false, b"");
    // A data size past the file (a WAV written as it was streamed) and an odd byte at the end.
    let at = file.len() - samples.len() - 4;
    file[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    file.push(7);
    let mut source = Source::open(&file, 1 << 20).unwrap();
    assert_eq!(source.frames(), 3);
    assert_eq!(read_all(&mut source), vec![100 << 8, 100 << 8, -200 << 8, -200 << 8, 300 << 8, 300 << 8]);
    assert_eq!(source.seek(1), 1);
    assert_eq!(read_all(&mut source), vec![-200 << 8, -200 << 8, 300 << 8, 300 << 8]);
    assert_eq!(source.seek(99), 3);
    assert!(read_all(&mut source).is_empty());
}

#[test]
fn refusals_are_named() {
    let refused = |bytes: &[u8]| Source::open(bytes, 1 << 20).err().unwrap();
    assert_eq!(refused(b"ID4 nothing"), Refusal::Format);
    assert_eq!(refused(b"OggS\0\0\0\0"), Refusal::Vorbis(mind::vorbis::Error::NotOgg));
    let mut family = std::fs::read("tests/data/opus/celt48s.opus").unwrap();
    let page = mind::ogg::page(&family, 0).unwrap();
    let (body, end) = (27 + page.lacing.len(), page.end());
    family[body + 18] = 2;
    family[22..26].fill(0);
    let crc = mind::ogg::crc32(0, &family[..end]);
    family[22..26].copy_from_slice(&crc.to_le_bytes());
    assert_eq!(refused(&family), Refusal::Opus(mind::opus::ogg::Error::Mapping));
    assert_eq!(refused(&std::fs::read("tests/data/vorbis/ogg_flac.oga").unwrap()), Refusal::Vorbis(mind::vorbis::Error::Codec));
    assert_eq!(refused(&wav(0x55, 2, 44_100, 16, &[0; 16], false, b"")).describe(), "its samples are compressed");
    assert_eq!(refused(&wav(1, 2, 44_100, 12, &[0; 16], false, b"")).describe(), "its sample width is not one play reads");
    assert_eq!(refused(&wav(3, 2, 44_100, 64, &[0; 32], false, b"")).describe(), "its sample width is not one play reads");
    assert_eq!(refused(&wav(1, 9, 44_100, 16, &[0; 36], false, b"")).describe(), "its format chunk is inconsistent");
    assert_eq!(refused(&wav(1, 2, 400, 16, &[0; 16], false, b"")).describe(), "its format chunk is inconsistent");
    let mut no_data = wav(1, 2, 44_100, 16, &[], false, b"");
    no_data.truncate(no_data.len() - 8);
    assert_eq!(refused(&no_data).describe(), "it has no data");
    assert_eq!(refused(b"RIFF\x04\0\0\0WAVE").describe(), "it has no format chunk");
    assert!(matches!(refused(b"fLaC\0\0\0\0"), Refusal::Flac(_)));
    assert_eq!(refused(&std::fs::read("tests/data/mp3/layer2.mp2").unwrap()), Refusal::Mp3(mind::mp3::Error::Layer));
    assert_eq!(refused(&std::fs::read("tests/data/mp3/layer2.mp2").unwrap()).describe(), "an MPEG audio layer other than III");
    // Every cut of a good file is refused or read short, never a panic.
    let file = wav(1, 6, 48_000, 24, &[1; 6 * 3 * 50], true, b"junk\x05\0\0\0abcde\0");
    for end in 0..file.len() {
        if let Ok(mut source) = Source::open(&file[..end], 1 << 20) { let _ = read_all(&mut source); }
    }
}

#[test]
fn flac_reads_what_the_decoder_gives() {
    for (name, channels, bits) in [("stereo16_mid_side", 2, 16), ("mono16_fixed", 1, 16), ("stereo24_96k_lpc32", 2, 24), ("stereo32", 2, 32), ("six16", 6, 16)] {
        let bytes = std::fs::read(format!("tests/data/flac/{name}.flac")).unwrap();
        let mut decoder = mind::flac::Decoder::new(&bytes, 1 << 20).unwrap();
        let mut want = Vec::new();
        while let Some(block) = decoder.next_frame() {
            for i in 0..block.samples {
                let frame: Vec<i32> = (0..channels).map(|c| { let v = decoder.samples(c)[i]; if bits >= 24 { v >> (bits - 24) } else { v << (24 - bits) } }).collect();
                let (l, r) = stereo(&frame);
                want.extend_from_slice(&[l, r]);
            }
        }
        let mut source = Source::open(&bytes, 1 << 20).unwrap();
        assert_eq!((source.kind(), source.channels(), source.bits()), ("FLAC", channels, bits as u32));
        assert_eq!(source.frames() as usize * 2, want.len(), "{name}");
        assert_eq!(read_all(&mut source), want, "{name}");
        assert_eq!(source.skipped(), 0);
        // A seek lands on its frame, wherever that is in a block.
        let target = source.frames() / 3 + 17;
        assert_eq!(source.seek(target), target);
        let mut after = vec![0; 2 * 300];
        let n = source.read(&mut after);
        assert_eq!(after[..n * 2], want[target as usize * 2..target as usize * 2 + n * 2], "{name}");
        assert_eq!(source.seek(source.frames() + 5), source.frames());
        assert_eq!(source.read(&mut after), 0);
    }
    let bytes = std::fs::read("tests/data/flac/tagged.flac").unwrap();
    let source = Source::open(&bytes, 1 << 20).unwrap();
    assert_eq!((source.tag("TITLE").as_deref(), source.tag("artist").as_deref(), source.tag("ALBUM")), (Some("Тон 440"), Some("MIND Core"), None));
    // An ID3v2 tag before a FLAC stream: still FLAC.
    let mut tagged = b"ID3\x04\x00\x00\x00\x00\x00\x10".to_vec();
    tagged.extend_from_slice(&[0; 16]);
    tagged.extend_from_slice(&bytes);
    assert_eq!(Source::open(&tagged, 1 << 20).unwrap().kind(), "FLAC");
}

#[test]
fn mp3_reads_what_the_decoder_gives_without_delay_or_padding() {
    for (name, channels, detail) in [("m1_44k_joint_128", 2, "MPEG-1 Layer III 128 kbit/s"), ("m2_24k_mono_vbr", 1, "MPEG-2 Layer III VBR 49 kbit/s"),
                                     ("m25_8k_mono_16", 1, "MPEG-2.5 Layer III 16 kbit/s")] {
        let bytes = std::fs::read(format!("tests/data/mp3/{name}.mp3")).unwrap();
        let mut decoder = mind::mp3::Decoder::new(&bytes, 1 << 20).unwrap();
        let (skip, total) = (decoder.info().skip as usize, decoder.info().total as usize);
        let mut all = Vec::new();
        while let Some(block) = decoder.next_frame() {
            for i in 0..block.samples {
                let frame: Vec<i32> = (0..channels).map(|c| decoder.samples(c)[i]).collect();
                all.push(stereo(&frame));
            }
        }
        let want: Vec<i32> = all[skip..skip + total].iter().flat_map(|&(l, r)| [l, r]).collect();
        let mut source = Source::open(&bytes, 1 << 20).unwrap();
        assert_eq!((source.kind(), source.channels(), source.frames() as usize), ("MP3", channels, total), "{name}");
        assert_eq!(source.detail(), detail);
        assert_eq!(read_all(&mut source), want, "{name}");
        assert_eq!(source.skipped(), 0);
        for target in [0, 1, total as u64 / 3 + 17, total as u64 - 5] {
            assert_eq!(source.seek(target), target);
            let mut after = vec![0; 2 * 300];
            let n = source.read(&mut after);
            assert_eq!(n, 300.min(total - target as usize));
            assert_eq!(after[..n * 2], want[target as usize * 2..target as usize * 2 + n * 2], "{name} at {target}");
        }
        assert_eq!(source.seek(total as u64 + 5), total as u64);
        assert_eq!(source.read(&mut vec![0; 64]), 0);
    }
    let bytes = std::fs::read("tests/data/mp3/tagged_v23.mp3").unwrap();
    let source = Source::open(&bytes, 1 << 20).unwrap();
    assert_eq!((source.tag("TITLE").as_deref(), source.tag("ALBUM").as_deref()), (Some("Тон 440"), Some("Album one")));
}

#[test]
fn vorbis_reads_what_the_decoder_gives_within_its_granule_positions() {
    let v44 = std::fs::read("tests/data/vorbis/v44s_q3.ogg").unwrap();
    // The same stream with its pages' positions 300 smaller: its first 300 samples are before the start (268-APP-0257).
    let mut earlier = v44.clone();
    let mut at = 0;
    while let Some(page) = mind::ogg::find(&v44, at) {
        let (start, end) = (page.at, page.end());
        if page.granule > 0 {
            earlier[start + 6..start + 14].copy_from_slice(&(page.granule - 300).to_le_bytes());
            earlier[start + 22..start + 26].fill(0);
            let crc = mind::ogg::crc32(0, &earlier[start..end]);
            earlier[start + 22..start + 26].copy_from_slice(&crc.to_le_bytes());
        }
        at = end;
    }
    let files = [(v44.clone(), 2, "Vorbis 112 kbit/s", 0), (earlier, 2, "Vorbis 112 kbit/s", 300),
                 (std::fs::read("tests/data/vorbis/v48_51_q4.ogg").unwrap(), 6, "Vorbis 324 kbit/s", 0),
                 (std::fs::read("tests/data/vorbis/v8m_q0.ogg").unwrap(), 1, "Vorbis 14 kbit/s", 0)];
    for (bytes, channels, detail, skipped) in files {
        let mut decoder = mind::vorbis::Decoder::new(&bytes, 4 << 20).unwrap();
        let (skip, total) = (decoder.info().skip as usize, decoder.info().total as usize);
        assert_eq!(skip, skipped);
        let mut all = Vec::new();
        while let Some(block) = decoder.next_block() {
            for i in 0..block.samples {
                let frame: Vec<i32> = (0..channels).map(|c| decoder.samples(c)[i]).collect();
                all.push(stereo(&frame));
            }
        }
        let want: Vec<i32> = all[skip..skip + total].iter().flat_map(|&(l, r)| [l, r]).collect();
        let mut source = Source::open(&bytes, 4 << 20).unwrap();
        assert_eq!((source.kind(), source.channels(), source.bits(), source.frames() as usize), ("OGG", channels, 24, total), "{detail}");
        assert_eq!(source.detail(), detail);
        assert_eq!(read_all(&mut source), want, "{detail}");
        assert_eq!(source.skipped(), 0);
        for target in [0, 1, total as u64 / 3 + 17, total as u64 - 5] {
            assert_eq!(source.seek(target), target);
            let mut after = vec![0; 2 * 300];
            let n = source.read(&mut after);
            assert_eq!(n, 300.min(total - target as usize));
            assert_eq!(after[..n * 2], want[target as usize * 2..target as usize * 2 + n * 2], "{detail} at {target}");
        }
        assert_eq!(source.seek(total as u64 + 5), total as u64);
        assert_eq!(source.read(&mut vec![0; 64]), 0);
    }
    let bytes = std::fs::read("tests/data/vorbis/tagged.ogg").unwrap();
    let source = Source::open(&bytes, 1 << 20).unwrap();
    assert_eq!((source.tag("TITLE").as_deref(), source.tag("ALBUM").as_deref()), (Some("Тон 440"), Some("Album one")));
    // Its decoder's memory is the quota's: just under it, the file is refused.
    let memory = mind::vorbis::Decoder::new(&bytes, 1 << 20).unwrap().info().memory;
    assert_eq!(Source::open(&bytes, memory - 1).err(), Some(Refusal::Vorbis(mind::vorbis::Error::TooLarge)));
}

#[test]
fn apple_lossless_reads_what_the_decoder_gives() {
    for (name, channels, bits) in [("stereo16", 2, 16), ("mono16", 1, 16), ("stereo20", 2, 20), ("stereo24_96k", 2, 24), ("stereo32", 2, 32), ("six", 6, 16)] {
        let bytes = std::fs::read(format!("tests/data/alac/{name}.m4a")).unwrap();
        let mut decoder = mind::alac::Decoder::new(&bytes, 1 << 20).unwrap();
        let mut want = Vec::new();
        while let Some(block) = decoder.next_block() {
            for i in 0..block.samples {
                let frame: Vec<i32> = (0..channels).map(|c| { let v = decoder.samples(c)[i]; if bits >= 24 { v >> (bits - 24) } else { v << (24 - bits) } }).collect();
                let (l, r) = stereo(&frame);
                want.extend_from_slice(&[l, r]);
            }
        }
        let mut source = Source::open(&bytes, 1 << 20).unwrap();
        assert_eq!((source.kind(), source.channels(), source.detail()), ("ALAC", channels, format!("{bits} bits")));
        assert_eq!(source.frames() as usize * 2, want.len(), "{name}");
        assert_eq!(read_all(&mut source), want, "{name}");
        let target = source.frames() / 3 + 17;
        assert_eq!((source.seek(target), source.skipped()), (target, 0));
        assert!(read_all(&mut source) == want[target as usize * 2..], "{name}");
        assert_eq!((source.seek(u64::MAX), source.read(&mut [0; 8])), (source.frames(), 0));
    }
    // Four channels are left, right, centre and back centre: the last two go to both sides alike.
    let bytes = std::fs::read("tests/data/alac/four.m4a").unwrap();
    let mut decoder = mind::alac::Decoder::new(&bytes, 1 << 20).unwrap();
    decoder.next_block().unwrap();
    let mut out = [0; 2 * 1000];
    assert_eq!(Source::open(&bytes, 1 << 20).unwrap().read(&mut out), 1000);
    for (i, side) in out.chunks(2).enumerate() {
        let [l, r, c, b] = [0, 1, 2, 3].map(|channel| (decoder.samples(channel)[i] << 8) as f64);
        for (got, own) in [(side[0], l), (side[1], r)] { assert!((got as f64 - (own + 0.7071 * c + 0.5 * b) / 2.2071).abs() < 300.0, "{i}: {got}"); }
    }
    // Tags, the cover and a level; AAC in the same file is refused by name.
    let bytes = std::fs::read("tests/data/alac/mono16_tagged.m4a").unwrap();
    let source = Source::open(&bytes, 1 << 20).unwrap();
    assert_eq!((source.link_tags(0).as_str(), source.level(Levels::Track, 0).text().as_str()), ("Тон 440 — MIND Core — Проба", "-6.0 dB"));
    assert_eq!(source.picture().unwrap(), std::fs::read("tests/data/images/eighth420.jpg").unwrap());
    let mut aac = bytes.clone();
    let entry = aac.windows(4).position(|w| w == b"stsd").unwrap() + 16;
    aac[entry..entry + 4].copy_from_slice(b"mp4a");
    let refusal = Source::open(&aac, 1 << 20).err().unwrap();
    assert_eq!((refusal, refusal.describe()), (Refusal::Mp4(mind::alac::Error::Aac), "an MP4 file with AAC sound, which is not read (only Apple Lossless is)"));
}

#[test]
fn opus_reads_what_the_decoder_gives_after_its_pre_skip() {
    let files = [("tests/data/vorbis/opus.opus", 1), ("tests/data/opus/celt48s.opus", 2), ("tests/data/opus/silk8m.opus", 1),
                 ("tests/data/opus/surround51.opus", 6), ("tests/data/opus/play_tone.opus", 2)];
    for (path, channels) in files {
        let bytes = std::fs::read(path).unwrap();
        let mut decoder = mind::opus::ogg::Decoder::new(&bytes, 4 << 20).unwrap();
        let (skip, total) = (decoder.info().skip as usize, decoder.info().total as usize);
        let mut all = Vec::new();
        while let Some(block) = decoder.next_block() {
            for i in 0..block.samples {
                let frame: Vec<i32> = (0..channels).map(|c| decoder.sample(i, c)).collect();
                all.push(stereo(&frame));
            }
        }
        let want: Vec<i32> = all[skip..skip + total].iter().flat_map(|&(l, r)| [l, r]).collect();
        let mut source = Source::open(&bytes, 4 << 20).unwrap();
        assert_eq!((source.kind(), source.rate(), source.channels(), source.bits(), source.frames() as usize), ("OGG", 48_000, channels, 24, total), "{path}");
        assert_eq!(source.detail(), alloc::format!("Opus {} kbit/s", decoder.info().kbps), "{path}");
        assert_eq!(read_all(&mut source), want, "{path}");
        assert_eq!(source.skipped(), 0);
        // A seek decodes afresh from 80 ms or more before its target, as the decoder's own seek does.
        for target in [0, 1, total as u64 / 3 + 17, total as u64 - 5] {
            assert_eq!(source.seek(target), target);
            let mut after = vec![0; 2 * 300];
            let n = source.read(&mut after);
            assert_eq!(n, 300.min(total - target as usize));
            let block = decoder.seek(skip as u64 + target).unwrap();
            let first = (skip as u64 + target - block.first) as usize;
            for i in 0..n.min(block.samples - first) {
                let frame: Vec<i32> = (0..channels).map(|c| decoder.sample(first + i, c)).collect();
                let (l, r) = stereo(&frame);
                assert_eq!((after[i * 2], after[i * 2 + 1]), (l, r), "{path} at {target}");
            }
        }
        assert_eq!(source.seek(total as u64 + 5), total as u64);
        assert_eq!(source.read(&mut vec![0; 64]), 0);
    }
    let bytes = std::fs::read("tests/data/opus/tagged.opus").unwrap();
    let source = Source::open(&bytes, 1 << 20).unwrap();
    assert_eq!((source.tag("TITLE").as_deref(), source.tag("ARTIST").as_deref()), (Some("Тон 440"), Some("MIND Core")));
    let memory = mind::opus::ogg::Decoder::new(&bytes, 1 << 20).unwrap().info().memory;
    assert_eq!(Source::open(&bytes, memory - 1).err(), Some(Refusal::Opus(mind::opus::ogg::Error::TooLarge)));
}

#[test]
fn a_clock_in_minutes_and_seconds() {
    assert_eq!(clock(0, 44_100), (0, 0));
    assert_eq!(clock(44_100 * 61 + 44_099, 44_100), (1, 1));
    assert_eq!(clock(48_000 * 3600, 48_000), (60, 0));
}

#[test]
fn channels_mix_to_stereo_without_clipping() {
    assert_eq!(stereo(&[5]), (5, 5));
    assert_eq!(stereo(&[5, -7]), (5, -7));
    for n in 3..=8 {
        // Every channel at full scale stays at full scale; one channel alone lands on its side or both.
        let full = vec![LIMIT; n];
        assert_eq!(stereo(&full), (LIMIT, LIMIT), "{n} channels");
        let low = vec![-LIMIT - 1; n];
        assert_eq!(stereo(&low), (-LIMIT - 1, -LIMIT - 1), "{n} channels");
        let (l, r) = stereo(&[0x100000, 0, 0, 0, 0, 0, 0, 0][..n]);
        assert!(l > 0 && r == 0, "{n} channels: front left to the left only");
        let (l, r) = stereo(&[0, 0x100000, 0, 0, 0, 0, 0, 0][..n]);
        assert!(l == 0 && r > 0, "{n} channels: front right to the right only");
        if n >= 5 {
            // The centre to both sides alike; the LFE nowhere (it is the fourth of six and more).
            let (l, r) = stereo(&[0, 0, 0x100000, 0, 0, 0, 0, 0][..n]);
            assert!(l == r && l > 0, "{n} channels: centre");
        }
        if n >= 6 { assert_eq!(stereo(&[0, 0, 0, LIMIT, 0, 0, 0, 0][..n]), (0, 0), "{n} channels: LFE"); }
    }
}

#[test]
fn a_list_plays_once_unless_it_repeats() {
    let mut q = Queue::new(3);
    assert_eq!((q.current(), q.ended(), q.ended(), q.ended()), (Some(0), Some(1), Some(2), None));
    let mut q = Queue::new(3);
    assert_eq!((q.previous(), q.next(), q.previous()), (Some(0), Some(1), Some(0)), "nothing before the first file");
    q.turn_repeat();
    assert_eq!(q.repeat, Repeat::All);
    assert_eq!((q.previous(), q.ended(), q.next()), (Some(2), Some(0), Some(1)));
    q.turn_repeat();
    assert_eq!(q.repeat, Repeat::One);
    assert_eq!((q.ended(), q.ended(), q.next(), q.next()), (Some(1), Some(1), Some(2), Some(0)), "N leaves the file that repeats");
    q.turn_repeat();
    assert_eq!(q.repeat, Repeat::Off);
    assert_eq!((q.choose(2), q.choose(3), q.current(), q.ended()), (Some(2), None, Some(2), None));
    assert_eq!((Queue::new(0).current(), Queue::new(0).next()), (None, None));
}

#[test]
fn a_list_of_refused_files_ends_though_it_repeats() {
    for repeat in 0..3 {
        let mut q = Queue::new(4);
        for _ in 0..repeat { q.turn_repeat(); }
        assert_eq!((q.refused(), q.refused(), q.refused(), q.refused()), (Some(1), Some(2), Some(3), None));
    }
    // One of them plays: the list goes round it, and a file that repeats alone is left when it is refused.
    let mut q = Queue::new(3);
    q.turn_repeat();
    for _ in 0..5 { assert_eq!((q.ended(), q.refused(), q.refused()), (Some(1), Some(2), Some(0))); }
    for _ in 0..5 { assert_eq!((q.next(), q.refused(), q.refused()), (Some(1), Some(2), Some(0))); }
    q.turn_repeat();
    assert_eq!((q.choose(1), q.refused()), (Some(1), Some(2)));
    let mut q = Queue::new(1);
    q.turn_repeat();
    assert_eq!(q.refused(), None);
}

#[test]
fn shuffling_plays_every_file_once_and_undoes() {
    let mut firsts = std::collections::HashSet::new();
    for seed in 0..200u64 {
        let mut q = Queue::new(8);
        q.choose(3);
        q.turn_shuffle(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        assert!(q.shuffled() && q.current() == Some(3), "the file playing goes on");
        let mut order = vec![3];
        while let Some(i) = q.ended() { order.push(i); }
        firsts.insert(order[1]);
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(sorted, (0..8).collect::<Vec<_>>(), "{:?}", order);
        // In order again from the file playing.
        q.choose(5);
        q.turn_shuffle(0);
        assert_eq!((q.shuffled(), q.current(), q.ended(), q.ended(), q.ended()), (false, Some(5), Some(6), Some(7), None));
    }
    assert_eq!(firsts.len(), 7, "each of the others comes second for some seed");
    for files in 0..3 { Queue::new(files).turn_shuffle(1); }
}

#[test]
fn a_playlist_names_files_from_its_own_directory() {
    let text = "\u{feff}#EXTM3U\r\n#EXTINF:3,A title\r\na.flac\r\n\r\n  sub/Моя песня.mp3  \r\n./b.wav\n..\\other\\c.ogg\n/top.opus\nram:d.wav\nhttp://radio.example/x.mp3\nmore.m3u8\n../../../up.wav\n";
    let (files, skipped) = playlist("data/music/list.m3u8", text.as_bytes());
    assert_eq!(files, ["data/music/a.flac", "data/music/sub/Моя песня.mp3", "data/music/b.wav", "data/other/c.ogg", "/top.opus", "ram:d.wav"]);
    assert_eq!(skipped, 3, "a stream, a playlist and a way out above the volume");
    let from = |path: &str, name: &str| playlist(path, name.as_bytes()).0;
    assert_eq!(from("list.m3u", "a.wav"), ["a.wav"]);
    assert_eq!(from("/list.m3u", "x/a.wav"), ["/x/a.wav"]);
    assert_eq!(from("ram:list.m3u", "a.wav"), ["ram:a.wav"]);
    assert_eq!(from("ram:/m/list.m3u", "../a.wav"), ["ram:/a.wav"]);
    assert_eq!(from("ram:m/list.m3u", "/a.wav"), ["ram:/a.wav"]);
    assert_eq!(playlist("list.m3u", b"caf\xE9.mp3\n..\n.\nok.mp3"), (vec!["ok.mp3".to_string()], 3), "Latin-1 and no file at all");
    assert_eq!(playlist("list.m3u", b""), (vec![], 0));
    let many = "a.wav\n".repeat(PLAYLIST_FILES + 7);
    let (files, skipped) = playlist("list.m3u", many.as_bytes());
    assert_eq!((files.len(), skipped), (PLAYLIST_FILES, 7));
    assert!(is_sound("A.FLAC") && is_sound("ж.opus") && is_sound("x.M4A") && !is_sound("film.mp4") && !is_sound(".wav") && !is_sound("a.m3u8") && !is_sound("wav"));
    assert!(is_playlist("x/B.M3U") && is_playlist("ж.m3u8") && !is_playlist("ж") && !is_playlist("m3u"));
}

#[test]
fn a_press_asks_once_and_the_next_one_again() {
    let mut button = Press::default();
    let seen: Vec<bool> = [false, true, true, false, false, true, false, true].into_iter().map(|down| button.down(down)).collect();
    assert_eq!(seen, [false, true, false, false, false, true, false, true]);
}

#[test]
fn a_press_does_what_is_drawn_there() {
    let cell = |text: &str| text.chars().count();
    // Every button is whole on the screen at any width it fits, in as many lines as that takes, and none lie on another.
    for buttons in [PLAYING, NAMING, LISTS, NOTHING, CLOSE] { for cols in 22..130 {
        let mut last = (0, 0);
        for (x, line, text, _) in place(buttons, cols) {
            assert!(x + cell(text) <= cols && (line, x) > last, "{} columns: {}", cols, text);
            last = (line, x + cell(text));
        }
        assert_eq!((place(buttons, cols).count(), last.0 + 1), (buttons.len(), lines(buttons, cols)));
    } }
    assert_eq!((lines(PLAYING, 160), lines(PLAYING, 78), lines(LISTS, 40)), (1, 2, 1));
    // 100 files, the 50th playing, "> 0:07 " and " 3:00" beside the bar; the buttons in rows 24 and 25.
    let l = Layout::new(80, 26, PLAYING, 7, 5, 100, 50, None, None);
    assert_eq!(l.frame, 24);
    for (x, line, text, act) in place(PLAYING, 80) {
        assert_eq!((l.at(x, 24 + line), l.at(x + cell(text) - 1, 24 + line)), (Some(act), Some(act)));
        assert_eq!(l.at(x + cell(text), 24 + line), None, "between two buttons");
    }
    assert_eq!((l.bar, l.bar_width, l.line), (9, 64, 5));
    assert_eq!((l.at(2, 5), l.at(8, 5)), (Some(Act::Pause), Some(Act::Pause)));
    assert_eq!((l.at(9, 5), l.at(72, 5), l.at(73, 5)), (Some(Act::Seek { cell: 0, of: 64 }), Some(Act::Seek { cell: 63, of: 64 }), None));
    // The list: rows 7 to 22, the file playing in the middle; the frame and the lines above ask for nothing.
    assert_eq!((l.top, l.room, l.first), (7, 16, 42));
    assert_eq!((l.at(2, 7), l.at(77, 22)), (Some(Act::Row(42)), Some(Act::Row(57))));
    for (x, y) in [(2, 6), (2, 23), (0, 7), (78, 7), (2, 1), (2, 0), (200, 7), (2, 200), (2, 26)] { assert_eq!(l.at(x, y), None, "{} {}", x, y); }
    // The wheel moves the list and stops at its ends.
    assert_eq!((l.scrolled(1), l.scrolled(-1), l.scrolled(-100), l.scrolled(100)), (45, 39, 0, 84));
    assert_eq!(Layout::new(80, 26, PLAYING, 7, 5, 100, 50, Some(84), None).at(2, 22), Some(Act::Row(99)));
    let short = Layout::new(80, 26, LISTS, 7, 5, 3, 2, None, None);
    assert_eq!((short.at(2, 9), short.at(2, 10), short.scrolled(5)), (Some(Act::Row(2)), None, 0));
    // A cover (268-APP-0264): beside the rest where 40 cells are left, else between the bar and the list; none where it would be small.
    let square = |cols, rows| picture::fit((600, 600), cols, rows);
    let shown = |cols, rows| Layout::new(cols, rows, PLAYING, 7, 5, 100, 50, None, Some(&square));
    let l = shown(80, 26);
    assert_eq!((l.cover, l.width, l.bar_width, l.top, l.room), (Some((44, 1, 34, 17)), 40, 28, 7, 16));
    assert_eq!((l.at(41, 7), l.at(42, 7), l.at(44, 5), l.at(77, 22)), (Some(Act::Row(l.first)), None, None, None));
    assert_eq!(shown(240, 67).cover, Some((190, 1, 48, 24)));
    let l = shown(45, 50);
    assert_eq!((l.cover, l.width, l.top, l.at(2, 7), l.at(2, 28)), (Some((2, 7, 40, 20)), 41, 28, None, Some(Act::Row(l.first))));
    assert_eq!((shown(45, 24).cover, shown(45, 22).cover, shown(50, 20).cover, shown(20, 8).cover), (Some((2, 7, 12, 6)), None, None, None));
    // No size breaks it, and what it answers is a row there is or a cell of the bar.
    for buttons in [PLAYING, NAMING, LISTS] { for cols in 0..90 { for rows in 0..30 { for count in [0, 1, 40] {
      for size in [(0, 0), (600, 600), (600, 200), (30, 4000)] {
        let fit = |cols, rows| picture::fit(size, cols, rows);
        let l = Layout::new(cols, rows, buttons, 7, 5, count, count / 2, None, Some(&fit));
        if let Some((x, y, w, h)) = l.cover {
            assert!(w > 0 && h >= 6 && x >= 2 && x + w <= cols - 2 && y >= 1 && y + h < l.frame, "{cols} {rows} {size:?}");
            assert!(x >= l.x + l.width || y > l.line && y + h <= l.top && l.room >= 5, "{cols} {rows} {size:?}: the rest is clear of it");
        }
        for x in 0..cols + 2 { for y in 0..rows + 2 { match l.at(x, y) {
            Some(Act::Row(i)) => assert!(i < count),
            Some(Act::Seek { cell, of }) => assert!(cell < of),
            _ => {}
        } } }
      }
    } } } }
}

#[test]
fn a_kept_list_goes_on_as_it_was() {
    let files: Vec<String> = ["a.wav", "/top.opus", "ram:m/Моя песня.mp3", "#1 hit.flac", "x/b.ogg"].map(String::from).to_vec();
    let mut q = Queue::new(files.len());
    let kept = Kept::new(&files, &q);
    assert_eq!(kept.text(), "#EXTM3U\na.wav\n/top.opus\nram:m/Моя песня.mp3\n./#1 hit.flac\nx/b.ogg\n");
    assert_eq!(Kept::read(kept.text().as_bytes()), Some(kept));
    // Shuffled and repeating: the same files come after the one it stopped at, and undoing the shuffle still works.
    q.choose(2);
    q.turn_repeat();
    q.turn_shuffle(77);
    q.next();
    let kept = Kept::new(&files, &q);
    let read = Kept::read(kept.text().as_bytes()).unwrap();
    assert_eq!(read, kept);
    let mut again = Queue::kept(&read, q.current().unwrap());
    assert_eq!((again.repeat, again.shuffled(), again.current(), again.first()), (Repeat::All, true, q.current(), Some(2)));
    for _ in 0..7 { assert_eq!(again.next(), q.next()); }
    again.turn_shuffle(0);
    assert!(!again.shuffled());
    q.turn_repeat();
    assert_eq!(Kept::read(Kept::new(&files, &q).text().as_bytes()).unwrap().repeat, Repeat::One);
    // It is a playlist any player reads.
    assert_eq!(playlist("", kept.text().as_bytes()), (files.clone(), 0));
    // What was changed by hand or cut short plays from what is left of it, in its own order.
    for order in ["0,1,2,3", "0,1,2,3,3", "0,1,2,3,9", "0,,2,3,4", "x", ""] {
        let text = format!("#MIND-PLAY-REPEAT:SOMETIMES\n#MIND-PLAY-ORDER:{}\na\nb\nc\nd\ne\n", order);
        let q = Queue::kept(&Kept::read(text.as_bytes()).unwrap(), 4);
        assert_eq!((q.repeat, q.shuffled(), q.current(), q.first()), (Repeat::Off, false, Some(4), Some(0)), "{}", order);
    }
    assert_eq!((Kept::read(b""), Kept::read(b"#EXTM3U\n")), (None, None));
    let text = kept.text();
    for end in 0..text.len() { if let Some(cut) = Kept::read(&text.as_bytes()[..end]) { assert!(Queue::kept(&cut, 0).current().is_some()); } }
}

#[test]
fn a_place_is_read_back_or_the_start() {
    assert_eq!((place_read(place_text(3, 125, 150).as_bytes(), 4), place_read(b"3,125,100", 4)), ((3, 125, 150), (3, 125, 100)));
    for text in ["", "3", "3,1", "3,,100", ",5,100", "3,-1,100", "4,7,100", "3,1,2", "3,1,201", "3,1,100,1", "x,y,z"] { assert_eq!(place_read(text.as_bytes(), 4), (0, 0, 100), "{}", text); }
    assert_eq!(place_read(b"\xFF,1,100", 4), (0, 0, 100));
}

#[test]
fn a_list_is_named_as_a_file_can_be() {
    assert_eq!(kept_as(" Вечер 1 ").as_deref(), Some("Вечер 1.m3u8"));
    for name in ["", "  ", "last", "LAST", ".x", "x.", "a/b", "a\\b", "ram:x", "a*", "a?", "\u{7}", &"x".repeat(41)] { assert_eq!(kept_as(name), None, "{:?}", name); }
    assert!(kept_as(&"ж".repeat(40)).is_some());
}

// 16-bit stereo WAV of `frames` frames from `from` on of a 440 Hz tone at `rate`.
fn tone(rate: u32, from: usize, frames: usize) -> Vec<u8> {
    let data: Vec<u8> = (from..from + frames).flat_map(|i| {
        let value = (12_000.0 * (2.0 * std::f64::consts::PI * 440.0 * i as f64 / rate as f64).sin()).round() as i16;
        [value.to_le_bytes(), (-value).to_le_bytes()].concat()
    }).collect();
    wav(1, 2, rate, 16, &data, false, &[])
}

// The files one after another through one stream to `device`: where each begins, and all the samples.
fn joined(files: &[Vec<u8>], device: u32) -> (Vec<u64>, Vec<i16>) {
    let mut stream = Stream::new(device, 8 << 20);
    let begins = files.iter().map(|file| {
        let mut source = Source::open(file, 8 << 20).unwrap();
        let at = stream.begin(source.rate()).unwrap();
        while stream.feed(&mut source, &[]) {}
        at
    }).collect();
    stream.finish();
    assert!(stream.ended());
    assert_eq!(stream.made() as usize, stream.pcm.len() / 2);
    (begins, stream.pcm)
}

#[test]
fn a_tone_cut_in_files_sounds_as_one() {
    // At the device's rate, resampled up and resampled down; cut at a length no chunk or buffer divides.
    for rate in [48_000, 44_100, 96_000] {
        let (cut, whole) = (12_345, 30_001);
        let one = joined(&[tone(rate, 0, whole)], 48_000);
        let two = joined(&[tone(rate, 0, cut), tone(rate, cut, 7), tone(rate, cut + 7, whole - cut - 7)], 48_000);
        assert!(one.1 == two.1, "{rate}: the join is heard");
        assert_eq!(one.1.len() as u64 / 2, (whole as u64 * 48_000).div_ceil(rate as u64), "{rate}");
        let at = |frames: usize| (frames as u64 * 48_000).div_ceil(rate as u64);
        assert_eq!((one.0, two.0), (vec![0], vec![0, at(cut), at(cut + 7)]), "{rate}");
    }
}

#[test]
fn files_of_other_rates_follow_with_nothing_between() {
    let rates = [44_100, 8_000, 48_000, 48_000, 96_000, 44_100];
    let files: Vec<Vec<u8>> = rates.iter().map(|&rate| tone(rate, 0, rate as usize / 10)).collect();
    let (begins, pcm) = joined(&files, 48_000);
    assert_eq!(begins, [0, 4_800, 9_600, 14_400, 19_200, 24_000]);
    assert_eq!(pcm.len(), 2 * 28_800);
    // Each part is the file as it sounds alone, but the two of one rate, which are resampled as one.
    for (index, file) in files.iter().enumerate() { assert!(joined(&[file.clone()], 48_000).1 == pcm[index * 9_600..][..9_600], "file {index}"); }
}

#[test]
fn files_go_faster_and_slower_at_their_pitch() {
    let rates = [44_100, 8_000, 48_000, 48_000];
    let files: Vec<Vec<u8>> = rates.iter().map(|&rate| tone(rate, 0, rate as usize)).collect();
    let mut stream = Stream::new(48_000, 8 << 20);
    for speed in [50, 75, 125, 150, 200, 100] {
        stream.set_speed(speed);
        stream.clear();
        for (index, file) in files.iter().enumerate() {
            let mut source = Source::open(file, 8 << 20).unwrap();
            // Its place is the one it has at its own speed, whatever was made of those before it.
            assert_eq!(stream.begin(rates[index]).unwrap(), index as u64 * 48_000);
            while stream.feed(&mut source, &[]) {}
        }
        stream.finish();
        // What was given out is where it says it is, to the end's 65 ms, which are laid as they are; all of it is the end (268-APP-0411).
        assert_eq!(stream.made(), 4 * 48_000);
        let given = stream.pcm.len() as u64 / 2;
        assert!((given * speed as u64 / 100).abs_diff(stream.made()) < 48 * 130, "{speed} %: {given}");
        assert_eq!((stream.place(given), stream.place(given + 1000)), (4 * 48_000, 4 * 48_000), "{speed} %");
        assert!((0..=given).step_by(480).map(|given| stream.place(given)).is_sorted());
        // Within one file 440 turns up in a second, as at its own speed.
        let left: Vec<i16> = stream.pcm.iter().step_by(2).copied().collect();
        let part = 48_000 * 100 / speed as usize;
        for index in [0, 1, 3] {
            let within = &left[index * part + part / 8..(index + 1) * part - part / 8];
            let turns = within.windows(2).filter(|pair| pair[0] < 0 && pair[1] >= 0).count() as f64 * 48_000.0 / within.len() as f64;
            assert!((turns - 440.0).abs() < 5.0, "{speed} %, file {index}: {turns}");
        }
        if speed == 100 { assert!(stream.pcm == joined(&files, 48_000).1); }
    }
}

#[test]
fn a_filter_made_ahead_changes_no_sound() {
    let rates = [44_100, 8_000, 44_100, 48_000, 44_100, 96_000, 44_100];
    let files: Vec<Vec<u8>> = rates.iter().map(|&rate| tone(rate, 0, rate as usize / 10)).collect();
    let (mut stream, mut made) = (Stream::new(48_000, 8 << 20), Vec::new());
    for (index, file) in files.iter().enumerate() {
        let mut source = Source::open(file, 8 << 20).unwrap();
        stream.begin(rates[index]).unwrap();
        while stream.feed(&mut source, &[]) {
            let Some(&next) = rates.get(index + 1).filter(|&&next| stream.needs_filter(next)) else { continue };
            made.push(next);
            assert!(!stream.rates().contains(&next));
            stream.give(next, resample::Resampler::new(next, 48_000, 2, 8 << 20).unwrap());
            assert!(stream.rates().contains(&next) && !stream.needs_filter(next));
        }
    }
    stream.finish();
    assert!(stream.pcm == joined(&files, 48_000).1);
    // The filter of the rate before is kept for the files that come back to it.
    assert_eq!(made, [8_000, 96_000]);
}

#[test]
fn a_stream_starts_again_after_it_is_cleared() {
    let file = tone(44_100, 0, 5_000);
    let mut stream = Stream::new(48_000, 8 << 20);
    assert!(stream.ended() && stream.needs_filter(44_100) && !stream.needs_filter(48_000));
    let mut all = Vec::new();
    for _ in 0..2 {
        let mut source = Source::open(&file, 8 << 20).unwrap();
        assert_eq!(stream.begin(44_100), Ok(0));
        assert!(!stream.needs_filter(44_100));
        while stream.feed(&mut source, &[]) {}
        // Cleared with the end of the file still held: nothing of it is heard later.
        let mut again = Source::open(&file, 8 << 20).unwrap();
        stream.clear();
        assert!(stream.ended() && stream.pcm.is_empty());
        assert_eq!(stream.begin(44_100), Ok(0));
        while stream.feed(&mut again, &[]) {}
        stream.finish();
        stream.finish();
        all.push(std::mem::take(&mut stream.pcm));
        stream.clear();
    }
    assert!(all[0] == all[1] && all[0] == joined(&[file], 48_000).1);
    // A rate no filter can be made for is refused, and the next file plays.
    assert!(stream.begin(0).is_err());
    assert_eq!(stream.begin(44_100), Ok(0));
}

// Every call `keep` makes until it has none, on files in memory; `broken`: the call that fails, counted from 0.
fn written(keep: &mut Keep, files: &mut std::collections::BTreeMap<String, String>, broken: Option<usize>) -> (usize, Vec<String>) {
    let (mut calls, mut lost) = (0, Vec::new());
    while let Some(made) = keep.step(|name, call| {
        if Some(calls) == broken { return Err("full".into()); }
        match call {
            Call::Remove => { files.remove(name); }
            Call::Create => assert!(files.insert(name.into(), String::new()).is_none(), "{name} is there"),
            Call::Write(at, part) => {
                let file = files.get_mut(name).unwrap();
                assert!(at == file.len() && (1..=PART).contains(&part.len()));
                file.push_str(std::str::from_utf8(part).unwrap());
            }
            Call::Finish => {}
        }
        Ok(())
    }) { calls += 1; if let Err((name, _)) = made { lost.push(name); } }
    (calls, lost)
}

#[test]
fn small_files_are_written_a_call_at_a_time() {
    let (mut keep, mut files) = (Keep::default(), std::collections::BTreeMap::new());
    assert_eq!(written(&mut keep, &mut files, None), (0, vec![]));
    let long = "music/a.flac\n".repeat(5_000);
    keep.ask("last", long.clone());
    keep.ask("place", "0,0\n".into());
    keep.ask("place", "1,0\n".into()); // the one before was not begun: it is never written
    assert_eq!(written(&mut keep, &mut files, None), (3 + long.len().div_ceil(PART) + 4, vec![]));
    assert!(files["last"] == long && files["place"] == "1,0\n");
    // Asked for again in the middle, it is written once more from its beginning.
    keep.ask("place", "2,0\n".into());
    for _ in 0..2 { assert_eq!(keep.step(|_, _| Ok(())), Some(Ok(()))); }
    keep.ask("place", "3,0\n".into());
    keep.ask("place", "4,0\n".into());
    files.insert("place".into(), String::new());
    assert_eq!(written(&mut keep, &mut files, None), (2 + 4, vec![]));
    assert_eq!(files["place"], "4,0\n");
    // A file that cannot be written is given up, and the next one is written.
    keep.ask("last", long);
    keep.ask("place", "5,0\n".into());
    assert_eq!(written(&mut keep, &mut files, Some(2)), (3 + 4, vec!["last".into()]));
    assert_eq!(files["place"], "5,0\n");
}

#[test]
fn the_file_after_is_the_one_ended_goes_to() {
    for repeat in [Repeat::Off, Repeat::All, Repeat::One] {
        for shuffled in [false, true] {
            let mut queue = Queue::new(4);
            queue.repeat = repeat;
            if shuffled { queue.turn_shuffle(7); }
            for _ in 0..9 {
                let after = queue.after();
                assert_eq!(queue.ended(), after, "{repeat:?} {shuffled}");
                if after.is_none() { break; }
            }
        }
    }
}

// A level from tags given as pairs.
fn level(levels: Levels, opus: bool, tags: &[(&str, &str)]) -> Level {
    Level::of(levels, opus, |name| tags.iter().find(|(tag, _)| *tag == name).map(|(_, value)| String::from(*value)))
}

#[test]
fn a_level_is_what_the_tags_ask_for_and_never_clips() {
    let tags = [("REPLAYGAIN_TRACK_GAIN", "-6.02 dB"), ("REPLAYGAIN_TRACK_PEAK", "0.988553"), ("REPLAYGAIN_ALBUM_GAIN", "-9.50 dB"), ("REPLAYGAIN_ALBUM_PEAK", "1.000000")];
    let text = |levels, tags: &[(&str, &str)]| level(levels, false, tags).text();
    assert_eq!((text(Levels::Off, &tags), text(Levels::Track, &tags), text(Levels::Album, &tags)), (String::new(), String::from("-6.0 dB"), String::from("-9.5 dB")));
    // The one gain a file has stands for the other; none, or one that is no number, changes nothing.
    assert_eq!((text(Levels::Album, &tags[..2]), text(Levels::Track, &tags[2..])), (String::from("-6.0 dB"), String::from("-9.5 dB")));
    for tags in [&[][..], &[("REPLAYGAIN_TRACK_GAIN", "")], &[("REPLAYGAIN_TRACK_GAIN", "loud")], &[("REPLAYGAIN_TRACK_GAIN", "-1e3 dB")], &[("REPLAYGAIN_TRACK_GAIN", "-")],
                 &[("REPLAYGAIN_TRACK_GAIN", "1234567 dB")], &[("REPLAYGAIN_TRACK_PEAK", "0.5")], &[("R128_TRACK_GAIN", "-573")]] {
        assert_eq!(level(Levels::Track, false, tags), Level::default(), "{tags:?}");
    }
    // Louder only as far as the peak leaves room, and not at all when the peak is not stated.
    let louder = |gain, peak| text(Levels::Track, &[("REPLAYGAIN_TRACK_GAIN", gain), ("REPLAYGAIN_TRACK_PEAK", peak)]);
    assert_eq!((louder("+3.00 dB", "0.5"), louder(" 9 dB", "0.5"), louder("+3.00 dB", "0"), louder("+3.0 dB", "none")), ("+3.0 dB".into(), "+6.0 dB of +9.0".into(), "0.0 dB of +3.0".into(), "0.0 dB of +3.0".into()));
    // A lossy file's peak may be over full scale; a tag may ask for anything.
    assert_eq!((louder("0.00 dB", "1.122"), louder("+999 dB", "0.000001"), louder("-999 dB", "1")), ("-1.0 dB of 0.0".into(), "+40.0 dB".into(), "-128.0 dB".into()));
    // Opus: Q7.8 at -23 LUFS, 5 dB under ReplayGain's -18, and no peak; ReplayGain's tags are not for it.
    let opus = |tags: &[(&str, &str)]| level(Levels::Track, true, tags).text();
    assert_eq!((opus(&[("R128_TRACK_GAIN", "-2816")]), opus(&[("R128_ALBUM_GAIN", "+111")]), opus(&[("R128_TRACK_GAIN", "-1280")])), ("-6.0 dB".into(), "0.0 dB of +5.4".into(), "0.0 dB".into()));
    assert_eq!((opus(&[("R128_TRACK_GAIN", "-5.0")]), opus(&tags)), (String::new(), String::new()));
    // The samples, rounded; at the most a tag may ask for they stop at full scale.
    let applied = |level: Level| { let mut samples = [0, 1_000_000, -1_000_000, 8_388_607, -8_388_608]; level.apply(&mut samples); samples };
    assert_eq!(applied(Level::default()), [0, 1_000_000, -1_000_000, 8_388_607, -8_388_608]);
    let half = applied(level(Levels::Track, false, &tags));
    for (sample, full) in half.iter().zip(applied(Level::default())) { assert!((*sample as f64 - full as f64 * 10f64.powf(-6.02 / 20.0)).abs() < full.abs() as f64 * 0.0003 + 1.0, "{sample} of {full}"); }
    assert_eq!(applied(level(Levels::Track, false, &[("REPLAYGAIN_TRACK_GAIN", "+40 dB"), ("REPLAYGAIN_TRACK_PEAK", "0.001")])), [0, 8_388_607, -8_388_608, 8_388_607, -8_388_608]);
    // Turned in a ring, and read back as kept.
    let mut levels = Levels::Off;
    for expected in [Levels::Track, Levels::Album, Levels::Off] {
        levels = levels.turn();
        assert_eq!((levels, Levels::read(levels.word().as_bytes())), (expected, expected));
    }
    assert_eq!((Levels::read(b"album\r\n"), Levels::read(b""), Levels::read(&[0xFF, 0])), (Levels::Album, Levels::Off, Levels::Off));
}

// An Ogg file with `comments` for its own: the comment header is the second page's first packet. It takes as many pages
// as it needs, the packets that shared its page follow it there, and every page is numbered and its CRC made again.
fn with_comments(path: &str, magic: &[u8], comments: &[&str]) -> Vec<u8> {
    let bytes = std::fs::read(path).unwrap();
    let mut packet = magic.to_vec();
    packet.extend_from_slice(&0u32.to_le_bytes());
    packet.extend_from_slice(&(comments.len() as u32).to_le_bytes());
    for comment in comments { packet.extend_from_slice(&(comment.len() as u32).to_le_bytes()); packet.extend_from_slice(comment.as_bytes()); }
    if magic[0] == 3 { packet.push(1); }
    let mut pages: Vec<(Vec<u8>, Vec<u8>, Vec<u8>)> = Vec::new();
    let mut at = 0;
    while let Some(page) = ogg::page(&bytes, at) {
        let (head, mut lacing, mut body) = (bytes[at..at + 26].to_vec(), page.lacing.to_vec(), page.body.to_vec());
        at = page.end();
        if pages.len() != 1 { pages.push((head, lacing, body)); continue; }
        let segments = lacing.iter().position(|&l| l < 255).unwrap() + 1;
        let length: usize = lacing.drain(..segments).map(|l| l as usize).sum();
        body.splice(..length, packet.iter().copied());
        lacing.splice(..0, std::iter::repeat_n(255, packet.len() / 255).chain([(packet.len() % 255) as u8]));
        for (i, part) in lacing.chunks(255).enumerate() {
            let mut head = head.clone();
            head[5] = if i > 0 { ogg::CONTINUED } else { 0 };
            if part.iter().all(|&l| l == 255) { head[6..14].fill(0xFF); }
            let rest = body.split_off(part.iter().map(|&l| l as usize).sum());
            pages.push((head, part.to_vec(), std::mem::replace(&mut body, rest)));
        }
    }
    let mut out = Vec::new();
    for (sequence, (mut head, lacing, body)) in pages.into_iter().enumerate() {
        head[18..22].copy_from_slice(&(sequence as u32).to_le_bytes());
        head[22..26].fill(0);
        let mut page = [&head[..], &[lacing.len() as u8], &lacing, &body].concat();
        let crc = ogg::crc32(0, &page);
        page[22..26].copy_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&page);
    }
    out
}

#[test]
fn a_cover_among_the_comments_does_not_stop_a_file() {
    // 268-APP-0263: a comment header of 600 KB over ten pages, more than any other packet may take, a title after the cover.
    let cover = format!("METADATA_BLOCK_PICTURE={}", "A".repeat(600_000));
    let long = format!("ARTIST={}", "x".repeat(5_000));
    for (path, magic) in [("tests/data/vorbis/play_tone.ogg", &b"\x03vorbis"[..]), ("tests/data/opus/play_tone.opus", b"OpusTags")] {
        let plain = std::fs::read(path).unwrap();
        let file = with_comments(path, magic, &[&cover, "TITLE=After it", "", "no equals sign", &long]);
        let mut source = Source::open(&file, 8 << 20).unwrap_or_else(|refusal| panic!("{path}: {}", refusal.describe()));
        assert_eq!((source.tag("title").as_deref(), source.tag("artist").map(|artist| artist.len()), source.tag("album")), (Some("After it"), Some(1024), None), "{path}");
        assert_eq!(source.skipped(), 0, "{path}");
        assert!(read_all(&mut source) == read_all(&mut Source::open(&plain, 8 << 20).unwrap()), "{path}: the sound is the same");
        // A page of the header lost, and the file cut inside it: refused, never a panic.
        let third = { let first = ogg::page(&file, 0).unwrap().end(); ogg::page(&file, first).unwrap().end() };
        let after = ogg::page(&file, third).unwrap().end();
        assert!(Source::open(&[&file[..third], &file[after..]].concat(), 8 << 20).is_err(), "{path}");
        for cut in [third - 1, third, third + 100, after] { assert!(Source::open(&file[..cut], 8 << 20).is_err(), "{path}: {cut}"); }
    }
}

#[test]
fn a_chained_ogg_file_plays_all_its_streams() {
    // 268-APP-0266: files put one after another, as `cat` does and as recorded radio streams are.
    let sound = |file: &[u8]| read_all(&mut Source::open(file, 8 << 20).unwrap_or_else(|refusal| panic!("{}", refusal.describe())));
    let sets: [(&[&str], &str); 4] = [
        (&["vorbis/ff44s.ogg", "vorbis/v44m_qm1.ogg", "vorbis/v44s_q3.ogg"], "three makers' files"),
        (&["opus/celt48s.opus", "opus/surround51.opus", "opus/silk16m_60ms.opus", "opus/silk8m.opus"], "Opus of several kinds"),
        (&["vorbis/v48s_q10.ogg", "opus/celt48s.opus", "vorbis/v48_51_q4.ogg"], "Vorbis and Opus"),
        (&["vorbis/play_tone.ogg", "vorbis/play_tone.ogg"], "one file twice, with one serial number"),
    ];
    for (names, what) in sets {
        let files: Vec<Vec<u8>> = names.iter().map(|name| std::fs::read(format!("tests/data/{name}")).unwrap()).collect();
        let parts: Vec<Vec<i32>> = files.iter().map(|file| sound(file)).collect();
        let (file, whole) = (files.concat(), parts.concat());
        let mut source = Source::open(&file, 8 << 20).unwrap_or_else(|refusal| panic!("{what}: {}", refusal.describe()));
        assert_eq!((source.links(), source.frames(), source.skipped()), ((names.len(), 0), whole.len() as u64 / 2, 0), "{what}");
        // Read through: every sample, and each call's of the stream it names.
        let (mut at, mut chunk, mut link) = (0, vec![0; 2 * 1000], 0);
        loop {
            let made = source.read(&mut chunk);
            if made == 0 { break; }
            assert!(chunk[..made * 2] == whole[at * 2..(at + made) * 2], "{what}: at {at}");
            assert!((source.link() == link || source.link() == link + 1) && source.link() == source.link_at(at as u64) && source.link() == source.link_at((at + made - 1) as u64), "{what}: at {at}");
            (at, link) = (at + made, source.link());
        }
        assert_eq!((at, link, source.read(&mut chunk)), (whole.len() / 2, names.len() - 1, 0), "{what}");
        // To each stream's edges and middle, there and back, and past the end: what the stream alone gives from there.
        let mut places = vec![0, at as u64 - 1, 1, at as u64, at as u64 + 5];
        let mut first = 0;
        for part in &parts { places.extend([first, first + part.len() as u64 / 4, (first + part.len() as u64 / 2).saturating_sub(1)]); first += part.len() as u64 / 2; }
        for place in places {
            assert_eq!(source.seek(place), place.min(at as u64), "{what}");
            let made = source.read(&mut chunk);
            assert_eq!(made > 0, place < at as u64, "{what}: {place}");
            if made == 0 { continue; }
            let link = source.link();
            let mut alone = Source::open(&files[link], 8 << 20).unwrap();
            alone.seek(place - parts[..link].iter().map(|part| part.len() as u64 / 2).sum::<u64>());
            let mut wanted = vec![0; chunk.len()];
            assert_eq!(alone.read(&mut wanted), made, "{what}: from {place}");
            assert!(chunk[..made * 2] == wanted[..made * 2], "{what}: from {place}");
        }
    }
    let read = |name: &str| std::fs::read(format!("tests/data/{name}")).unwrap();
    // Each stream's own title and gains, and as loud as they ask; long titles are cut.
    let (tagged, magic, long) = (|comments: &[&str]| with_comments("tests/data/vorbis/play_tone.ogg", b"\x03vorbis", comments), b"OpusTags", format!("TITLE={}", "я".repeat(400)));
    let file = [tagged(&["TITLE=One", "ARTIST=A", "REPLAYGAIN_TRACK_GAIN=-6 dB"]), tagged(&[]), tagged(&[&long, "REPLAYGAIN_ALBUM_GAIN=-12 dB"])].concat();
    let mut source = Source::open(&file, 8 << 20).unwrap();
    assert_eq!((source.link_tags(0).as_str(), source.link_tags(1).as_str(), source.link_tags(2).chars().count(), source.link_tags(3).as_str()), ("One — A", "", 240, ""));
    let gains = |levels| (0..3).map(|link| source.level(levels, link)).collect::<Vec<_>>();
    assert_eq!(gains(Levels::Track).iter().map(Level::text).collect::<Vec<_>>(), ["-6.0 dB", "", "-12.0 dB"]);
    assert!(gains(Levels::Off).iter().all(|level| *level == Level::default()));
    let (levels, rate, one) = (gains(Levels::Track), source.rate(), source.frames() as usize / 3);
    let mut stream = Stream::new(rate, 8 << 20);
    stream.begin(rate).unwrap();
    while stream.feed(&mut source, &levels) {}
    stream.finish();
    let loud = |part: usize| stream.pcm[(part * one + one / 4) * 2..(part * one + one * 3 / 4) * 2].iter().map(|&s| (s as f64).powi(2)).sum::<f64>().sqrt();
    for (part, db) in [(0, -6.0), (2, -12.0)] { assert!((20.0 * (loud(part) / loud(1)).log10() - db).abs() < 0.05, "{part}: {}", 20.0 * (loud(part) / loud(1)).log10()); }
    let opus = [read("opus/play_tone.opus"), with_comments("tests/data/opus/play_tone.opus", magic, &["TITLE=Two", "R128_TRACK_GAIN=-256"])].concat();
    let source = Source::open(&opus, 8 << 20).unwrap();
    assert_eq!((source.link_tags(1).as_str(), source.level(Levels::Album, 1).text().as_str()), ("Two", "0.0 dB of +4.0"));
    // A stream of another rate, one whose headers are damaged and one of no known codec are left out, the rest plays.
    let (a, b, other, codec) = (read("vorbis/ff44s.ogg"), read("vorbis/v44s_q3.ogg"), read("vorbis/v48s_q10.ogg"), read("vorbis/ogg_flac.oga"));
    let mut damaged = b.clone();
    let second = ogg::page(&b, 0).unwrap().end();
    damaged[second + 60] ^= 1;
    for bad in [&other, &codec, &damaged] {
        let file = [&a[..], bad, &[7; 1000], &b].concat();
        let mut source = Source::open(&file, 8 << 20).unwrap();
        assert_eq!(source.links(), (2, 1));
        assert!(read_all(&mut source) == [sound(&a), sound(&b)].concat());
    }
    // Cut anywhere in the second stream: never a panic, and the first plays whole.
    let (file, first) = ([&a[..], &b].concat(), sound(&a));
    for cut in (a.len()..file.len()).step_by(file.len() / 40).chain([a.len() + 1, a.len() + 30, a.len() + second, file.len() - 1]) {
        let got = sound(&file[..cut]);
        assert!(got.len() >= first.len() && got[..first.len()] == first[..], "{cut}");
    }
    // A byte changed anywhere: refused or played, never a panic, also when gone back in.
    let mut seed = 1u32;
    let mut random = |below: usize| { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); (seed >> 8) as usize % below };
    for _ in 0..120 {
        let mut changed = file.clone();
        for _ in 0..1 + random(3) { let at = random(changed.len()); changed[at] ^= 1 << random(8); }
        if let Ok(mut source) = Source::open(&changed, 8 << 20) {
            read_all(&mut source);
            let place = random(source.frames() as usize + 100) as u64;
            source.seek(place);
            source.read(&mut [0; 2000]);
        }
    }
    // No more than so many streams.
    let small = read("opus/silk8m.opus");
    assert_eq!(Source::open(&small.repeat(source::LINKS + 2), 8 << 20).unwrap().links(), (source::LINKS, 2));
}

fn base64(bytes: &[u8]) -> String {
    let letter = |n: u32| b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"[n as usize & 63] as char;
    bytes.chunks(3).flat_map(|c| {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        [letter(n >> 18), letter(n >> 12), if c.len() > 1 { letter(n >> 6) } else { '=' }, if c.len() > 2 { letter(n) } else { '=' }]
    }).collect()
}

// A FLAC picture block's body: the kind, a type, a description, the size it says and the picture.
fn picture_block(kind: u32, data: &[u8]) -> Vec<u8> {
    let text = |text: &str| [&(text.len() as u32).to_be_bytes()[..], text.as_bytes()].concat();
    [&kind.to_be_bytes()[..], &text("image/x"), &text("обложка"), &[0; 16], &(data.len() as u32).to_be_bytes(), data].concat()
}

// An ID3v2 tag of version 2.`major` with `flags`, the size of its frames as they are, in seven bits a byte.
fn id3(major: u8, flags: u8, frames: &[u8]) -> Vec<u8> {
    let n = frames.len();
    [&[b'I', b'D', b'3', major, 0, flags, (n >> 21) as u8 & 127, (n >> 14) as u8 & 127, (n >> 7) as u8 & 127, n as u8 & 127], frames].concat()
}

#[test]
fn the_cover_is_found_in_every_formats_tags() {
    // 268-APP-0264. Two pictures, one with every pair of bytes an unsynchronised tag changes.
    let front: Vec<u8> = b"\xFF\xD8\xFF\x00\xE0 the front \xFF\xFF\x00\x00 cover \xFF".to_vec();
    let back = b"\x89PNG the back cover".to_vec();
    let picture = |file: &[u8]| Source::open(file, 8 << 20).unwrap_or_else(|refusal| panic!("{}", refusal.describe())).picture().map(|picture| picture.into_owned());
    // FLAC: blocks before the audio; the front cover wins, whatever its place.
    let flac = std::fs::read("tests/data/flac/play_tone.flac").unwrap();
    assert_eq!(picture(&flac), None);
    let with = |blocks: &[Vec<u8>]| {
        let first = 4 + 4 + 34; // the stream's marker and STREAMINFO
        let blocks: Vec<u8> = blocks.iter().flat_map(|b| [&[6u8], &(b.len() as u32).to_be_bytes()[1..], b].concat()).collect();
        [&flac[..first], &blocks, &flac[first..]].concat()
    };
    assert_eq!(picture(&with(&[picture_block(4, &back)])), Some(back.clone()));
    assert_eq!(picture(&with(&[picture_block(4, &back), picture_block(3, &front)])), Some(front.clone()));
    // Ogg: the same block in Base64 among the comments.
    for (path, magic) in [("tests/data/vorbis/play_tone.ogg", &b"\x03vorbis"[..]), ("tests/data/opus/play_tone.opus", b"OpusTags")] {
        let comment = |name: &str, kind: u32, data: &[u8]| format!("{name}={}", base64(&picture_block(kind, data)));
        let file = |comments: &[&str]| with_comments(path, magic, comments);
        assert_eq!(picture(&file(&["TITLE=x"])), None, "{path}");
        // Every length of the last group, and a picture over several pages.
        for data in [&front[..], &front[..front.len() - 1], &front[..front.len() - 2], &[&front[..], &[7; 200_000]].concat()] {
            let file = file(&["TITLE=x", &comment("metadata_block_picture", 3, data), "ALBUM=y"]);
            assert!(picture(&file).as_deref() == Some(data), "{path}: {}", data.len());
            assert_eq!(Source::open(&file, 8 << 20).unwrap().tag("album").as_deref(), Some("y"));
        }
        assert_eq!(picture(&file(&[&comment("METADATA_BLOCK_PICTURE", 4, &back), &comment("METADATA_BLOCK_PICTURE", 3, &front)])), Some(front.clone()), "{path}");
        assert_eq!(picture(&file(&[&comment("METADATA_BLOCK_PICTURE", 3, &front), &comment("METADATA_BLOCK_PICTURE", 3, &back)])), Some(front.clone()), "{path}");
        assert_eq!(picture(&file(&[&comment("METADATA_BLOCK_PICTURE", 4, &back), &comment("METADATA_BLOCK_PICTURE", 5, &front)])), Some(back.clone()), "{path}");
        // Not Base64, no picture block, one cut short, nothing: no cover, and the file plays.
        let short = base64(&picture_block(3, &front)[..60]);
        for value in ["AAAA*AAA", "AA=A", "AAAAAwAA", &short, ""] { assert_eq!(picture(&file(&[&format!("METADATA_BLOCK_PICTURE={value}")])), None, "{path}: {value}"); }
    }
    // MP3: APIC in 2.3 and 2.4, PIC in 2.2; a description in each encoding; unsynchronised in whole and frame by frame.
    let mp3 = std::fs::read("tests/data/mp3/play_tone.mp3").unwrap();
    let plain = mp3[if mp3.starts_with(b"ID3") { 10 + mp3[6..10].iter().fold(0usize, |n, &b| n << 7 | b as usize) } else { 0 }..].to_vec();
    let unsync = |bytes: &[u8]| { let mut out = Vec::new(); for (i, &b) in bytes.iter().enumerate() { out.push(b); if b == 0xFF && bytes.get(i + 1).is_none_or(|&next| next == 0 || next >= 0xE0) { out.push(0); } } out };
    let sizes = |n: usize, major: u8| if major == 4 { [(n >> 21) as u8 & 127, (n >> 14) as u8 & 127, (n >> 7) as u8 & 127, n as u8 & 127] } else { (n as u32).to_be_bytes() };
    let frame = |major: u8, flags: u8, body: &[u8]| if major == 2 { [b"PIC", &(body.len() as u32).to_be_bytes()[1..], body].concat() } else { [b"APIC", &sizes(body.len(), major)[..], &[0, flags], body].concat() };
    for (encoding, described) in [(0, &b"caf\xE9\0"[..]), (1, b"\xFF\xFEo\0b\0\0\0"), (1, b"\0\0"), (2, b"\0o\0b\0\0"), (3, "обложка\0".as_bytes())] {
        let body = |kind: u8, major: u8, data: &[u8]| [&[encoding][..], if major == 2 { b"JPG" } else { b"image/jpeg\0" }, &[kind], described, data].concat();
        for major in 2..=4 {
            let two = [frame(major, 0, &body(4, major, &back)), frame(major, 0, &body(3, major, &front))].concat();
            assert_eq!(picture(&[id3(major, 0, &two), plain.clone()].concat()), Some(front.clone()), "2.{major}, encoding {encoding}");
            let one = frame(major, 0, &body(0, major, &back));
            assert_eq!(picture(&[id3(major, 0, &one), plain.clone()].concat()), Some(back.clone()), "2.{major}, encoding {encoding}");
            if major < 4 { assert_eq!(picture(&[id3(major, 0x80, &unsync(&two)), plain.clone()].concat()), Some(front.clone()), "2.{major}, encoding {encoding}, unsynchronised"); }
        }
        // 2.4: the frame unsynchronised by itself, its length before it; a compressed one is passed.
        let whole = body(3, 4, &front);
        let one = frame(4, 0x03, &[&sizes(whole.len(), 4)[..], &unsync(&whole)].concat());
        assert_eq!(picture(&[id3(4, 0x80, &one), plain.clone()].concat()), Some(front.clone()), "encoding {encoding}");
        assert_eq!(picture(&[id3(4, 0, &frame(4, 0x08, &whole)), plain.clone()].concat()), None);
    }
    for body in [&b""[..], b"\0", b"\0image/jpeg", b"\0image/jpeg\0", b"\0image/jpeg\0\x03", b"\0image/jpeg\0\x03no end", b"\x09image/jpeg\0\x03\0data"] {
        assert_eq!(picture(&[id3(3, 0, &frame(3, 0, body)), plain.clone()].concat()), None, "{body:?}");
    }
}

// The widest picture read, two rows of it, white at first: many thousand pixels in a dot, and dots of unequal widths.
#[test]
fn a_wide_picture_is_shrunk_to_the_mean_of_its_pixels() {
    const WIDE: usize = 16384;
    let pixel = |x: usize, y: usize| if x < 9000 { [255; 3] } else { [(x * 7 + y) & 255, (x * 3 + y * 91) & 255, (x + y * 17) & 255] };
    let mut bmp = [&b"BM"[..], &[0; 8], &54u32.to_le_bytes(), &40u32.to_le_bytes(), &(WIDE as i32).to_le_bytes(), &(-2i32).to_le_bytes(), &[1, 0, 32, 0], &[0; 24]].concat();
    for y in 0..2 { for x in 0..WIDE { let [r, g, b] = pixel(x, y); bmp.extend([b as u8, g as u8, r as u8, 0]); } }
    // Half as many dots across where one row of them is all there is room for.
    for (most, size) in [1, 2, 3, 7, 100, 4099, 16383].map(|width| ((width, 2), (width, 1))).into_iter().chain([((WIDE, 2), (WIDE, 2)), ((WIDE, 1), (WIDE / 2, 1))]) {
        let picture = Picture::decode(&bmp, 0, most, &mut || {}).unwrap();
        assert_eq!((picture.width, picture.height), size);
        let mut sums = vec![([0usize; 3], 0usize); size.0 * size.1];
        for y in 0..2 { for x in 0..WIDE {
            let (sum, count) = &mut sums[y * size.1 / 2 * size.0 + x * size.0 / WIDE];
            for (sum, c) in sum.iter_mut().zip(pixel(x, y)) { *sum += c; }
            *count += 1;
        } }
        for (at, (dot, (sum, count))) in picture.dots.iter().zip(sums).enumerate() {
            assert_eq!(*dot as usize, sum.iter().fold(0, |p, c| p << 8 | (c + count / 2) / count), "dot {at} of {size:?}");
        }
    }
}

// 000-APP-0388: the sound goes on while an interlaced cover's passes are read as well, before it has a first row.
#[test]
fn a_covers_passes_are_told_of_as_they_are_read() {
    const SIDE: usize = 512;
    let counted = |file: &[u8]| {
        let mut calls = 0;
        let cover = Picture::decode(file, 0, (128, 128), &mut || calls += 1).unwrap();
        assert_eq!((cover.stored, cover.dots.iter().all(|&dot| dot == 0)), ((SIDE, SIDE), true));
        calls
    };
    // A black PNG of one bit a pixel in stored blocks.
    let png = |woven: bool| {
        let sizes: &[(usize, usize)] = if woven { &[(64, 64), (64, 64), (128, 64), (128, 128), (256, 128), (256, 256), (512, 256)] } else { &[(512, 512)] };
        let rows = vec![0; sizes.iter().map(|(w, h)| h * (1 + w / 8)).sum()];
        let mut packed = vec![0x78, 0x01];
        for (n, part) in rows.chunks(65535).enumerate() {
            packed.push((65535 * (n + 1) >= rows.len()) as u8);
            for length in [part.len() as u16, !(part.len() as u16)] { packed.extend(length.to_le_bytes()); }
            packed.extend(part);
        }
        packed.extend((((rows.len() % 65521) as u32) << 16 | 1).to_be_bytes());
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        let header = [&(SIDE as u32).to_be_bytes()[..], &(SIDE as u32).to_be_bytes(), &[1, 0, 0, 0, woven as u8]].concat();
        for (kind, body) in [(b"IHDR", &header), (b"IDAT", &packed), (b"IEND", &Vec::new())] {
            file.extend((body.len() as u32).to_be_bytes());
            file.extend(kind);
            file.extend(body);
            file.extend([0; 4]);
        }
        file
    };
    // A black GIF whose codes stay 8 bits long: they begin anew before there are more.
    let gif = |woven: bool| {
        let side = (SIDE as u16).to_le_bytes();
        let mut file = [b"GIF89a", &side[..], &side, &[0x80, 0, 0, 0, 0, 0, 255, 255, 255, b',', 0, 0, 0, 0], &side, &side, &[(woven as u8) << 6, 7]].concat();
        let codes: Vec<u8> = (0..SIDE * SIDE).flat_map(|n| if n % 120 == 0 { vec![128, 0] } else { vec![0] }).chain([129]).collect();
        for block in codes.chunks(255) { file.push(block.len() as u8); file.extend(block); }
        file.extend([0, b';']);
        file
    };
    // A call for each 65 536 pixels read, and for as many shrunk.
    assert_eq!([counted(&png(false)), counted(&png(true)), counted(&gif(false)), counted(&gif(true))], [4, 8, 4, 8]);
}

#[test]
fn a_cover_is_shrunk_to_the_mean_of_its_pixels() {
    let read = |name: &str| std::fs::read(format!("tests/data/images/{name}")).unwrap();
    // Not enlarged: 64 by 40 flat halves, in cells of four dots, each dot sixteen pixels or so.
    for (name, kind) in [("halves.png", "PNG"), ("halves.jpg", "JPEG")] {
        let cover = Picture::decode(&read(name), 0, (128, 128), &mut || {}).unwrap();
        assert_eq!((cover.kind, cover.stored, cover.fit(100, 5), cover.fit(8, 100)), (kind, (64, 40), (16, 5), (6, 2)));
        for (x, y, ch, _, bg) in cover.cells(16, 5) { assert_eq!((ch, bg), (' ', if x < 8 { 0xC08040 } else { 0x4080C0 }), "{name} {x} {y}"); }
        // The halves meet inside a cell of an odd number of them.
        let middle = cover.cells(3, 1).nth(1).unwrap();
        assert_eq!((middle.2, middle.3, middle.4), ('▌', 0xC08040, 0x4080C0), "{name}");
        assert_eq!(cover.cells(16, 5).count(), 80);
    }
    // A GIF cover and a PNG whose rows come in seven passes, as Pillow decodes them (000-APP-0387).
    for (name, kind) in [("few.gif", "GIF"), ("woven8.png", "PNG")] {
        let cover = Picture::decode(&read(name), 0, (128, 128), &mut || {}).unwrap();
        assert_eq!((cover.kind, cover.dots.iter().flat_map(|dot| [(dot >> 16) as u8, (dot >> 8) as u8, *dot as u8]).collect::<Vec<_>>()), (kind, read(&format!("{name}.rgb"))), "{name}");
    }
    // A WebP cover, as libwebp decodes it (000-APP-0391).
    let cover = Picture::decode(&read("exact.webp"), 0, (128, 128), &mut || {}).unwrap();
    assert_eq!((cover.kind, cover.dots.iter().flat_map(|dot| (dot | 0xFF00_0000).to_be_bytes()).collect::<Vec<_>>()), ("WEBP", read("exact.webp.argb")));
    // 160 by 96 shrunk to 128 by 77: each dot against the mean of its pixels, from the picture's own formula.
    let big = |x: usize, y: usize| { let n = (x * 7919 + y * 104_729 + x * y * 31) % 251; [(x * 3 + n / 8) & 255, (y * 5 + n / 4) & 255, n & 255] };
    let mut calls = 0;
    let cover = Picture::decode(&read("big.png"), 0, (128, 128), &mut || calls += 1).unwrap();
    assert_eq!((cover.stored, cover.fit(64, 40), calls), ((160, 96), (63, 19), 0));
    let (cols, rows) = (32, 9);
    let own = |c: usize, y: usize| (0..160).filter(move |x| x * 128 / 160 == c).flat_map(move |x| (0..96).filter(move |v| v * 76 / 96 == y).map(move |v| big(x, v)));
    let mean = |pixels: Vec<[usize; 3]>| -> [usize; 3] { core::array::from_fn(|i| (pixels.iter().map(|p| p[i]).sum::<usize>() + pixels.len() / 2) / pixels.len()) };
    for (x, y, ch, fg, bg) in cover.cells(cols, rows) {
        // The four dots' mean is their two colours' by the dots each has.
        let filled = "▘▝▖".contains(ch) as usize + 2 * "▀▌▞".contains(ch) as usize + 3 * (ch == '▛') as usize;
        let dots: Vec<[usize; 3]> = (0..4).map(|i| {
            let (dx, dy) = (x * 2 + i % 2, y * 2 + i / 2);
            mean((dy * 76 / 18..(dy + 1) * 76 / 18).flat_map(|v| (dx * 2..dx * 2 + 2).map(move |c| (c, v))).map(|(c, v)| mean(own(c, v).collect())).collect())
        }).collect();
        for i in 0..3 {
            let shown = (fg >> (16 - 8 * i) & 255) as usize * filled + (bg >> (16 - 8 * i) & 255) as usize * (4 - filled);
            assert!(shown.abs_diff(dots.iter().map(|d| d[i]).sum()) <= 6, "{x} {y} {ch} {i}: {shown} {dots:?}");
        }
    }
    // A progressive one has its baseline twin's dots (266-APP-0277). Where an eighth of its size is enough, that is read, and
    // where a damaged one gives no more, it is coarse (268-APP-0265).
    let (file, twin) = (read("eighth444.jpg"), Picture::decode(&read("whole444.jpg"), 0, (128, 128), &mut || {}).unwrap());
    let whole = Picture::decode(&file, 0, (128, 128), &mut || {}).unwrap();
    assert_eq!((whole.kind, whole.stored, whole.coarse, whole.width, whole.height), ("PROGRESSIVE JPEG", (203, 90), false, 128, 56));
    assert!(whole.dots == twin.dots && (twin.kind, twin.coarse) == ("JPEG", false));
    let cover = Picture::decode(&file, 0, (26, 12), &mut || {}).unwrap();
    assert_eq!((cover.kind, cover.stored, cover.coarse, cover.width, cover.height, cover.fit(40, 9)), ("PROGRESSIVE JPEG", (203, 90), false, 26, 12, (36, 8)));
    let damaged = Picture::decode(&file[..file.len() / 2], 0, (128, 128), &mut || {}).unwrap();
    assert!(damaged.coarse && damaged.stored == (203, 90) && damaged.dots == cover.dots);
    // Blue falls to the right and down, red rises to the right and green down.
    let corners: Vec<u32> = cover.cells(36, 8).filter(|(x, y, ..)| [0, 35].contains(x) && [0, 7].contains(y)).map(|(.., bg)| bg).collect();
    for (seen, wanted) in corners.iter().zip([0x0505F0, 0xF90570, 0x05F98A, 0xF9F90A]) {
        for shift in [0, 8, 16] { assert!((seen >> shift & 255).abs_diff(wanted >> shift & 255) <= 12, "{corners:06x?}"); }
    }
    // What is no picture, one of another kind and one cut anywhere are refused.
    let (jpeg, png) = (read("halves.jpg"), read("halves.png"));
    for (data, why) in [(&b""[..], "no JPEG, PNG, GIF, WebP or BMP"), (b"-->", "no JPEG, PNG, GIF, WebP or BMP"), (b"GIF89a\x10\0\x10\0", "a GIF cut short")] {
        assert_eq!(Picture::decode(data, 0, (128, 128), &mut || {}).err(), Some(why));
    }
    for data in [&jpeg, &png] { for cut in 0..data.len() - 16 { assert!(Picture::decode(&data[..cut], 0, (128, 128), &mut || {}).is_err(), "{cut} of {}", data.len()); } }
}

#[test]
fn a_block_has_the_two_colours_of_its_dots() {
    // Two colours in any of the sixteen places are drawn exactly; the ground is the lower right dot's.
    for places in 0..16usize {
        let dots: [u32; 4] = core::array::from_fn(|i| if places >> i & 1 == 1 { 0xF0E000 } else { 0x102080 });
        let (ch, fg, bg) = block(dots);
        let filled = match ch { ' ' => [0, 0, 0, 0], '▘' => [1, 0, 0, 0], '▝' => [0, 1, 0, 0], '▀' => [1, 1, 0, 0], '▖' => [0, 0, 1, 0], '▌' => [1, 0, 1, 0], '▞' => [0, 1, 1, 0], '▛' => [1, 1, 1, 0], other => panic!("{other}") };
        assert_eq!(filled.map(|f| if f == 1 { fg } else { bg }), dots, "{places:04b}");
    }
    // Four: the two darker ones are one part.
    assert_eq!(block([0x000000, 0xFFFFFF, 0x040404, 0xF9F9F9]), ('▌', 0x020202, 0xFCFCFC));
}

#[test]
fn every_format_gives_the_gains_in_its_tags() {
    let gains = ["title=Quiet", "replaygain_track_gain=-6.02 dB", "REPLAYGAIN_TRACK_PEAK=0.9", "R128_TRACK_GAIN=-2816"];
    let loud = |file: &[u8], levels: Levels| {
        let mut source = Source::open(file, 8 << 20).unwrap();
        let level = Level::of(levels, matches!(source, Source::Opus { .. }), |name| source.tag(name));
        let mut stream = Stream::new(48_000, 8 << 20);
        stream.begin(source.rate()).unwrap();
        while stream.feed(&mut source, &[level]) {}
        let middle = &stream.pcm[stream.pcm.len() / 4..stream.pcm.len() / 2];
        (level.text(), middle.iter().step_by(2).map(|&s| (s as f64).powi(2)).sum::<f64>().sqrt())
    };
    // An ID3v2.4 tag of user text frames in UTF-8 before the MP3, whose own tag then follows it.
    let mut frames = Vec::new();
    for pair in ["replaygain_track_gain\0-6.02 dB", "REPLAYGAIN_TRACK_PEAK\00.9"] {
        frames.extend_from_slice(b"TXXX");
        frames.extend_from_slice(&[0, 0, 0, pair.len() as u8 + 1, 0, 0, 3]);
        frames.extend_from_slice(pair.as_bytes());
    }
    let mut mp3 = [&b"ID3\x04\0\0\0\0\0"[..], &[frames.len() as u8], &frames].concat();
    mp3.extend_from_slice(&std::fs::read("tests/data/mp3/play_tone.mp3").unwrap());
    for (name, file) in [("vorbis", with_comments("tests/data/vorbis/play_tone.ogg", b"\x03vorbis", &gains)), ("opus", with_comments("tests/data/opus/play_tone.opus", b"OpusTags", &gains)), ("mp3", mp3)] {
        let ((none, full), (text, half)) = (loud(&file, Levels::Off), loud(&file, Levels::Track));
        assert_eq!((none.as_str(), text.as_str()), ("", "-6.0 dB"), "{name}");
        // R128's -11 dB is ReplayGain's -6.00, not -6.02.
        let wanted = 10f64.powf(if name == "opus" { -6.0 } else { -6.02 } / 20.0);
        assert!((half / full - wanted).abs() < 0.0005, "{name}: {}", half / full);
    }
    // Without them nothing changes.
    let plain = std::fs::read("tests/data/flac/play_tone.flac").unwrap();
    assert!(loud(&plain, Levels::Album) == loud(&plain, Levels::Off));
}
