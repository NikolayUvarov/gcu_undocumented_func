//! `mind::ogg` and `mind::vorbis` (268-APP-0257) on a corpus made by FFmpeg 6.1.1's libvorbis and its own encoder
//! (`tests/data/vorbis/make.sh`): every file decodes, trimmed by its granule positions, to the samples of FFmpeg's
//! floating-point decoder within a few 24-bit steps and to its length. Seeking gives the samples of decoding from the
//! start; comments are read; damaged, lost and foreign pages are passed over or refused, never a panic.
extern crate alloc;

#[path = "../libmind/src/ogg.rs"]
mod ogg;
#[path = "../libmind/src/vorbis.rs"]
mod vorbis;
#[path = "../libmind/src/flac.rs"]
mod flac;

use vorbis::{Decoder, Error};

/// Files with a reference by FFmpeg's decoder: (name, rate, channels, short and long block).
const CORPUS: &[(&str, u32, u8, [u32; 2])] = &[
    ("v44s_q3", 44100, 2, [256, 2048]),
    ("v48s_q10", 48000, 2, [256, 2048]),
    ("v44m_qm1", 44100, 1, [256, 2048]),
    ("v8m_q0", 8000, 1, [512, 512]),
    ("v11s_q2", 11025, 2, [512, 512]),
    ("v16s_32k", 16000, 2, [1024, 1024]),
    ("v22s_q5", 22050, 2, [512, 1024]),
    ("v32m_q4", 32000, 1, [256, 2048]),
    ("v96s_q6", 96000, 2, [256, 2048]),
    ("v48_51_q4", 48000, 6, [256, 2048]),
];
const QUOTA: usize = 4 << 20;

// Run from the repository's root, as scripts/host_tests.sh runs the tests.
fn file(name: &str) -> Vec<u8> { std::fs::read(format!("tests/data/vorbis/{name}")).unwrap() }

/// Every block's samples, by channel, and where each block starts.
fn decode_all(decoder: &mut Decoder) -> (Vec<Vec<i32>>, Vec<u64>) {
    let channels = decoder.info().channels as usize;
    let (mut out, mut starts) = (vec![Vec::new(); channels], Vec::new());
    while let Some(block) = decoder.next_block() {
        assert_eq!(block.first, out[0].len() as u64);
        starts.push(block.first);
        for (c, samples) in out.iter_mut().enumerate() {
            assert_eq!(decoder.samples(c).len(), block.samples);
            samples.extend_from_slice(decoder.samples(c));
        }
    }
    (out, starts)
}

fn reference(name: &str, bits: u8) -> Vec<Vec<i32>> {
    let bytes = file(&format!("{name}.ref.flac"));
    let mut decoder = flac::Decoder::new(&bytes, QUOTA).unwrap();
    assert_eq!(decoder.info().bits, bits);
    let channels = decoder.info().channels as usize;
    let mut out = vec![Vec::new(); channels];
    while decoder.next_frame().is_some() {
        for (c, samples) in out.iter_mut().enumerate() { samples.extend_from_slice(decoder.samples(c)); }
    }
    out
}

/// RMS and largest difference of `ours`, trimmed to `skip..skip + total`, from `theirs`, in steps of `theirs`.
fn compare(name: &str, ours: &[Vec<i32>], theirs: &[Vec<i32>], skip: usize, shift: u32) -> (f64, i64) {
    assert_eq!(ours.len(), theirs.len(), "{name}: channels");
    let (mut squares, mut worst, mut count) = (0f64, 0i64, 0usize);
    for (ours, theirs) in ours.iter().zip(theirs) {
        assert_eq!(ours.len(), skip + theirs.len(), "{name}: the trimmed length");
        for (&a, &b) in ours[skip..].iter().zip(theirs) {
            let difference = (a as i64 >> shift) - b as i64;
            squares += (difference * difference) as f64;
            worst = worst.max(difference.abs());
            count += 1;
        }
    }
    ((squares / count as f64).sqrt(), worst)
}

#[test]
fn decodes_as_ffmpeg_does() {
    for &(name, rate, channels, blocks) in CORPUS {
        let bytes = file(&format!("{name}.ogg"));
        let mut decoder = Decoder::new(&bytes, QUOTA).unwrap_or_else(|e| panic!("{name}: {}", e.describe()));
        let info = *decoder.info();
        assert_eq!((info.rate, info.channels, info.blocks), (rate, channels, blocks), "{name}");
        assert!(info.memory < QUOTA / 2, "{name}: {} bytes", info.memory);
        let (decoded, _) = decode_all(&mut decoder);
        assert_eq!((decoder.skipped, decoder.lost(), decoder.junk()), (0, 0, 0), "{name}");
        // The granule positions trim the end: FFmpeg's samples are ours from `skip`, `total` of them.
        let total = info.skip as u64 + info.total;
        let decoded: Vec<Vec<i32>> = decoded.into_iter().map(|c| c[..total as usize].to_vec()).collect();
        let wanted = reference(name, 24);
        assert_eq!(wanted[0].len() as u64, info.total, "{name}: the length");
        let (rms, worst) = compare(name, &decoded, &wanted, info.skip as usize, 0);
        println!("{name}: {} samples a channel, {} bytes, RMS difference {rms:.2}, largest {worst} (24-bit steps)", info.total, info.memory);
        assert!(rms < 1.0 && worst <= 4, "{name}: RMS {rms:.2}, largest {worst}");
    }
}

#[test]
fn ffmpeg_encoder_streams_decode_as_libvorbis_does() {
    // FFmpeg's own encoder's streams: all long blocks. Its decoder's right channel differs from libvorbis' on them,
    // and ours agrees with libvorbis, whose 16-bit output FFmpeg scales by 32767 and truncates.
    let bytes = file("ff44s.ogg");
    let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
    let info = *decoder.info();
    assert_eq!((info.rate, info.channels, info.blocks, info.skip, info.total), (44100, 2, [2048, 2048], 0, 11072));
    let (decoded, _) = decode_all(&mut decoder);
    let scaled: Vec<Vec<i32>> =
        decoded.iter().map(|c| c[..info.total as usize].iter().map(|&s| (s as i64 * 32767 / 32768 / 256) as i32).collect()).collect();
    let (rms, worst) = compare("ff44s", &scaled, &reference("ff44s", 16), 0, 0);
    println!("ff44s: RMS difference {rms:.2}, largest {worst} (16-bit steps)");
    assert!(rms < 0.8 && worst <= 2, "ff44s: RMS {rms:.2}, largest {worst}");
}

#[test]
fn seeks_give_the_samples_of_decoding_from_the_start() {
    for name in ["v44s_q3.ogg", "v8m_q0.ogg", "v48_51_q4.ogg", "v96s_q6.ogg"] {
        let bytes = file(name);
        let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
        let (whole, starts) = decode_all(&mut decoder);
        let length = whole[0].len() as u64;
        let channels = whole.len();
        for target in (0..length).step_by(397).chain([length - 1]) {
            let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
            let block = decoder.seek(target).unwrap_or_else(|| panic!("{name}: {target}"));
            let at = starts.partition_point(|&s| s <= target) - 1;
            assert_eq!(block.first, starts[at], "{name}: {target}");
            assert!(target < block.first + block.samples as u64, "{name}: {target}");
            for c in 0..channels {
                let span = block.first as usize..block.first as usize + block.samples;
                assert_eq!(decoder.samples(c), &whole[c][span], "{name}: {target}, channel {c}");
            }
            if let Some(next) = decoder.next_block() {
                assert_eq!(next.first, block.first + block.samples as u64);
                let span = next.first as usize..next.first as usize + next.samples;
                assert_eq!(decoder.samples(channels - 1), &whole[channels - 1][span], "{name}: after {target}");
            }
        }
        let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
        assert_eq!(decoder.seek(length), None);
        assert_eq!(decoder.next_block(), None);
        // A seek back to the start after the end.
        assert_eq!(decoder.seek(0).map(|b| b.first), Some(0));
    }
}

#[test]
fn comments_are_read() {
    let bytes = file("tagged.ogg");
    let decoder = Decoder::new(&bytes, QUOTA).unwrap();
    assert_eq!(decoder.tag("title").as_deref(), Some("Тон 440"));
    assert_eq!(decoder.tag("ARTIST").as_deref(), Some("MIND Core"));
    assert_eq!(decoder.tag("Album").as_deref(), Some("Album one"));
    assert_eq!(decoder.tag("genre"), None);
    assert_eq!((decoder.info().rate, decoder.info().channels, decoder.info().total), (22050, 1, 2205));
}

#[test]
fn the_test_tone_has_its_levels() {
    let bytes = file("play_tone.ogg");
    let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
    let info = *decoder.info();
    assert_eq!((info.rate, info.channels, info.skip, info.total), (44100, 2, 0, 66150));
    assert_eq!(decoder.tag("title").as_deref(), Some("Тон 440"));
    let (decoded, _) = decode_all(&mut decoder);
    let mut levels = [0f64; 2];
    for ((samples, amplitude), level) in decoded.iter().zip([0.5, 0.25]).zip(levels.iter_mut()) {
        let middle = &samples[4410..info.total as usize - 4410];
        *level = (middle.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / middle.len() as f64).sqrt();
        let wanted = amplitude / 2f64.sqrt() * (1 << 23) as f64;
        assert!((*level / wanted - 1.0).abs() < 0.01, "RMS {level:.0}, wanted {wanted:.0}");
    }
    assert!((levels[0] / levels[1] - 2.0).abs() < 0.01, "{levels:?}");
}

/// The pages of a stream: where each starts and ends.
fn pages(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(p) = ogg::find(bytes, at) {
        out.push((p.at, p.end()));
        at = p.end();
    }
    out
}

/// The page at `at` with its checksum made right again.
fn recheck(bytes: &mut [u8], at: usize) {
    let lacing = bytes[at + 26] as usize;
    let end = at + 27 + lacing + bytes[at + 27..at + 27 + lacing].iter().map(|&l| l as usize).sum::<usize>();
    bytes[at + 22..at + 26].fill(0);
    let crc = ogg::crc32(0, &bytes[at..end]);
    bytes[at + 22..at + 26].copy_from_slice(&crc.to_le_bytes());
}

#[test]
fn granule_positions_trim_the_start_and_end() {
    // Every page's position made 100 smaller: the stream starts 100 samples before its first sample to play, as a
    // stream cut from a longer one does; they are skipped and the end stays where it was.
    let bytes = file("v44s_q3.ogg");
    let info = *Decoder::new(&bytes, QUOTA).unwrap().info();
    let mut earlier = bytes.clone();
    for (at, _) in pages(&bytes).into_iter().skip(2) {
        let granule = i64::from_le_bytes(earlier[at + 6..at + 14].try_into().unwrap());
        earlier[at + 6..at + 14].copy_from_slice(&(granule - 100).to_le_bytes());
        recheck(&mut earlier, at);
    }
    let changed = *Decoder::new(&earlier, QUOTA).unwrap().info();
    assert_eq!((changed.skip, changed.total), (info.skip + 100, info.total - 100));
    // Made larger instead: nothing to skip, and the end is still where the last position puts it.
    let mut later = bytes.clone();
    for (at, _) in pages(&bytes).into_iter().skip(2) {
        let granule = i64::from_le_bytes(later[at + 6..at + 14].try_into().unwrap());
        later[at + 6..at + 14].copy_from_slice(&(granule + 100).to_le_bytes());
        recheck(&mut later, at);
    }
    let changed = *Decoder::new(&later, QUOTA).unwrap().info();
    assert_eq!((changed.skip, changed.total), (info.skip, info.total));
}

#[test]
fn pages_are_checked_and_losses_counted() {
    let bytes = file("v44s_q3.ogg");
    let all = pages(&bytes);
    assert!(all.len() >= 4, "{} pages", all.len());
    let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
    let (whole, _) = decode_all(&mut decoder);
    // A byte changed in an audio page's body: its checksum fails, the page is passed over as junk and lost.
    let (at, end) = all[3];
    let mut damaged = bytes.clone();
    damaged[end - 10] ^= 0x40;
    let mut decoder = Decoder::new(&damaged, QUOTA).unwrap();
    let (got, _) = decode_all(&mut decoder);
    assert_eq!((decoder.lost(), decoder.junk()), (1, end - at));
    assert!(got[0].len() < whole[0].len());
    // The same page taken out: lost again, with nothing left over.
    let mut cut = bytes[..at].to_vec();
    cut.extend_from_slice(&bytes[end..]);
    let mut decoder = Decoder::new(&cut, QUOTA).unwrap();
    let (got, _) = decode_all(&mut decoder);
    assert_eq!((decoder.lost(), decoder.junk()), (1, 0));
    assert!(got[0].len() < whole[0].len());
    // Bytes between pages are passed and counted; nothing else changes.
    let mut spliced = bytes[..at].to_vec();
    spliced.extend_from_slice(&[0x4F; 77]);
    spliced.extend_from_slice(&bytes[at..]);
    let mut decoder = Decoder::new(&spliced, QUOTA).unwrap();
    assert_eq!(decode_all(&mut decoder).0, whole);
    assert_eq!((decoder.lost(), decoder.junk()), (0, 77));
}

#[test]
fn damage_is_passed_over_never_a_panic() {
    for name in ["v44s_q3.ogg", "v48_51_q4.ogg", "v8m_q0.ogg"] {
        let bytes = file(name);
        let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
        let length = decode_all(&mut decoder).0[0].len();
        // Cut short anywhere.
        for end in (0..bytes.len()).step_by(113) {
            if let Ok(mut decoder) = Decoder::new(&bytes[..end], QUOTA) {
                assert!(decode_all(&mut decoder).0[0].len() <= length);
            }
        }
        // A byte changed and its page's checksum made right, so that the damage reaches the decoder: closely over the
        // headers, then anywhere.
        let all = pages(&bytes);
        let setup_end = all[1].1;
        for at in (0..setup_end).step_by(17).chain((setup_end..bytes.len()).step_by(41)) {
            let Some(&(page, _)) = all.iter().rev().find(|&&(start, _)| start + 27 <= at) else { continue };
            for flip in [0x01u8, 0xFF] {
                let mut damaged = bytes.clone();
                damaged[at] ^= flip;
                recheck(&mut damaged, page);
                if let Ok(mut decoder) = Decoder::new(&damaged, QUOTA) {
                    let _ = decode_all(&mut decoder);
                    let _ = decoder.seek(length as u64 / 2);
                    let _ = decoder.next_block();
                }
            }
        }
    }
}

#[test]
fn foreign_streams_are_refused() {
    assert_eq!(Decoder::new(&file("opus.opus"), QUOTA).err(), Some(Error::Opus));
    assert_eq!(Decoder::new(&file("ogg_flac.oga"), QUOTA).err(), Some(Error::Codec));
    assert_eq!(Decoder::new(b"RIFF\x24\x00\x00\x00WAVEfmt ", QUOTA).err(), Some(Error::NotOgg));
    assert_eq!(Decoder::new(&std::fs::read("tests/data/flac/tagged.flac").unwrap(), QUOTA).err(), Some(Error::NotOgg));
    assert_eq!(Decoder::new(&[], QUOTA).err(), Some(Error::NotOgg));
    let noise: Vec<u8> = (0..20_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    assert_eq!(Decoder::new(&noise, QUOTA).err(), Some(Error::NotOgg));
    let bytes = file("tagged.ogg");
    let memory = Decoder::new(&bytes, QUOTA).unwrap().info().memory;
    assert_eq!(Decoder::new(&bytes, memory - 1).err(), Some(Error::TooLarge));
    assert!(Decoder::new(&bytes, memory).is_ok());
    assert!(memory > vorbis::memory());
    // The identification header of a later Vorbis version.
    let mut later = bytes.clone();
    later[28 + 7] = 1;
    recheck(&mut later, 0);
    assert_eq!(Decoder::new(&later, QUOTA).err(), Some(Error::Damaged));
    // The first floor made a floor 0: tagged.ogg's setup header, the third packet, has its type at bit 24722, as the
    // codebooks before it are counted.
    let all = pages(&bytes);
    let (page, _) = all[1];
    let segments = bytes[page + 26] as usize;
    let comment: usize = bytes[page + 27..page + 27 + segments].iter().take_while(|&&l| l == 255).map(|_| 255).sum::<usize>()
        + bytes[page + 27..page + 27 + segments].iter().find(|&&l| l < 255).map(|&l| l as usize).unwrap();
    let bit = (page + 27 + segments + comment) * 8 + 24722;
    let read = |b: &[u8]| (0..16).fold(0u32, |v, i| v | ((b[(bit + i) / 8] >> ((bit + i) % 8) & 1) as u32) << i);
    assert_eq!(read(&bytes), 1, "the first floor's type");
    let mut floor0 = bytes.clone();
    floor0[bit / 8] &= !(1 << (bit % 8));
    assert_eq!(read(&floor0), 0);
    recheck(&mut floor0, page);
    assert_eq!(Decoder::new(&floor0, QUOTA).err(), Some(Error::Floor0));
}
