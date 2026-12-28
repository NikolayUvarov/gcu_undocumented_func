//! Speech written in Opus by `mind::opus::enc` (269-APP-0273) on the host: every packet leaves the decoder with what the
//! encoder holds it to have, to the bit; the sound comes back in its place and near to what it was; what silence, noise and
//! two channels take; a packet's bound; the Ogg pages, read back by `mind::opus::ogg` with every frame of the sound.
//! `decoded` and `speech`, which compare the two, are there in tests only.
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

use opus::enc::{head, Encoder, Stream, BLOCK, HEADER, LONGEST, PACKETS, PAGE, SKIP};
use opus::Decoder;

struct Random(u64);
impl Random { fn next(&mut self, below: u64) -> i64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; ((self.0 >> 11) % below) as i64 } }

/// What sounds much as speech does: pulses of a changing pitch through three resonances that move, a hiss, a pause; again.
fn voice(frames: usize) -> Vec<i16> {
    let (mut random, mut phase, mut rings) = (Random(9), 0.0f64, [[0.0f64; 2]; 3]);
    (0..frames).map(|i| {
        let t = i as f64 / 48_000.0;
        let part = t % 0.9;
        let (pitch, rise) = (130.0 + 40.0 * (t * 5.0).sin(), (part * 40.0).min(1.0));
        phase += pitch / 48_000.0;
        let pulse = if phase >= 1.0 { phase -= 1.0; 1.0 } else { 0.0 };
        let noise = random.next(65536) as f64 / 32768.0 - 1.0;
        let (source, tones) = if part < 0.55 { (pulse * rise * 6000.0 + noise * 4.0, [600.0 + 200.0 * (t * 7.0).sin(), 1500.0 + 500.0 * (t * 4.0).cos(), 2700.0]) }
            else if part < 0.7 { (noise * 700.0, [4200.0, 5500.0, 6300.0]) } else { (noise * 2.0, [500.0, 1500.0, 2500.0]) };
        let sum: f64 = rings.iter_mut().zip(tones).map(|(ring, tone)| {
            let (w, r) = (tone * std::f64::consts::TAU / 48_000.0, 0.995f64);
            let y = source * (1.0 - r) * 8.0 + 2.0 * r * w.cos() * ring[0] - r * r * ring[1];
            (ring[1], ring[0]) = (ring[0], y);
            y
        }).sum();
        (sum * 2.0).clamp(-32000.0, 32000.0) as i16
    }).collect()
}

fn both(left: &[i16], right: impl Fn(usize, i16) -> i16) -> Vec<i16> { left.iter().enumerate().flat_map(|(i, &s)| [s, right(i, s)]).collect() }

/// `sound` through the encoder and the decoder, which are compared after every packet: what is decoded, and the packets' sizes.
fn through(sound: &[i16], channels: usize) -> (Vec<i16>, Vec<usize>) {
    let (mut coder, mut decoder, mut out, mut sizes) = (Encoder::new(channels), Decoder::new(channels), Vec::new(), Vec::new());
    for block in sound.chunks(BLOCK * channels) {
        let packet = coder.packet(block);
        let mut got = vec![0; BLOCK * channels];
        assert_eq!(decoder.decode(Some(&packet), &mut got, BLOCK), Ok(BLOCK));
        assert_eq!(decoder.range_final, coder.range, "packet {}: read as it was written", sizes.len());
        for part in 0..channels { if let Some(had) = coder.decoded(part) { assert!(decoder.speech(part) == had, "packet {} part {part}: the same sound", sizes.len()); } }
        assert!(packet.len() <= LONGEST);
        sizes.push(packet.len());
        out.extend(got);
    }
    (out, sizes)
}

/// How far the difference from `sound` is below it, in dB, when what came back is moved by `skip` frames; below 7 kHz or so,
/// as both are smoothed over 4 samples.
fn near(sound: &[i16], got: &[i16], channels: usize, skip: usize) -> f64 {
    let smooth = |x: &[i16], at: usize| (0..4).map(|k| x[at + k * channels] as f64).sum::<f64>() / 4.0;
    let (mut own, mut apart) = (0.0, 1.0);
    for at in 0..(got.len() - skip * channels).min(sound.len()) - 4 * channels { let (a, b) = (smooth(sound, at), smooth(got, at + skip * channels)); own += a * a; apart += (a - b) * (a - b); }
    10.0 * (own / apart).log10()
}

fn kbps(sizes: &[usize]) -> f64 { sizes.iter().sum::<usize>() as f64 * 8.0 / (sizes.len() * 60) as f64 }

#[test]
fn speech_comes_back_in_its_place_at_about_24_kbit_s() {
    let sound = voice(48_000 * 6);
    let (got, sizes) = through(&sound, 1);
    assert!((14.0..28.0).contains(&kbps(&sizes)), "{} kbit/s", kbps(&sizes));
    let found = (SKIP - 60..SKIP + 60).max_by(|&a, &b| near(&sound, &got, 1, a).total_cmp(&near(&sound, &got, 1, b))).unwrap();
    assert!(found.abs_diff(SKIP) <= 1, "{found} frames before the sound, and {SKIP} are said");
    assert!(near(&sound, &got, 1, SKIP) > 10.0, "{} dB", near(&sound, &got, 1, SKIP));
}

#[test]
fn two_channels_are_told_apart_and_two_alike_take_little_more_than_one() {
    let sound = voice(48_000 * 4);
    let one = kbps(&through(&sound, 1).1);
    // The same in both, louder on the left; and a second voice on the right.
    let panned = both(&sound, |_, s| (s as i32 * 2 / 5) as i16);
    let (got, sizes) = through(&panned, 2);
    assert!(kbps(&sizes) < one * 1.1 + 1.0, "{} for {one}", kbps(&sizes));
    let level = |c: usize| got.iter().skip(c).step_by(2).map(|&s| (s as f64).powi(2)).sum::<f64>();
    let apart = 10.0 * (level(0) / level(1)).log10();
    assert!((apart - 7.96).abs() < 0.5, "{apart} dB from left to right");
    let two = both(&sound, |i, _| sound[(i + 20_000) % sound.len()]);
    let (got, sizes) = through(&two, 2);
    assert!(near(&two, &got, 2, SKIP) > 9.0, "{} dB", near(&two, &got, 2, SKIP));
    assert!(kbps(&sizes) > one * 1.3 && kbps(&sizes) < 53.0, "{}", kbps(&sizes));
}

#[test]
fn silence_takes_little_and_the_loudest_noise_stays_within_a_packets_bound() {
    let mut random = Random(5);
    let silence = through(&vec![0; 48_000 * 2], 1);
    assert!(kbps(&silence.1) < 4.0 && silence.0.iter().all(|s| s.abs() < 4), "{} kbit/s", kbps(&silence.1));
    // A room's hiss, with nobody in it, takes less than speech; so does its sound with two microphones.
    let hiss: Vec<i16> = (0..48_000 * 4).map(|_| (random.next(100) - 50) as i16).collect();
    assert!(kbps(&through(&hiss, 1).1[20..]) < 17.0);
    for channels in [1, 2] {
        let noise: Vec<i16> = (0..48_000 * channels).map(|_| random.next(65536) as u16 as i16).collect();
        let (got, sizes) = through(&noise, channels);
        assert!(channels == 1 || sizes.iter().any(|&size| size > LONGEST * 3 / 4), "{sizes:?}");
        assert!(got.iter().any(|&s| s.unsigned_abs() > 10_000));
    }
}

#[test]
fn odd_sounds_leave_the_decoder_with_what_the_encoder_has() {
    let speech = voice(48_000);
    for seed in 1..40 {
        let mut random = Random(seed * 0x9E37_79B9);
        let channels = 1 + (seed % 2) as usize;
        let (mut kind, mut left, mut gain, mut period, mut base, mut pan, mut sound) = (0, 0, 0, 1, 0, 0, Vec::new());
        for at in 0..BLOCK as i64 * 12 {
            if left == 0 { (kind, left, gain, period, base, pan) = (random.next(7), 100 + random.next(9000), 1 << random.next(16), 40 + random.next(900), if random.next(4) == 0 { random.next(60_000) - 30_000 } else { 0 }, random.next(513) - 256); }
            left -= 1;
            let (noise, place) = (random.next(65_536) - 32_768, at % period);
            let s = base + match kind { 0 => 0, 1 => noise * gain >> 15, 2 => if place * 2 < period { gain } else { -gain }, 3 => if place == 0 { gain } else { 0 }, 4 => place * gain / period, 5 => noise.signum() * 32_767, _ => speech[at as usize % speech.len()] as i64 * gain >> 10 };
            sound.push(s.clamp(-32_768, 32_767) as i16);
            if channels == 2 { sound.push((s * pan >> 8).clamp(-32_768, 32_767) as i16); }
        }
        through(&sound, channels);
    }
}

#[test]
fn a_stream_has_every_frame_of_its_sound() {
    let sound = voice(BLOCK * (PACKETS * 2 + 3));
    for (frames, channels) in [(1, 1), (BLOCK - SKIP, 1), (BLOCK - SKIP + 1, 2), (BLOCK, 1), (BLOCK * PACKETS - SKIP, 1), (BLOCK * PACKETS, 2), (BLOCK * PACKETS * 2 + 777, 1)] {
        let given: Vec<i16> = if channels == 1 { sound[..frames].to_vec() } else { both(&sound[..frames], |_, s| s / 2) };
        let (mut stream, mut file, mut pages) = (Stream::new(channels, 0xC0FE), head(channels as u8, 0xC0FE), 0);
        assert_eq!((file.len(), stream.last()), (HEADER, None));
        for (n, block) in given.chunks(BLOCK * channels).enumerate() {
            let before = file.len();
            stream.block(block, &mut file);
            // A pause writes a page of what there is.
            if n == 20 { stream.page(&mut file); }
            assert!(file.len() - before <= PAGE);
            pages += (file.len() > before) as usize;
        }
        stream.finish(&mut file);
        // Until it is closed the last page is as the others.
        assert!(ogg::find(&file, 0).unwrap().flags == ogg::FIRST && file.windows(4).filter(|w| w == b"OggS").count() >= 2 + pages);
        let (at, last) = stream.last().unwrap();
        assert_eq!((at as usize + last.len(), stream.paged() as usize), (file.len(), frames));
        assert_eq!(ogg::page(&file, at as usize).map(|page| page.flags), Some(0));
        file[at as usize..].copy_from_slice(&last);
        let page = ogg::page(&file, at as usize).unwrap();
        assert_eq!((page.flags, page.granule, page.serial, page.end()), (ogg::LAST, (SKIP + frames) as i64, 0xC0FE, file.len()));

        let mut decoder = opus::ogg::Decoder::new(&file, 1 << 24).unwrap();
        let info = *decoder.info();
        assert_eq!((info.channels as usize, info.skip as usize, info.total, info.gain, info.input_rate), (channels, SKIP, frames as u64, 0, 48_000));
        let mut decoded = 0;
        while let Some(block) = decoder.next_block() { assert_eq!(block.first, decoded); decoded += block.samples as u64; }
        assert_eq!((decoded, decoder.lost(), decoder.junk()), (((SKIP + frames) as u64).next_multiple_of(BLOCK as u64), 0, 0), "{frames} frames of {channels}");
        assert!(file.len() < HEADER + (frames / BLOCK + 2) * (LONGEST + 2) + 27 * (pages + 2));
    }
}
