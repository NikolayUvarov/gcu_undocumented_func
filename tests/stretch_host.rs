//! mind::stretch (269-APP-0271) on the host: a tone keeps its pitch at every speed and lasts as long as the speed says;
//! at its own speed the sound is the same, sample for sample; no clicks where pieces meet; speech-like pulses keep
//! theirs; a change of speed and a seek on the way.
extern crate alloc;

#[path = "../libmind/src/stretch.rs"]
mod stretch;

use stretch::Stretch;

const RATE: usize = 48_000;

fn tone(hz: f64, frames: usize) -> Vec<i16> { (0..frames).flat_map(|i| { let s = (10_000.0 * (std::f64::consts::TAU * hz * i as f64 / RATE as f64).sin()).round() as i16; [s, s / 2] }).collect() }

fn run(stretch: &mut Stretch, samples: &[i16], step: usize) -> Vec<i16> {
    let mut out = Vec::new();
    for piece in samples.chunks(step * 2) { stretch.take(piece, &mut out); }
    stretch.finish(&mut out);
    out
}

fn left(out: &[i16]) -> Vec<f64> { out.iter().step_by(2).map(|&s| s as f64).collect() }

/// The frequency of the tone by its upward zero crossings, each placed between its two samples.
fn hz(samples: &[f64]) -> f64 {
    let ups: Vec<f64> = samples.windows(2).enumerate().filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0).map(|(i, w)| i as f64 - w[0] / (w[1] - w[0])).collect();
    (ups.len() - 1) as f64 * RATE as f64 / (ups[ups.len() - 1] - ups[0])
}

#[test]
fn a_tone_keeps_its_pitch_and_lasts_as_the_speed_says() {
    for percent in [50, 60, 75, 90, 110, 125, 150, 175, 200] {
        for tone_hz in [80.0, 140.0, 440.0, 1000.0, 3000.0] {
            let out = run(&mut Stretch::new(RATE as u32, percent), &tone(tone_hz, 3 * RATE), 1024);
            let (got, frames) = (hz(&left(&out)), out.len() / 2);
            assert!((got / tone_hz - 1.0).abs() < 0.003, "{tone_hz} Hz at {percent} %: {got:.2} Hz");
            let want = 3.0 * RATE as f64 * 100.0 / percent as f64;
            // The end, at most a piece, a search and a fade (65 ms), is given at its own speed; the search is 15 ms more.
            assert!((frames as f64 - want).abs() < 0.08 * RATE as f64, "{percent} %: {frames} frames for {want}");
            // Where pieces meet the tone goes on: no step larger than its own steepest, and its level stays.
            let most = 10_000.0 * std::f64::consts::TAU * tone_hz / RATE as f64;
            let jump = left(&out).windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
            assert!(jump <= most * 1.25 + 40.0, "{tone_hz} Hz at {percent} %: a step of {jump}, {most:.0} its own");
            let (l, r): (Vec<_>, Vec<_>) = out.chunks_exact(2).map(|f| (f[0] as i32, f[1] as i32)).unzip();
            assert!(l.iter().zip(&r).all(|(l, r)| (l / 2 - r).abs() <= 1), "the channels stay together");
        }
    }
}

#[test]
fn at_its_own_speed_the_sound_is_the_same() {
    let samples: Vec<i16> = (0..2 * RATE).flat_map(|i| [((i * 7919) % 60_000) as i32 - 30_000, ((i * 104_729) % 50_000) as i32 - 25_000].map(|s| s as i16)).collect();
    for step in [1, 480, 1000, 96_000] { assert_eq!(run(&mut Stretch::new(RATE as u32, 100), &samples, step), samples, "in pieces of {step}"); }
    for frames in [0, 1, 100, 3000] { assert_eq!(run(&mut Stretch::new(RATE as u32, 100), &samples[..frames * 2], 64), &samples[..frames * 2]); }
}

#[test]
fn pulses_of_a_voice_keep_their_distance() {
    // Glottal pulses 100 a second through a decaying ring at 700 Hz: what a vowel is made of.
    let voice: Vec<i16> = (0..3 * RATE).flat_map(|i| { let t = (i % 480) as f64 / RATE as f64; let s = (12_000.0 * (-t * 300.0).exp() * (std::f64::consts::TAU * 700.0 * t).sin()) as i16; [s, s] }).collect();
    for percent in [50, 80, 130, 200] {
        let out = left(&run(&mut Stretch::new(RATE as u32, percent), &voice, 1024));
        // The strongest likeness of the sound with itself, between 5 and 15 ms on, is a period on.
        let part = &out[out.len() / 4..out.len() / 4 + RATE / 2];
        let like = |lag: usize| part[..part.len() - lag].iter().zip(&part[lag..]).map(|(a, b)| a * b).sum::<f64>();
        let period = (240..720).max_by(|&a, &b| like(a).total_cmp(&like(b))).unwrap();
        assert!((478..=482).contains(&period), "{percent} %: a period of {period} frames");
        // Each pulse's ring has peaks of 10 800, 7 000, 4 600 …: the first of them is counted.
        let pulses = out.windows(3).filter(|w| w[1] > 8_500.0 && w[1] > w[0] && w[1] >= w[2]).count() as f64;
        let want = out.len() as f64 / 480.0;
        assert!((pulses / want - 1.0).abs() < 0.03, "{percent} %: {pulses} pulses in place of {want:.0}");
    }
}

#[test]
fn the_speed_may_change_and_the_place_too() {
    let samples = tone(300.0, 4 * RATE);
    let (mut stretch, mut out) = (Stretch::new(RATE as u32, 100), Vec::new());
    stretch.take(&samples[..2 * RATE], &mut out);
    assert!((stretch.position() as i64 - RATE as i64).abs() < 4000);
    let normal = out.len();
    stretch.set(200);
    stretch.take(&samples[2 * RATE..6 * RATE], &mut out);
    assert!((stretch.position() as i64 - 3 * RATE as i64).abs() < 5000 && (out.len() as i64 - normal as i64 - 2 * RATE as i64).abs() < 10_000, "{} {}", stretch.position(), out.len());
    stretch.set(100);
    stretch.take(&samples[6 * RATE..], &mut out);
    stretch.finish(&mut out);
    assert!((hz(&left(&out)) / 300.0 - 1.0).abs() < 0.003);
    let steps = left(&out).windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
    assert!(steps < 10_000.0 * std::f64::consts::TAU * 300.0 / RATE as f64 * 1.25 + 40.0, "a step of {steps}");
    // A seek begins afresh, with no fade from what was.
    out.clear();
    stretch.seek(1000);
    stretch.take(&samples[2000..2000 + 2 * RATE], &mut out);
    assert_eq!((&out[..480], stretch.percent()), (&samples[2000..2480], 100));
    assert_eq!((Stretch::new(8000, 10).percent(), Stretch::new(8000, 900).percent()), (stretch::SLOWEST, stretch::FASTEST));
}

#[test]
fn what_is_opposite_in_the_channels_keeps_its_pitch() {
    let samples: Vec<i16> = tone(440.0, 3 * RATE).chunks_exact(2).flat_map(|f| [f[0], -f[0]]).collect();
    for percent in [50, 75, 150, 200] {
        let got = hz(&left(&run(&mut Stretch::new(RATE as u32, percent), &samples, 1024)));
        assert!((got / 440.0 - 1.0).abs() < 0.003, "{percent} %: {got:.2} Hz");
    }
}

#[test]
fn the_speeds_a_key_goes_through() {
    let walk = |faster: bool| { let mut percent = 100; (0..5).map(|_| { percent = stretch::step(percent, faster); stretch::times(percent) }).collect::<Vec<_>>().join(" ") };
    assert_eq!((stretch::times(100), walk(true), walk(false)), ("1".into(), "1.25 1.5 1.75 2 2".into(), "0.75 0.5 0.5 0.5 0.5".into()));
}
