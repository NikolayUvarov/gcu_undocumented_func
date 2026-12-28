//! mind::flacenc (269-APP-0272) on the host: whatever goes in comes out of `mind::flac` sample for sample, with the
//! length, the frame sizes and the MD5 its head says; what it takes of silence, tones, a voice's pulses and noise; a
//! stream whose end never came, read from any place and to its last whole frame.
extern crate alloc;

#[path = "../libmind/src/flac.rs"]
mod flac;
#[path = "../libmind/src/flacenc.rs"]
mod flacenc;
#[path = "../libmind/src/md5.rs"]
mod md5;
#[path = "md5.rs"]
mod other_md5;

use flac::{Decoder, Frames, Info};
use flacenc::{head, Encoder, Whole, BLOCK, HEADER, LONGEST};

const RATE: u32 = 48_000;

fn encoded(samples: &[i16], rate: u32, channels: u16) -> Vec<u8> {
    let (mut encoder, mut out) = (Encoder::new(rate, channels), vec![0; HEADER]);
    for block in samples.chunks(BLOCK * channels as usize) { encoder.block(block, &mut out); }
    out[..HEADER].copy_from_slice(&encoder.whole());
    out
}

fn decoded(bytes: &[u8]) -> Vec<i16> {
    let mut decoder = Decoder::new(bytes, 1 << 20).unwrap();
    let (mut out, channels) = (Vec::new(), decoder.info().channels as usize);
    while let Some(block) = decoder.next_frame() {
        assert_eq!((block.first as usize, block.bits), (out.len() / channels, 16));
        for i in 0..block.samples { for c in 0..channels { out.push(decoder.samples(c)[i] as i16); } }
    }
    assert_eq!((decoder.skipped, decoder.junk), (0, 0));
    out
}

/// A generator the same on every run.
struct Dice(u64);
impl Dice { fn next(&mut self) -> i32 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (self.0 >> 40) as i32 } }

/// The sounds tried, each as frames of left and right.
fn sounds(frames: usize) -> Vec<(&'static str, Vec<[i16; 2]>)> {
    let mut dice = Dice(269);
    let sine = |i: usize, hz: f64, level: f64| (level * (std::f64::consts::TAU * hz * i as f64 / RATE as f64).sin()).round() as i16;
    let voice: Vec<i16> = { // pulses 110 a second through two rings, with a breath of noise
        let mut at = Dice(7);
        (0..frames).map(|i| { let t = (i % 436) as f64 / RATE as f64; ((-t * 250.0).exp() * (6_000.0 * (4_400.0 * t).sin() + 2_500.0 * (8_800.0 * t).sin())) as i16 + (at.next() % 40) as i16 }).collect()
    };
    let each = |f: &mut dyn FnMut(usize) -> [i16; 2]| (0..frames).map(f).collect::<Vec<_>>();
    vec![
        ("silence", each(&mut |_| [0, 0])),
        ("a constant", each(&mut |_| [-7, 32_767])),
        ("a tone", each(&mut |i| [sine(i, 440.0, 12_000.0), sine(i, 660.0, 6_000.0)])),
        ("one microphone", each(&mut |i| [voice[i], voice[i]])),
        ("two microphones", each(&mut |i| [voice[i], voice[i.saturating_sub(9)] / 2])),
        ("opposite sides", each(&mut |i| if i / 100 % 2 == 0 { [32_767, -32_768] } else { [-32_768, 32_767] })),
        ("the extremes at random", each(&mut |_| if dice.next() % 2 == 0 { [32_767, -32_768] } else { [-32_768, 32_767] })),
        ("noise", { let mut dice = Dice(1); (0..frames).map(|_| [dice.next() as i16, dice.next() as i16]).collect() }),
        ("a click in silence", each(&mut |i| if i == frames / 2 { [32_767, -1] } else { [0, 0] })),
        ("the lowest bit", { let mut dice = Dice(2); (0..frames).map(|_| [(dice.next() & 1) as i16, -((dice.next() & 1) as i16)]).collect() }),
    ]
}

#[test]
fn what_goes_in_comes_out() {
    for frames in [1, 2, 5, 15, 16, 33, 100, 4095, 4096, 4097, 8192, 20_000] {
        for (what, sound) in sounds(frames) {
            for channels in [1u16, 2] {
                let samples: Vec<i16> = sound.iter().flat_map(|f| f[..channels as usize].to_vec()).collect();
                let bytes = encoded(&samples, RATE, channels);
                assert!(decoded(&bytes) == samples, "{what}, {frames} frames of {channels}");
                let info = *Decoder::new(&bytes, 1 << 20).unwrap().info();
                assert_eq!((info.total, info.rate, info.channels as u16, info.bits, info.min_block, info.max_block), (frames as u64, RATE, channels, 16, 4096, 4096));
                let raw: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
                assert_eq!(info.md5, other_md5::md5(&raw), "{what}: the samples' MD5");
                // Never longer than the sound as it is, but for a block's head and foot, and a bit a frame of a difference.
                assert!(bytes.len() <= HEADER + raw.len() + frames.div_ceil(8) + frames.div_ceil(BLOCK) * 20, "{what}: {} bytes of {}", bytes.len(), raw.len());
                assert!(Decoder::new(&bytes, 1 << 20).unwrap().info().max_frame as usize <= LONGEST);
            }
        }
    }
}

#[test]
fn it_takes_as_little_as_the_sound_allows() {
    let frames = 10 * RATE as usize;
    // The part of the sound's own bytes, in per cent, at most.
    for (what, most) in [("silence", 0.1), ("a tone", 45.0), ("one microphone", 27.0), ("noise", 100.1), ("the lowest bit", 11.5)] {
        let sound = sounds(frames).into_iter().find(|s| s.0 == what).unwrap().1.concat();
        let part = encoded(&sound, RATE, 2).len() as f64 * 100.0 / (sound.len() * 2) as f64;
        println!("{what}: {part:.2} %");
        assert!(part <= most, "{what}: {part:.2} % of the sound's bytes");
    }
}

#[test]
fn every_rate_and_a_long_stream_are_numbered_right() {
    for rate in [8_000, 11_025, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
        let bytes = encoded(&[1, 2, 3, 4], rate, 1);
        let mut decoder = Decoder::new(&bytes, 1 << 20).unwrap();
        assert_eq!((decoder.info().rate, decoder.next_frame().unwrap().rate), (rate, rate));
    }
    // Block 2048 is the first whose number takes three bytes.
    let samples: Vec<i16> = (0..2060 * BLOCK).map(|i| (i / BLOCK) as i16).collect();
    assert!(decoded(&encoded(&samples, RATE, 1)) == samples);
}

#[test]
fn a_stream_with_no_end_is_read_from_any_place() {
    let sound = sounds(40_000).into_iter().find(|s| s.0 == "two microphones").unwrap().1.concat();
    let mut bytes = encoded(&sound, RATE, 2);
    assert!((4096..20_000).contains(&Decoder::new(&bytes, 1 << 20).unwrap().info().max_frame));
    bytes[..HEADER].copy_from_slice(&head(RATE, 2, &Whole::default()));
    let info = Info::read(&bytes[..HEADER]).unwrap();
    assert_eq!((info.total, info.md5, info.max_frame, info.max_block), (0, [0; 16], 0, 4096));
    assert!(decoded(&bytes) == sound);
    // Cut anywhere, the last whole frame is found from a little before the end, and says how much there is.
    let mut frames = Frames::new(info, 1 << 20).unwrap();
    let ends: Vec<(usize, u64)> = { let mut at = HEADER; std::iter::from_fn(|| { let (_, block, end) = frames.find(&bytes, at, bytes.len())?; at = end; Some((end, block.first + block.samples as u64)) }).collect() };
    assert_eq!(ends.len(), 40_000usize.div_ceil(BLOCK));
    for cut in (HEADER..bytes.len()).step_by(997) {
        let from = cut.saturating_sub(40_000).max(HEADER);
        let (mut at, mut last) = (from, None);
        while let Some((_, block, end)) = frames.find(&bytes[..cut], at, cut) { last = Some((end, block.first + block.samples as u64)); at = end; }
        assert_eq!(last, ends.iter().rev().find(|(end, _)| *end <= cut).copied(), "cut at {cut}");
    }
    for bad in [&bytes[..41], b"fLaC", &[0; 42][..]] { assert!(Info::read(bad).is_none()); }
}

#[test]
fn md5_is_the_same_in_any_pieces() {
    let data: Vec<u8> = (0..1000u32).map(|i| (i * 7) as u8).collect();
    for length in [0, 1, 55, 56, 63, 64, 65, 1000] {
        for piece in [1, 3, 64, 1000] {
            let mut md5 = md5::Md5::default();
            for part in data[..length].chunks(piece) { md5.update(part); }
            assert_eq!(md5.finish(), other_md5::md5(&data[..length]), "{length} bytes in pieces of {piece}");
        }
    }
}
