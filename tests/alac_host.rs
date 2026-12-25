//! `mind::alac` and `mind::mp4` (268-APP-0267) on files of FFmpeg 6.1.1's encoder and of tests/data/alac/make.py, whose
//! packets FFmpeg's decoder reads alike: every file gives the samples that were encoded, bit for bit, in WAV's order of
//! channels; a seek gives what reading through does; tags and the cover are read; a damaged packet is silence and counted;
//! other sound is refused by name, and cut or changed files are refused or cut short, never a panic.
extern crate alloc;

#[path = "../libmind/src/alac.rs"]
mod alac;
#[path = "md5.rs"]
mod md5;
#[path = "../libmind/src/mp4.rs"]
mod mp4;

use alac::{Decoder, Error, Setup};
use md5::md5;

const QUOTA: usize = 1 << 20;

// Run from the repository's root, as scripts/host_tests.sh runs the tests.
fn file(name: &str) -> Vec<u8> {
    ["m4a", "mov"].iter().find_map(|kind| std::fs::read(format!("tests/data/alac/{name}.{kind}")).ok()).unwrap_or_else(|| panic!("no {name}"))
}

// The samples left, a frame after another, in the width they are stored in.
fn rest(decoder: &mut Decoder) -> Vec<i32> {
    let mut out = Vec::new();
    while let Some(block) = decoder.next_block() { append(decoder, block, 0, &mut out); }
    out
}

fn append(decoder: &Decoder, block: alac::Block, from: usize, out: &mut Vec<i32>) {
    for i in from..block.samples { for c in 0..decoder.info().channels as usize { out.push(decoder.samples(c)[i]); } }
}

fn hash(samples: &[i32], bits: u8) -> String {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| (s << (32 - bits)).to_le_bytes()).collect();
    md5(&bytes).iter().map(|b| format!("{b:02x}")).collect()
}

// `bytes` with the only `from` in it made `to`.
fn with(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let places: Vec<usize> = (0..=bytes.len() - from.len()).filter(|&i| bytes[i..].starts_with(from)).collect();
    assert_eq!((places.len(), from.len()), (1, to.len()), "{}", String::from_utf8_lossy(from));
    let mut changed = bytes.to_vec();
    changed[places[0]..places[0] + to.len()].copy_from_slice(to);
    changed
}

#[test]
fn every_file_gives_the_samples_encoded() {
    let sums = std::fs::read_to_string("tests/data/alac/md5.txt").unwrap();
    let mut widths = Vec::new();
    for line in sums.lines() {
        let (want, name) = line.split_once(' ').unwrap();
        let bytes = file(name);
        let mut decoder = Decoder::new(&bytes, QUOTA).unwrap_or_else(|e| panic!("{name}: {}", e.describe()));
        let info = *decoder.info();
        let samples = rest(&mut decoder);
        assert_eq!((hash(&samples, info.bits).as_str(), samples.len() as u64), (want, info.total * info.channels as u64), "{name}");
        assert_eq!(decoder.damaged, 0, "{name}");
        widths.push((info.bits, info.channels));
    }
    for seen in [(16, 1), (16, 2), (20, 2), (24, 2), (32, 2), (16, 3), (16, 4), (16, 5), (16, 6), (16, 7), (16, 8)] { assert!(widths.contains(&seen), "{seen:?}"); }
}

#[test]
fn a_seek_gives_what_reading_through_does() {
    for name in ["stereo16", "stereo20", "mono16_tagged", "five"] {
        let bytes = file(name);
        let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
        let (whole, total, channels) = (rest(&mut decoder), decoder.info().total, decoder.info().channels as usize);
        for at in [total - 1, 0, total / 2, total / 3 + 1, 399, 400, 1023, 1024] {
            let mut got = Vec::new();
            let block = decoder.seek(at).unwrap();
            assert!(block.first <= at && at < block.first + block.samples as u64, "{name} {at}");
            append(&decoder, block, (at - block.first) as usize, &mut got);
            got.extend(rest(&mut decoder));
            assert!(got == whole[at as usize * channels..], "{name} from {at}");
        }
        assert_eq!((decoder.seek(total), decoder.seek(u64::MAX), decoder.next_block()), (None, None, None), "{name}");
    }
}

#[test]
fn tags_and_the_cover_are_read() {
    let (own, theirs) = (file("mono16_tagged"), file("tagged"));
    let own = Decoder::new(&own, QUOTA).unwrap();
    let names = ["TITLE", "ARTIST", "ALBUM", "REPLAYGAIN_TRACK_GAIN", "REPLAYGAIN_ALBUM_GAIN", "REPLAYGAIN_TRACK_PEAK"];
    assert_eq!(names.map(|name| own.tag(name)), [Some("Тон 440"), Some("MIND Core"), Some("Проба"), Some("-6.02 dB"), Some("+1.50 dB"), None]);
    assert_eq!(own.picture(), Some(&std::fs::read("tests/data/images/eighth420.jpg").unwrap()[..]));
    // FFmpeg's, after the packets.
    let theirs = Decoder::new(&theirs, QUOTA).unwrap();
    assert_eq!(names.map(|name| theirs.tag(name)), [Some("Тон 440"), Some("MIND Core"), Some("Проба"), None, None, None]);
    assert!(theirs.picture().unwrap().starts_with(b"\x89PNG"));
}

#[test]
fn other_files_are_refused_by_name() {
    let bytes = file("stereo20");
    let refused = |bytes: &[u8]| Decoder::new(bytes, QUOTA).err();
    assert_eq!(refused(b"\0\0\0\x20fty"), Some(Error::Mp4(mp4::Error::NotMp4)));
    // Cut before the movie atom, and within it.
    assert_eq!((refused(&bytes[..28]), refused(&bytes[..40])), (Some(Error::Mp4(mp4::Error::Damaged)), Some(Error::Mp4(mp4::Error::NoSound))));
    assert_eq!(refused(&with(&bytes, b"soun", b"vide")), Some(Error::Mp4(mp4::Error::NoSound)));
    // The sample description's own name, 4 bytes of size after `stsd`, its flags and its count.
    let entry = bytes.windows(4).position(|w| w == b"stsd").unwrap() + 16;
    let named = |name: &[u8]| { let mut b = bytes.clone(); b[entry..entry + 4].copy_from_slice(name); b };
    assert_eq!((refused(&named(b"mp4a")), refused(&named(b"fLaC"))), (Some(Error::Aac), Some(Error::Codec)));
    // The set-up: 36 bytes of the description, a header, the version; then the frames, the width, the channels.
    let setup = entry - 4 + 36 + 12;
    let changed = |at: usize, value: u8| { let mut b = bytes.clone(); b[setup + at] = value; b };
    for (at, value) in [(4, 1), (5, 18), (8, 0), (8, 17), (9, 0), (9, 9), (20, 1)] { assert_eq!(refused(&changed(at, value)), Some(Error::Setup), "{at} {value}"); }
    assert_eq!((refused(&changed(0, 1)), Decoder::new(&bytes, 8191).err(), Decoder::new(&bytes, 8192).err()), (Some(Error::TooLarge), Some(Error::TooLarge), None));
    // A track with no packets of its own, and an atom that tells of fragments.
    let sizes = bytes.windows(4).position(|w| w == b"stsz").unwrap() + 12;
    let mut empty = with(&file("mono16_tagged"), b"udta", b"mvex");
    let there = empty.windows(4).position(|w| w == b"stsz").unwrap() + 12;
    empty[there..there + 4].fill(0);
    assert_eq!(refused(&empty), Some(Error::Mp4(mp4::Error::Fragmented)));
    let mut none = bytes.clone();
    none[sizes..sizes + 4].fill(0);
    let mut decoder = Decoder::new(&none, QUOTA).unwrap();
    assert_eq!((decoder.info().total, decoder.next_block()), (0, None));
    // Older files wrap the set-up in two atoms.
    let mut wrapped = [&[0, 0, 0, 12][..], b"frmaalac", &[0, 0, 0, 36], b"alac", &[0; 4]].concat();
    wrapped.extend(&bytes[setup..setup + 24]);
    let set = Setup::parse(&wrapped).unwrap();
    assert_eq!((Some(set), set.rate, set.frames, set.bits, set.channels), (Setup::parse(&wrapped[24..]), 48_000, 1024, 20, 2));
}

#[test]
fn a_damaged_packet_is_silence() {
    let bytes = file("stereo16");
    let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
    let whole = rest(&mut decoder);
    // The second packet: its element of a kind that is not read.
    let packet = mp4::File::new(&bytes, b"alac").unwrap().sound.packets().nth(1).unwrap();
    let at = packet.data.as_ptr() as usize - bytes.as_ptr() as usize;
    let mut damaged = bytes.clone();
    damaged[at] |= 0x40;
    let mut decoder = Decoder::new(&damaged, QUOTA).unwrap();
    let got = rest(&mut decoder);
    let (from, to) = (4096 * 2, 8192 * 2);
    assert!(got.len() == whole.len() && got[..from] == whole[..from] && got[to..] == whole[to..] && got[from..to].iter().all(|&s| s == 0));
    assert_eq!(decoder.damaged, 1);
}

#[test]
fn a_cut_file_gives_the_packets_left() {
    // Its tables come before its packets.
    let bytes = file("stereo20");
    let mut decoder = Decoder::new(&bytes, QUOTA).unwrap();
    let whole = rest(&mut decoder);
    for (cut, packets) in [(1, 2), (bytes.len() / 2, 1)] {
        let mut decoder = Decoder::new(&bytes[..bytes.len() - cut], QUOTA).unwrap();
        let got = rest(&mut decoder);
        assert_eq!((got.len(), decoder.info().total, decoder.damaged), (packets * 2048, packets as u64 * 1024, 3 - packets as u32));
        assert!(got == whole[..got.len()]);
    }
}

#[test]
fn cut_and_changed_files_do_not_panic() {
    let mut seed = 0x2545F4914F6CDD1Du64;
    let mut random = |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 16) as usize % below };
    let (mut opened, mut played) = (0, 0);
    for name in ["mono16_tagged", "stereo20", "stereo32", "three", "quicktime", "tagged"] {
        let bytes = file(name);
        // Half of the changes are in the atoms, a small part of the file.
        let movie = bytes.windows(4).position(|w| w == b"moov").unwrap();
        let atoms = (bytes.len() - movie).min(1200);
        for round in 0..1500 {
            let mut changed = bytes.clone();
            for _ in 0..1 + random(4) {
                let at = if round % 2 == 0 { movie + random(atoms) } else { random(bytes.len()) };
                changed[at] = if random(3) == 0 { 0xFF } else { random(256) as u8 };
            }
            if round % 5 == 0 { changed.truncate(random(bytes.len())); }
            let Ok(mut decoder) = Decoder::new(&changed, QUOTA) else { continue };
            opened += 1;
            let _ = (decoder.tag("TITLE"), decoder.tag("replaygain_track_gain"), decoder.picture());
            // A changed count or length may ask for hours of silence: enough of them is read.
            let mut frames = 0u64;
            for _ in 0..64 { let Some(block) = decoder.next_block() else { break }; frames += block.samples as u64; }
            played += (frames > 0) as u32;
            decoder.seek(random(5000) as u64);
        }
    }
    assert!(opened > 3000 && played > 3000, "{opened} {played}");
}
