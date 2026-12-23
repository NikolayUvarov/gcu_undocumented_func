//! `mind::flac` (268-APP-0253) on a corpus made by FFmpeg 6.1.1's encoder (`tests/data/flac/make.sh`): every file
//! decodes to the samples whose MD5 its STREAMINFO holds, the encoder's hash of its input. Tags and the cover are read,
//! seeking lands on the frame that holds a sample, a damaged frame is skipped and counted, and malformed or truncated
//! streams are refused or cut short, never a panic.
extern crate alloc;

#[path = "../libmind/src/flac.rs"]
mod flac;

use flac::{Block, Decoder, Error};

const CORPUS: &[&str] = &[
    "mono16_fixed", "stereo16_mid_side", "stereo16_left_side", "stereo16_right_side", "stereo16_indep_none", "stereo24_96k_lpc32",
    "stereo32", "six16", "wasted16", "rate11025_frame1000", "rate12000_frame192", "rate8000_frame256", "tagged", "play_tone",
];
const QUOTA: usize = 1 << 20;

// Run from the repository's root, as scripts/host_tests.sh runs the tests.
fn file(name: &str) -> Vec<u8> { std::fs::read(format!("tests/data/flac/{name}.flac")).unwrap() }

// RFC 1321.
fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 { message.push(0); }
    message.extend_from_slice(&((data.len() as u64) * 8).to_le_bytes());
    let mut state = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476];
    for chunk in message.chunks(64) {
        let m: Vec<u32> = chunk.chunks(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect();
        let [mut a, mut b, mut c, mut d] = state;
        for i in 0..64 {
            let (f, g) = match i / 16 { 0 => ((b & c) | (!b & d), i), 1 => ((d & b) | (!d & c), (5 * i + 1) % 16), 2 => (b ^ c ^ d, (3 * i + 5) % 16), _ => (c ^ (b | !d), (7 * i) % 16) };
            let rotated = a.wrapping_add(f).wrapping_add(k[i]).wrapping_add(m[g]).rotate_left(S[i]);
            (a, d, c, b) = (d, c, b, b.wrapping_add(rotated));
        }
        for (s, v) in state.iter_mut().zip([a, b, c, d]) { *s = s.wrapping_add(v); }
    }
    let mut out = [0u8; 16];
    for (i, s) in state.iter().enumerate() { out[i * 4..i * 4 + 4].copy_from_slice(&s.to_le_bytes()); }
    out
}

// The samples of the frames left, interleaved as FLAC's MD5 takes them: little-endian, in whole bytes of the width.
fn rest(decoder: &mut Decoder) -> (Vec<u8>, Vec<Block>) {
    let info = *decoder.info();
    let width = (info.bits as usize).div_ceil(8);
    let (mut bytes, mut blocks) = (Vec::new(), Vec::new());
    while let Some(block) = decoder.next_frame() {
        append(decoder, block, width, &mut bytes);
        blocks.push(block);
    }
    (bytes, blocks)
}

fn append(decoder: &Decoder, block: Block, width: usize, bytes: &mut Vec<u8>) {
    for i in 0..block.samples { for channel in 0..decoder.info().channels as usize { bytes.extend_from_slice(&decoder.samples(channel)[i].to_le_bytes()[..width]); } }
}

#[test]
fn md5_is_rfc_1321s() {
    assert_eq!(md5(b""), [0xd4, 0x1d, 0x8c, 0xd9, 0x8f, 0x00, 0xb2, 0x04, 0xe9, 0x80, 0x09, 0x98, 0xec, 0xf8, 0x42, 0x7e]);
    assert_eq!(md5(b"The quick brown fox jumps over the lazy dog")[..4], [0x9e, 0x10, 0x7d, 0x9d]);
}

#[test]
fn every_file_decodes_to_its_streaminfo_md5() {
    for name in CORPUS {
        let bytes = file(name);
        let mut decoder = Decoder::new(&bytes, QUOTA).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let info = *decoder.info();
        let (pcm, blocks) = rest(&mut decoder);
        assert_eq!((decoder.skipped, decoder.junk), (0, 0), "{name}");
        assert_eq!(pcm.len() as u64, info.total * info.channels as u64 * (info.bits as u64).div_ceil(8), "{name}");
        assert_eq!(md5(&pcm), info.md5, "{name}: the decoded samples' MD5");
        let mut next = 0;
        for block in &blocks { assert_eq!((block.first, block.rate, block.bits), (next, info.rate, info.bits), "{name}"); next += block.samples as u64; }
    }
}

#[test]
fn the_corpus_covers_what_it_says() {
    let shape = |name| { let bytes = file(name); let d = Decoder::new(&bytes, QUOTA).unwrap(); let i = *d.info(); (i.rate, i.channels, i.bits, i.max_block) };
    assert_eq!(shape("stereo32"), (44_100, 2, 32, 1152));
    assert_eq!(shape("stereo24_96k_lpc32"), (96_000, 2, 24, 2048));
    assert_eq!(shape("six16"), (48_000, 6, 16, 1152));
    assert_eq!(shape("rate11025_frame1000"), (11_025, 1, 16, 1000));
    assert_eq!(shape("rate12000_frame192"), (12_000, 1, 16, 192));
}

#[test]
fn tags_and_the_cover_are_read() {
    let bytes = file("tagged");
    let decoder = Decoder::new(&bytes, QUOTA).unwrap();
    assert_eq!(decoder.comment("title"), Some("Тон 440"));
    assert_eq!(decoder.comment("ARTIST"), Some("MIND Core"));
    assert_eq!(decoder.comment("album"), None);
    let cover = decoder.picture().expect("the cover");
    assert_eq!((cover.kind, cover.mime, cover.width, cover.height), (3, &b"image/png"[..], 8, 8));
    assert_eq!(&cover.data[..8], b"\x89PNG\r\n\x1a\n");
    assert!(Decoder::new(&file("mono16_fixed"), QUOTA).unwrap().picture().is_none());
}

#[test]
fn seeking_lands_on_the_frame_that_holds_the_sample() {
    for name in ["stereo16_mid_side", "stereo24_96k_lpc32", "rate12000_frame192"] {
        let bytes = file(name);
        let mut whole = Decoder::new(&bytes, QUOTA).unwrap();
        let info = *whole.info();
        let width = (info.bits as usize).div_ceil(8);
        let (pcm, blocks) = rest(&mut whole);
        let frame_bytes = width * info.channels as usize;
        for target in [0, 1, info.total / 3, info.total / 2 + 7, info.total - 1] {
            let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
            let block = decoder.seek(target).unwrap_or_else(|| panic!("{name}: {target}"));
            let expected = blocks.iter().find(|b| b.first <= target && target < b.first + b.samples as u64).unwrap();
            assert_eq!(block, *expected, "{name}: {target}");
            let mut got = Vec::new();
            append(&decoder, block, width, &mut got);
            let (later, _) = rest(&mut decoder);
            got.extend(later);
            assert_eq!(got, pcm[block.first as usize * frame_bytes..], "{name}: the samples from {target} on");
        }
        assert_eq!(Decoder::new(&bytes, QUOTA).unwrap().seek(info.total), None, "{name}: past the end");
    }
}

#[test]
fn an_id3v2_tag_before_the_stream_is_passed() {
    let bytes = file("rate8000_frame256");
    let mut tagged = b"ID3\x04\x00\x00\x00\x00\x00\x0aTIT2 body.".to_vec();
    tagged.extend_from_slice(&bytes);
    let mut decoder = Decoder::new(&tagged, QUOTA).unwrap();
    let info = *decoder.info();
    assert_eq!(md5(&rest(&mut decoder).0), info.md5);
}

#[test]
fn a_damaged_frame_is_skipped_and_counted() {
    let bytes = file("stereo16_mid_side");
    let mut clean = Decoder::new(&bytes, QUOTA).unwrap();
    let (pcm, blocks) = rest(&mut clean);
    let mut damaged = bytes.clone();
    damaged[bytes.len() / 2] ^= 0x10;
    let mut decoder = Decoder::new(&damaged, QUOTA).unwrap();
    let (got, got_blocks) = rest(&mut decoder);
    assert_eq!(decoder.skipped, 1);
    let lost: Vec<&Block> = blocks.iter().filter(|b| !got_blocks.contains(b)).collect();
    assert_eq!((lost.len(), got_blocks.len()), (1, blocks.len() - 1));
    let frame_bytes = 2 * 2;
    let (from, to) = (lost[0].first as usize * frame_bytes, (lost[0].first as usize + lost[0].samples) * frame_bytes);
    assert_eq!(got[..from], pcm[..from], "the frames before");
    assert_eq!(got[from..], pcm[to..], "the frames after");
}

#[test]
fn malformed_streams_are_refused() {
    let bytes = file("rate12000_frame192");
    assert_eq!(Decoder::new(b"RIFF\0\0\0\0WAVE", QUOTA).err(), Some(Error::NotFlac));
    assert_eq!(Error::NotFlac.describe(), "not a FLAC stream");
    assert_eq!(Decoder::new(&bytes, 1000).err(), Some(Error::TooLarge));
    let mut no_info = bytes.clone();
    no_info[4] = 0x04; // STREAMINFO's block named a comment block
    assert_eq!(Decoder::new(&no_info, QUOTA).err(), Some(Error::Metadata));
    let mut long = bytes.clone();
    long[5] = 0xFF; // STREAMINFO longer than the file
    assert_eq!(Decoder::new(&long, QUOTA).err(), Some(Error::Metadata));
    let mut small = bytes.clone();
    small[9] = 8; // the smallest block under 16 samples
    assert_eq!(Decoder::new(&small, QUOTA).err(), Some(Error::Metadata));
}

#[test]
fn every_truncation_ends_quietly() {
    let bytes = file("rate12000_frame192");
    let total = Decoder::new(&bytes, QUOTA).unwrap().info().total;
    for length in 0..bytes.len() {
        let Ok(mut decoder) = Decoder::new(&bytes[..length], QUOTA) else { continue };
        let (pcm, _) = rest(&mut decoder);
        assert!(pcm.len() as u64 <= total * 2);
        assert!(decoder.skipped <= 1, "length {length}: only the cut frame is lost");
    }
}

#[test]
fn random_damage_never_panics() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
    for name in ["stereo16_mid_side", "stereo24_96k_lpc32", "stereo32", "six16", "wasted16"] {
        let bytes = file(name);
        let total = Decoder::new(&bytes, QUOTA).unwrap().info().total;
        for _ in 0..300 {
            let mut damaged = bytes.clone();
            for _ in 0..1 + next() % 8 { let at = (next() as usize) % damaged.len(); damaged[at] = next() as u8; }
            let Ok(mut decoder) = Decoder::new(&damaged, QUOTA) else { continue };
            let channels = decoder.info().channels as u64;
            let mut samples = 0u64;
            while let Some(block) = decoder.next_frame() { samples += block.samples as u64; }
            assert!(samples <= total + 65_535 * channels, "{name}");
            let _ = decoder.seek(next() % (total + 10));
        }
    }
}
