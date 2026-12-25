//! mind::opus (268-APP-0258) on the host: Ogg Opus files of each mode decoded to what libopus decodes (SILK to the
//! same samples, CELT and hybrid within a few steps of its floating-point output); packets of several frames
//! decoded as their frames; broken packets and headers refused; the output gain, the comments, seeking, and
//! damaged files decoded without a panic.
extern crate alloc;

#[allow(dead_code)]
#[path = "../libmind/src/flac.rs"]
mod flac;
#[allow(dead_code)]
#[path = "../libmind/src/ogg.rs"]
mod ogg;
#[allow(dead_code)]
#[path = "../libmind/src/opus.rs"]
mod opus;
#[allow(dead_code)]
#[path = "../libmind/src/resample.rs"]
mod resample;

use opus::ogg::{Decoder, Error};

/// Files with a reference by libopus through FFmpeg: (name, channels, the largest difference allowed in 16-bit steps).
const CORPUS: &[(&str, usize, i32)] = &[
    ("celt48s", 2, 24),
    ("celt48s_2ms5", 2, 32),
    ("silk8m", 1, 0),
    ("silk16m_60ms", 1, 0),
    ("hybrid48s", 2, 4),
    ("surround51", 6, 32),
];
const QUOTA: usize = 4 << 20;

// Run from the repository's root, as scripts/host_tests.sh runs the tests.
fn file(name: &str) -> Vec<u8> { std::fs::read(format!("tests/data/opus/{name}")).unwrap() }

/// Every sample from the stream's start to its end, by channel, as 24 bits.
fn decode_all(decoder: &mut Decoder) -> Vec<Vec<i32>> {
    let channels = decoder.info().channels as usize;
    let (skip, total) = (decoder.info().skip as u64, decoder.info().total);
    let mut out = vec![Vec::new(); channels];
    while let Some(block) = decoder.next_block() {
        for i in 0..block.samples {
            let at = block.first + i as u64;
            if at < skip || at >= skip + total { continue; }
            for (c, samples) in out.iter_mut().enumerate() { samples.push(decoder.sample(i, c)); }
        }
    }
    out
}

fn reference(name: &str) -> Vec<Vec<i32>> {
    let bytes = file(&format!("{name}.ref.flac"));
    let mut decoder = flac::Decoder::new(&bytes, QUOTA).unwrap();
    assert_eq!((decoder.info().bits, decoder.info().rate), (16, 48_000));
    let mut out = vec![Vec::new(); decoder.info().channels as usize];
    while decoder.next_frame().is_some() {
        for (c, samples) in out.iter_mut().enumerate() { samples.extend_from_slice(decoder.samples(c)); }
    }
    out
}

/// The audio packets of an Ogg Opus file, the two headers left out.
fn packets(bytes: &[u8]) -> Vec<Vec<u8>> {
    let first = ogg::find(bytes, 0).unwrap();
    let mut walk = ogg::Packets::new(first.serial, first.at, 1 << 16);
    let mut out = Vec::new();
    let mut data = Vec::new();
    while walk.next(bytes, Some(&mut data)).is_some() { out.push(data.clone()); }
    out.split_off(2)
}

/// The file with its identification header's byte `at` (counted from "OpusHead") set to `value`, its CRC made again.
fn patch_head(bytes: &[u8], at: usize, value: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let page = ogg::page(bytes, 0).unwrap();
    let (body, end) = (27 + page.lacing.len(), page.end());
    out[body + at..body + at + value.len()].copy_from_slice(value);
    out[22..26].fill(0);
    let crc = ogg::crc32(0, &out[..end]);
    out[22..26].copy_from_slice(&crc.to_le_bytes());
    out
}

#[test]
fn files_of_each_mode_decode_to_what_libopus_gives() {
    for &(name, channels, most) in CORPUS {
        let bytes = file(&format!("{name}.opus"));
        let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
        assert_eq!(decoder.info().channels as usize, channels, "{name}");
        let ours = decode_all(&mut decoder);
        let theirs = reference(name);
        assert_eq!(ours.len(), theirs.len(), "{name}");
        let (mut worst, mut signal, mut noise) = (0, 0f64, 0f64);
        for (o, t) in ours.iter().zip(&theirs) {
            assert_eq!(o.len(), t.len(), "{name}: the length FFmpeg trims to");
            for (&a, &b) in o.iter().zip(t) {
                assert_eq!(a & 0xFF, 0, "{name}: 16-bit samples at gain 0");
                let d = (a >> 8) - b;
                worst = worst.max(d.abs());
                signal += (b as f64).powi(2);
                noise += (d as f64).powi(2);
            }
        }
        assert!(worst <= most, "{name}: {worst} steps apart");
        assert!(noise == 0.0 || 10.0 * (signal / noise).log10() > 60.0, "{name}: signal to noise");
        assert_eq!((decoder.skipped, decoder.lost(), decoder.junk()), (0, 0, 0), "{name}");
    }
}

#[test]
fn packets_of_several_frames_decode_as_their_frames() {
    // Constant bit rate CELT, 10 ms frames of 80 bytes: one byte of TOC and 79 of frame.
    let frames = packets(&file("cbr48s.opus"));
    assert!(frames.len() >= 9 && frames.iter().all(|f| f.len() == 80 && f[0] == 0xF4));
    let toc = frames[0][0];
    let body = |k: usize| &frames[k][1..];
    let join = |head: &[u8], k: usize, n: usize, tail: &[u8]| -> Vec<u8> {
        let mut p = head.to_vec();
        for i in 0..n { p.extend_from_slice(body(k + i)); }
        p.extend_from_slice(tail);
        p
    };
    let cases: Vec<(&str, Vec<u8>, usize)> = vec![
        ("code 1", join(&[toc | 1], 0, 2, &[]), 2),
        ("code 2", join(&[toc | 2, 79], 2, 2, &[]), 2),
        ("code 3, one size", join(&[toc | 3, 3], 4, 3, &[]), 3),
        ("code 3, sizes given", join(&[toc | 3, 0x80 | 2, 79], 0, 2, &[]), 2),
        ("code 3, padded", join(&[toc | 3, 0x40 | 2, 3], 2, 2, &[7, 7, 7]), 2),
        ("code 3, padded past 254", join(&[toc | 3, 0x40 | 0x80 | 2, 255, 10, 79], 5, 2, &[0; 264]), 2),
    ];
    let mut pcm = vec![0i16; opus::MAX_PACKET * 2];
    let mut one = vec![0i16; opus::MAX_PACKET * 2];
    for (what, packet, count) in cases {
        let first = match what { "code 1" | "code 3, sizes given" => 0, "code 2" | "code 3, padded" => 2, "code 3, one size" => 4, _ => 5 };
        assert_eq!(opus::packet_samples(&packet), Ok(count * 480), "{what}");
        let mut whole = opus::Decoder::new(2);
        let mut apart = opus::Decoder::new(2);
        assert_eq!(whole.decode(Some(&packet), &mut pcm, opus::MAX_PACKET), Ok(count * 480), "{what}");
        for i in 0..count {
            assert_eq!(apart.decode(Some(&frames[first + i]), &mut one[i * 960..], 480), Ok(480), "{what}");
        }
        assert_eq!(pcm[..count * 960], one[..count * 960], "{what}");
        assert_eq!(whole.range_final, apart.range_final, "{what}: the last frame's final range");
        assert_ne!(whole.range_final, 0, "{what}");
    }
}

#[test]
fn broken_packets_are_refused() {
    let frame = &packets(&file("cbr48s.opus"))[0];
    let toc = frame[0];
    let mut decoder = opus::Decoder::new(2);
    let mut pcm = vec![0i16; opus::MAX_PACKET * 2];
    let with = |head: &[u8], tail_len: usize| -> Vec<u8> {
        let mut p = head.to_vec();
        p.extend(frame[1..].iter().cycle().take(tail_len));
        p
    };
    let bad = Err(opus::Error::InvalidPacket);
    for (what, packet) in [
        ("code 1 of an odd length", with(&[toc | 1], 157)),
        ("code 2 with a size past the end", with(&[toc | 2, 200], 79)),
        ("code 3 of no frames", with(&[toc | 3, 0], 79)),
        ("code 3 longer than 120 ms", with(&[toc | 3, 13], 13 * 79)),
        ("code 3 of one size that does not divide", with(&[toc | 3, 3], 80)),
        ("code 3 padded past the end", with(&[toc | 3, 0x40 | 1, 200], 79)),
        ("code 3 with sizes past the end", with(&[toc | 3, 0x80 | 3, 79, 250], 160)),
        ("a frame over 1275 bytes", with(&[toc], 1276)),
        ("code 3 cut after its TOC", vec![toc | 3]),
    ] {
        assert_eq!(decoder.decode(Some(&packet), &mut pcm, opus::MAX_PACKET), bad, "{what}");
    }
    assert_eq!(opus::packet_samples(&[]), bad);
    assert_eq!(opus::packet_samples(&[toc | 3, 0]), bad);
    assert_eq!(opus::packet_samples(&[toc | 3, 13]), bad);
    // Three frames of 10 ms into room for two; a loss concealed for one frame of the last packet's size, as RFC
    // 6716's decoder does; an empty packet is a loss.
    assert_eq!(decoder.decode(Some(&with(&[toc | 3, 3], 3 * 79)), &mut pcm, 960), Err(opus::Error::BufferTooSmall));
    assert_eq!(decoder.decode(Some(frame), &mut pcm, 480), Ok(480));
    assert_eq!(decoder.decode(None, &mut pcm, 960), Ok(480));
    assert_eq!(decoder.decode(Some(&[]), &mut pcm, 480), Ok(480));
    assert_eq!(decoder.decode(Some(frame), &mut pcm, 480), Ok(480));
}

#[test]
fn headers_are_read_and_refusals_named() {
    let bytes = file("surround51.opus");
    let info = *Decoder::new(&bytes, QUOTA).unwrap().info();
    assert_eq!((info.channels, info.input_rate, info.gain, info.skip), (6, 48_000, 0, 312));
    assert_eq!(info.total, 9600, "0.2 s at 48 kHz");
    assert_eq!(Decoder::new(b"ID3 nothing", QUOTA).err(), Some(Error::NotOgg));
    assert_eq!(Decoder::new(&std::fs::read("tests/data/vorbis/v8m_q0.ogg").unwrap(), QUOTA).err(), Some(Error::Codec));
    let stereo = file("celt48s.opus");
    assert_eq!(Decoder::new(&patch_head(&stereo, 8, &[0x10]), QUOTA).err(), Some(Error::Damaged), "version 16");
    assert_eq!(Decoder::new(&patch_head(&stereo, 8, &[0x0F]), QUOTA).map(|_| ()), Ok(()), "a later version 0 revision");
    assert_eq!(Decoder::new(&patch_head(&stereo, 9, &[3]), QUOTA).err(), Some(Error::Damaged), "3 channels in family 0");
    assert_eq!(Decoder::new(&patch_head(&stereo, 9, &[0]), QUOTA).err(), Some(Error::Damaged), "no channels");
    for family in [2, 3, 255] {
        assert_eq!(Decoder::new(&patch_head(&stereo, 18, &[family]), QUOTA).err(), Some(Error::Mapping), "family {family}");
    }
    // Family 1 with a stream the mapping names that is not there.
    assert_eq!(Decoder::new(&patch_head(&bytes, 21, &[9]), QUOTA).err(), Some(Error::Damaged));
    // The decoder's memory is the quota's: just under it, the file is refused.
    assert_eq!(Decoder::new(&bytes, info.memory - 1).err(), Some(Error::TooLarge));
    assert!(info.memory < 1 << 20, "{} bytes", info.memory);
    let tagged = file("tagged.opus");
    let decoder = Decoder::new(&tagged, QUOTA).unwrap();
    assert_eq!((decoder.info().channels, decoder.info().input_rate), (1, 24_000));
    assert_eq!(decoder.tag("title").as_deref(), Some("Тон 440"));
    assert_eq!(decoder.tag("ARTIST").as_deref(), Some("MIND Core"));
    assert_eq!(decoder.tag("Album").as_deref(), Some("Album one"));
    assert_eq!(decoder.tag("GENRE"), None);
    assert_eq!(Error::Mapping.describe(), "its Opus channel mapping is not 0 or 1 (ambisonics or unnamed channels), which is not read");
}

#[test]
fn the_output_gain_scales_the_samples() {
    let bytes = file("celt48s.opus");
    let plain = decode_all(&mut Decoder::new(&bytes, QUOTA).unwrap());
    for gain in [-1541i16, 600, -32768, 256 * 30] {
        let patched = patch_head(&bytes, 16, &gain.to_le_bytes());
        let mut decoder = Decoder::new(&patched, QUOTA).unwrap();
        assert_eq!(decoder.info().gain, gain);
        let gained = decode_all(&mut decoder);
        let factor = 10f64.powf(gain as f64 / 5120.0);
        for (p, g) in plain.iter().zip(&gained) {
            for (&a, &b) in p.iter().zip(g) {
                let want = (a as f64 * factor).clamp(-8_388_608.0, 8_388_607.0);
                assert!((b as f64 - want).abs() <= 1.0 + want.abs() * 1e-6, "gain {gain}: {a} became {b}, not {want}");
            }
        }
    }
}

#[test]
fn a_seek_lands_on_its_target() {
    for &(name, channels, _) in CORPUS {
        let bytes = file(&format!("{name}.opus"));
        let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
        let (skip, total) = (decoder.info().skip as u64, decoder.info().total);
        let all = decode_all(&mut decoder);
        for target in [0, 1, total / 3 + 17, total / 2 + 1000, total - 5] {
            let block = decoder.seek(skip + target).unwrap();
            assert!(block.first <= skip + target && skip + target < block.first + block.samples as u64, "{name} at {target}");
            let at = (skip + target - block.first) as usize;
            let n = (block.samples - at).min((total - target) as usize);
            let mut worst = 0;
            for c in 0..channels {
                for i in 0..n { worst = worst.max((decoder.sample(at + i, c) - all[c][target as usize + i]).abs() >> 8); }
            }
            // Within 80 ms of the start the seek decodes from the start. Elsewhere the decoder starts afresh from 80 to
            // 180 ms before (these files' pages hold 100 ms): CELT's band energies, predicted from the frame before, and SILK's long-term prediction
            // take longer than that to settle, as in libopus (the tests below).
            if skip + target <= 3840 { assert_eq!(worst, 0, "{name} at {target}"); }
            // The block after the target's follows in order.
            let next = decoder.next_block();
            if block.first + block.samples as u64 >= skip + total { continue; }
            assert_eq!(next.map(|b| b.first), Some(block.first + block.samples as u64), "{name} at {target}");
        }
        assert_eq!(decoder.seek(skip + total + 6000), None);
        assert_eq!(decoder.next_block(), None);
    }
}

#[test]
fn a_seek_from_further_back_settles_celt() {
    // The target 80 ms after a page's start less a sample: decoded from the page before, 180 ms back.
    let bytes = file("celt48s.opus");
    let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
    let skip = decoder.info().skip as u64;
    let all = decode_all(&mut decoder);
    let target = 2 * 4800 + 3839 - skip;
    let block = decoder.seek(skip + target).unwrap();
    let at = (skip + target - block.first) as usize;
    let mut worst = 0;
    for c in 0..2 {
        for i in 0..block.samples - at { worst = worst.max((decoder.sample(at + i, c) - all[c][target as usize + i]).abs() >> 8); }
    }
    assert!(worst <= 64, "{worst} steps apart");
}

#[test]
fn a_seek_in_voice_converges_once_the_voice_pauses() {
    // SILK's long-term prediction starts from silence after a reset: 80 ms does not settle a voiced stretch, which
    // libopus decodes the same way from the same page; the samples agree from the pause on.
    let bytes = file("silk16m_60ms.opus");
    let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
    let skip = decoder.info().skip as u64;
    let all = decode_all(&mut decoder);
    let mut block = decoder.seek(skip + 10_000).unwrap();
    let mut got = Vec::new();
    loop {
        for i in 0..block.samples {
            let at = block.first + i as u64;
            if at >= skip + 10_000 && at < skip + all[0].len() as u64 { got.push(decoder.sample(i, 0)); }
        }
        match decoder.next_block() { Some(b) => block = b, None => break }
    }
    assert_eq!(got.len(), all[0].len() - 10_000);
    let first_apart = got.iter().zip(&all[0][10_000..]).rposition(|(a, b)| a != b).unwrap();
    assert!(first_apart > 480 && first_apart < 6000, "agree from {first_apart}");
}

#[test]
fn damaged_files_decode_without_a_panic() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for &(name, _, _) in CORPUS.iter().chain(&[("tagged", 1, 0), ("play_tone", 2, 0)]) {
        let bytes = file(&format!("{name}.opus"));
        for round in 0..24 {
            let mut damaged = bytes.clone();
            for _ in 0..1 + next() % 12 {
                let i = 200 + (next() as usize) % (damaged.len() - 200);
                damaged[i] ^= 1 << (next() % 8);
            }
            // Half the rounds put the pages' CRCs right, so that the damage reaches the decoder.
            if round % 2 == 0 {
                let mut at = 0;
                while let Some(page) = ogg::find(&damaged.clone(), at) {
                    let (start, end) = (page.at, page.end());
                    damaged[start + 22..start + 26].fill(0);
                    let crc = ogg::crc32(0, &damaged[start..end]);
                    damaged[start + 22..start + 26].copy_from_slice(&crc.to_le_bytes());
                    at = end;
                }
            }
            if round % 3 == 0 { damaged.truncate(damaged.len() * 2 / 3); }
            let Ok(mut decoder) = Decoder::new(&damaged, QUOTA) else { continue };
            let channels = decoder.info().channels as usize;
            let mut position = 0;
            while let Some(block) = decoder.next_block() {
                assert_eq!(block.first, position, "{name} round {round}");
                position += block.samples as u64;
                for c in 0..channels { let _ = decoder.sample(block.samples - 1, c); }
            }
            let total = decoder.info().total;
            if total > 10 { let _ = decoder.seek(total / 2); }
        }
    }
}
