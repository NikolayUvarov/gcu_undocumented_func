//! `mind::mp3` (268-APP-0256) on a corpus made by FFmpeg 6.1.1's LAME and shine encoders (`tests/data/mp3/make.sh`):
//! every file decodes, after the gapless trim its Info tag gives, to FFmpeg's floating-point decoder's samples within a
//! few 24-bit steps. CRC-protected frames are checked and a bad one is silence; tags are read; seeking lands on the frame
//! that holds a sample; damaged, truncated and foreign streams are refused or cut short, never a panic.
extern crate alloc;

#[path = "../libmind/src/mp3.rs"]
mod mp3;
#[path = "../libmind/src/flac.rs"]
mod flac;

use mp3::{Decoder, Error};

/// Files with a reference: (name, version, rate, channels, variable bit rate).
const CORPUS: &[(&str, u8, u32, u8, bool)] = &[
    ("m1_44k_joint_128", 1, 44100, 2, false),
    ("m1_48k_stereo_vbr", 1, 48000, 2, true),
    ("m1_32k_mono_64", 1, 32000, 1, false),
    ("shine_44k_stereo_128", 1, 44100, 2, false),
    ("m2_22k_joint_64", 2, 22050, 2, false),
    ("m2_24k_mono_vbr", 2, 24000, 1, true),
    ("m2_16k_stereo_32", 2, 16000, 2, false),
    ("m25_8k_mono_16", 25, 8000, 1, false),
    ("m25_11k_joint_32", 25, 11025, 2, false),
    ("m25_12k_stereo_vbr", 25, 12000, 2, true),
];
const QUOTA: usize = 1 << 20;

// Run from the repository's root, as scripts/host_tests.sh runs the tests.
fn file(name: &str) -> Vec<u8> { std::fs::read(format!("tests/data/mp3/{name}")).unwrap() }

/// Every frame's samples, by channel.
fn decode_all(decoder: &mut Decoder) -> Vec<Vec<i32>> {
    let channels = decoder.info().channels as usize;
    let mut out = vec![Vec::new(); channels];
    while let Some(block) = decoder.next_frame() {
        for (c, samples) in out.iter_mut().enumerate() {
            assert_eq!(decoder.samples(c).len(), block.samples);
            samples.extend_from_slice(decoder.samples(c));
        }
    }
    out
}

fn reference(name: &str) -> Vec<Vec<i32>> {
    let bytes = file(&format!("{name}.ref.flac"));
    let mut decoder = flac::Decoder::new(&bytes, QUOTA).unwrap();
    assert_eq!(decoder.info().bits, 24);
    let channels = decoder.info().channels as usize;
    let mut out = vec![Vec::new(); channels];
    while decoder.next_frame().is_some() {
        for (c, samples) in out.iter_mut().enumerate() { samples.extend_from_slice(decoder.samples(c)); }
    }
    out
}

#[test]
fn decodes_as_ffmpeg_does() {
    for &(name, version, rate, channels, variable) in CORPUS {
        let bytes = file(&format!("{name}.mp3"));
        let mut decoder = Decoder::new(&bytes, QUOTA).unwrap_or_else(|e| panic!("{name}: {}", e.describe()));
        let info = *decoder.info();
        assert_eq!((info.version, info.rate, info.channels, info.variable), (version, rate, channels, variable), "{name}");
        assert_eq!(info.frame, if version == 1 { 1152 } else { 576 }, "{name}");
        let decoded = decode_all(&mut decoder);
        assert_eq!((decoder.skipped, decoder.damaged, decoder.junk), (0, 0, 0), "{name}");
        assert_eq!(decoded[0].len() as u64, info.frames * info.frame as u64, "{name}");
        let wanted = reference(name);
        assert_eq!(wanted.len(), channels as usize, "{name}");
        let (mut squares, mut worst, mut count) = (0f64, 0i64, 0usize);
        for (ours, theirs) in decoded.iter().zip(&wanted) {
            // FFmpeg trims what the Info tag says: our samples from `skip`, `total` of them.
            assert_eq!(theirs.len() as u64, info.total, "{name}: the trimmed length");
            let ours = &ours[info.skip as usize..info.skip as usize + theirs.len()];
            for (&a, &b) in ours.iter().zip(theirs) {
                let difference = a as i64 - b as i64;
                squares += (difference * difference) as f64;
                worst = worst.max(difference.abs());
                count += 1;
            }
        }
        let rms = (squares / count as f64).sqrt();
        println!("{name}: {count} samples, RMS difference {rms:.2}, largest {worst} (24-bit steps)");
        // ISO/IEC 11172-4's full accuracy would allow RMS 73.9 and a largest of 512 such steps.
        assert!(rms < 4.0 && worst <= 64, "{name}: RMS {rms:.2}, largest {worst}");
    }
}

/// A copy of a no-reservoir 128 kbit/s stream at 160 kbit/s with CRCs, the frames' own bytes unchanged; `bad` gets a
/// wrong CRC.
fn protected(bytes: &[u8], bad: Option<usize>) -> Vec<u8> {
    fn crc(mut crc: u16, data: &[u8]) -> u16 {
        for &b in data {
            crc ^= (b as u16) << 8;
            for _ in 0..8 { crc = if crc & 0x8000 != 0 { crc << 1 ^ 0x8005 } else { crc << 1 }; }
        }
        crc
    }
    let (mut out, mut at, mut index) = (Vec::new(), 0, 0);
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xFF || bytes[at + 1] & 0xE0 != 0xE0 { at += 1; continue; }
        assert_eq!(bytes[at + 2] >> 4, 9, "128 kbit/s");
        let length = 144_000 * 128 / 44_100 + ((bytes[at + 2] >> 1) & 1) as usize;
        let side = &bytes[at + 4..at + 36];
        assert_eq!((side[0] as u16) << 1 | (side[1] >> 7) as u16, 0, "main_data_begin");
        let header = [0xFF, bytes[at + 1] & 0xFE, 10 << 4 | (bytes[at + 2] & 0x0C), bytes[at + 3]];
        let mut check = crc(crc(0xFFFF, &header[2..4]), side);
        if bad == Some(index) { check ^= 1; }
        let start = out.len();
        out.extend_from_slice(&header);
        out.extend_from_slice(&check.to_be_bytes());
        out.extend_from_slice(&bytes[at + 4..at + length]);
        out.resize(start + 144_000 * 160 / 44_100, 0);
        at += length;
        index += 1;
    }
    out
}

#[test]
fn crc_protected_frames_are_checked() {
    let plain = file("m1_44k_noreservoir.mp3");
    let mut decoder = Decoder::new(&plain, QUOTA).unwrap();
    // No Info tag: nothing is trimmed.
    assert_eq!((decoder.info().skip, decoder.info().total), (0, decoder.info().frames * 1152));
    let wanted = decode_all(&mut decoder);
    let good = protected(&plain, None);
    let mut decoder = Decoder::new(&good, QUOTA).unwrap();
    assert_eq!(decoder.info().kbps, 160);
    assert_eq!(decode_all(&mut decoder), wanted);
    assert_eq!(decoder.skipped, 0);
    let bad = protected(&plain, Some(5));
    let mut decoder = Decoder::new(&bad, QUOTA).unwrap();
    let got = decode_all(&mut decoder);
    assert_eq!(decoder.skipped, 1);
    // Frame 5 is silence; frame 6 still holds frame 5's half of the overlap; the rest is as before.
    for (ours, theirs) in got.iter().zip(&wanted) {
        for frame in 0..ours.len() / 1152 {
            let span = frame * 1152..frame * 1152 + 1152;
            assert_eq!(ours[span.clone()] == theirs[span], !(5..=6).contains(&frame), "frame {frame}");
        }
    }
}

#[test]
fn tags_are_read() {
    let v23 = file("tagged_v23.mp3");
    let decoder = Decoder::new(&v23, QUOTA).unwrap();
    assert_eq!(decoder.tag("title").as_deref(), Some("Тон 440"));
    assert_eq!(decoder.tag("ARTIST").as_deref(), Some("MIND Core"));
    assert_eq!(decoder.tag("album").as_deref(), Some("Album one"));
    assert_eq!(decoder.tag("genre"), None);
    let v24 = file("tagged_v24.mp3");
    let decoder = Decoder::new(&v24, QUOTA).unwrap();
    assert_eq!((decoder.tag("title").as_deref(), decoder.tag("artist").as_deref()), (Some("Тон 440"), Some("MIND Core")));
    assert_eq!(decoder.tag("album"), None);
    // The ID3v1 tag alone: FFmpeg put the title there as UTF-8.
    let size = v23[6..10].iter().fold(0usize, |v, &b| v << 7 | b as usize);
    let v1 = &v23[10 + size..];
    let decoder = Decoder::new(v1, QUOTA).unwrap();
    assert_eq!((decoder.tag("title").as_deref(), decoder.tag("album").as_deref()), (Some("Тон 440"), Some("Album one")));
    // ID3v2.2's three-letter frames, Latin-1, before the same frames.
    let mut v22 = b"ID3\x02\x00\x00\x00\x00\x00\x1a".to_vec();
    v22.extend_from_slice(b"TT2\x00\x00\x07\x00Caf\xe9 1");
    v22.extend_from_slice(b"TP1\x00\x00\x03\x00Me");
    v22.resize(10 + 0x1a, 0);
    v22.extend_from_slice(v1);
    let decoder = Decoder::new(&v22, QUOTA).unwrap();
    assert_eq!((decoder.tag("title").as_deref(), decoder.tag("artist").as_deref()), (Some("Café 1"), Some("Me")));
    // The ID3v1 album is still found under it.
    assert_eq!(decoder.tag("album").as_deref(), Some("Album one"));
}

#[test]
fn user_text_is_read_by_its_description() {
    let wide = |text: &str, little: bool| -> Vec<u8> {
        let units = std::iter::once(0xFEFF).chain(text.encode_utf16());
        units.flat_map(|u| if little { u.to_le_bytes() } else { u.to_be_bytes() }).collect()
    };
    // Each encoding: Latin-1, UTF-16 with its byte order (both), UTF-16BE without, UTF-8; and a cut-short frame of each.
    let bodies: [Vec<u8>; 5] = [
        b"\x00REPLAYGAIN_TRACK_GAIN\0-6.02 dB".to_vec(),
        [&[1][..], &wide("replaygain_track_gain", true), &[0, 0], &wide("-6.02 dB", true)].concat(),
        [&[1][..], &wide("ReplayGain_Track_Gain", false), &[0, 0], &wide("-6.02 dB", false), &[0, 0]].concat(),
        [&[2][..], &wide("REPLAYGAIN_TRACK_GAIN", false)[2..], &[0, 0], &wide("-6.02 dB", false)[2..]].concat(),
        b"\x03REPLAYGAIN_TRACK_GAIN\0-6.02 dB\0".to_vec(),
    ];
    let plain = file("play_tone.mp3");
    let tagged = |body: &[u8]| {
        let mut frames = b"TXXX\0\0\0\x09\0\0\0Mood\0low".to_vec();
        frames.extend_from_slice(b"TXXX\0\0\0");
        frames.extend_from_slice(&[body.len() as u8, 0, 0]);
        frames.extend_from_slice(body);
        [&b"ID3\x03\0\0\0\0"[..], &[(frames.len() >> 7) as u8, (frames.len() & 0x7F) as u8], &frames, &plain].concat()
    };
    for (i, body) in bodies.iter().enumerate() {
        let bytes = tagged(body);
        let decoder = Decoder::new(&bytes, QUOTA).unwrap();
        assert_eq!(decoder.tag("REPLAYGAIN_TRACK_GAIN").as_deref(), Some("-6.02 dB"), "encoding {i}");
        assert_eq!((decoder.tag("mood").as_deref(), decoder.tag("REPLAYGAIN_ALBUM_GAIN")), (Some("low"), None), "encoding {i}");
        for cut in 0..body.len() { let bytes = tagged(&body[..cut]); let _ = Decoder::new(&bytes, QUOTA).unwrap().tag("REPLAYGAIN_TRACK_GAIN"); }
    }
}

#[test]
fn seeks_land_on_their_frame() {
    for name in ["play_tone.mp3", "m2_22k_joint_64.mp3"] {
        let bytes = file(name);
        let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
        let (frames, size) = (decoder.info().frames, decoder.info().frame as u64);
        let whole = decode_all(&mut decoder);
        for frame in (0..frames).step_by(3).chain([frames - 1]) {
            let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
            let block = decoder.seek(frame * size + size / 2).unwrap();
            assert_eq!((block.first, block.samples), (frame * size, size as usize), "{name}: frame {frame}");
            // Six frames before the target fill the reservoir, the overlap and the filter: the samples are the same.
            let span = (frame * size) as usize..((frame + 1) * size) as usize;
            assert_eq!(decoder.samples(0), &whole[0][span.clone()], "{name}: frame {frame}");
            if let Some(next) = decoder.next_frame() {
                assert_eq!(next.first, (frame + 1) * size);
                let span = span.end..span.end + size as usize;
                assert_eq!(decoder.samples(whole.len() - 1), &whole[whole.len() - 1][span], "{name}: after frame {frame}");
            }
        }
        let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
        assert_eq!(decoder.seek(frames * size), None);
        assert_eq!(decoder.next_frame(), None);
    }
}

#[test]
fn the_test_tone_has_its_levels() {
    let bytes = file("play_tone.mp3");
    let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
    let info = *decoder.info();
    assert_eq!((info.rate, info.channels, info.total), (44100, 2, 66150));
    assert_eq!(decoder.tag("title").as_deref(), Some("Тон 440"));
    let decoded = decode_all(&mut decoder);
    let mut levels = [0f64; 2];
    for ((samples, amplitude), level) in decoded.iter().zip([0.5, 0.25]).zip(levels.iter_mut()) {
        let middle = &samples[info.skip as usize + 4410..info.skip as usize + info.total as usize - 4410];
        *level = (middle.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / middle.len() as f64).sqrt();
        // LAME 3.100 as FFmpeg drives it gives the tone 0.950 of its level, FFmpeg's own decoder agreeing.
        let wanted = 0.950 * amplitude / 2f64.sqrt() * (1 << 23) as f64;
        assert!((*level / wanted - 1.0).abs() < 0.01, "RMS {level:.0}, wanted {wanted:.0}");
    }
    assert!((levels[0] / levels[1] - 2.0).abs() < 0.01, "{levels:?}");
}

#[test]
fn damage_is_silence_or_an_end_never_a_panic() {
    let bytes = file("m1_44k_joint_128.mp3");
    let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
    let frames = decoder.info().frames;
    let whole = decode_all(&mut decoder);
    // Cut short anywhere.
    for end in (0..bytes.len()).step_by(151) {
        if let Ok(mut decoder) = Decoder::new(&bytes[..end], QUOTA) {
            let got = decode_all(&mut decoder);
            assert!(got[0].len() <= whole[0].len());
        }
    }
    // A byte changed: closely over the first frames' headers and side information, then anywhere.
    for at in (0..240).step_by(2).chain((240..bytes.len()).step_by(89)) {
        let mut damaged = bytes.clone();
        damaged[at] ^= 0x5A;
        if let Ok(mut decoder) = Decoder::new(&damaged, QUOTA) {
            let _ = decode_all(&mut decoder);
            let _ = decoder.seek(3000);
        }
    }
    // Bytes between frames are passed and counted; the reservoir holds main data alone, so nothing else changes.
    let mut at = 0;
    for _ in 0..5 {
        while !(bytes[at] == 0xFF && bytes[at + 1] & 0xE0 == 0xE0) { at += 1; }
        at += 144_000 * 128 / 44_100 + ((bytes[at + 2] >> 1) & 1) as usize;
    }
    let mut spliced = bytes[..at].to_vec();
    spliced.extend_from_slice(&[0x55; 100]);
    spliced.extend_from_slice(&bytes[at..]);
    let mut decoder = Decoder::new(&spliced, QUOTA).unwrap();
    assert_eq!(decoder.info().frames, frames);
    assert_eq!(decode_all(&mut decoder), whole);
    assert_eq!(decoder.junk, 100);
}

#[test]
fn foreign_streams_are_refused() {
    assert_eq!(Decoder::new(&file("layer2.mp2"), QUOTA).err(), Some(Error::Layer));
    assert_eq!(Decoder::new(b"RIFF\x24\x00\x00\x00WAVEfmt ", QUOTA).err(), Some(Error::NotMp3));
    assert_eq!(Decoder::new(&std::fs::read("tests/data/flac/tagged.flac").unwrap(), QUOTA).err(), Some(Error::NotMp3));
    assert_eq!(Decoder::new(&[], QUOTA).err(), Some(Error::NotMp3));
    let noise: Vec<u8> = (0..20_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    assert_eq!(Decoder::new(&noise, QUOTA).err(), Some(Error::NotMp3));
    // A free-format header: bit rate index 0.
    let mut free = file("m1_44k_noreservoir.mp3");
    let mut at = 0;
    while at + 4 <= free.len() {
        if free[at] == 0xFF && free[at + 1] & 0xE0 == 0xE0 { free[at + 2] &= 0x0F; }
        at += 1;
    }
    assert_eq!(Decoder::new(&free, QUOTA).err(), Some(Error::FreeFormat));
    let bytes = file("play_tone.mp3");
    assert_eq!(Decoder::new(&bytes, mp3::memory() - 1).err(), Some(Error::TooLarge));
    assert!(Decoder::new(&bytes, mp3::memory() + 64).is_ok());
}
