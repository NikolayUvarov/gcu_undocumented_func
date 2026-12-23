//! play's sources (268-APP-0255) on the host: WAV of each sample format read to the same 24-bit samples, chunks
//! skipped and a cut-short data chunk cut to whole frames, refusals named; FLAC read through mind::flac and MP3 through
//! mind::mp3 (268-APP-0256, its delay and padding trimmed), Ogg Vorbis through mind::vorbis (268-APP-0257, trimmed by its
//! granule positions) and Ogg Opus through mind::opus (268-APP-0258, its pre-skip dropped) to the samples the decoder
//! gives; more channels mixed to stereo without clipping; seeking in each.
extern crate alloc;

// source.rs names libmind as `mind`: here that is this crate, which holds libmind's flac.rs, mp3.rs, ogg.rs, opus.rs and
// vorbis.rs.
extern crate self as mind;

#[allow(dead_code)]
#[path = "../libmind/src/flac.rs"]
mod flac;
#[allow(dead_code)]
#[path = "../libmind/src/mp3.rs"]
mod mp3;
#[allow(dead_code)]
#[path = "../libmind/src/ogg.rs"]
mod ogg;
#[allow(dead_code)]
#[path = "../libmind/src/opus.rs"]
mod opus;
#[allow(dead_code)]
#[path = "../libmind/src/vorbis.rs"]
mod vorbis;

#[path = "../play/src/source.rs"]
mod source;

use source::{clock, float24, stereo, Refusal, Source, LIMIT};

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
