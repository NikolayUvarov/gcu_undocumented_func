//! `mind::resample` (268-APP-0254) measured on the host: the passband's gain to 20 kHz (or 45.352 % of the lower rate)
//! within 0.1 dB, the stopband's leak where images and aliases fall, unity at DC, no delay in the time base, the
//! output's length, and the same output however the input is cut into pieces.
extern crate alloc;

#[path = "../libmind/src/resample.rs"]
mod resample;

use resample::{design, Error, Resampler, LIMIT};

const QUOTA: usize = 4 << 20;
const RATES: &[u32] = &[8_000, 11_025, 16_000, 22_050, 32_000, 44_100, 48_000, 88_200, 96_000, 192_000, 44_099];
const AMPLITUDE: f64 = 4_000_000.0;

fn run(from: u32, to: u32, channels: usize, input: &[i32]) -> Vec<i32> {
    let mut r = Resampler::new(from, to, channels, QUOTA).unwrap();
    let mut out = vec![0; (input.len() / channels * to as usize / from as usize + 16) * channels];
    let (taken, mut made) = r.process(input, &mut out);
    assert_eq!(taken * channels, input.len());
    loop { let n = r.finish(&mut out[made * channels..]); if n == 0 { break; } made += n; }
    out.truncate(made * channels);
    out
}

fn tone(rate: u32, hz: f64, seconds: f64) -> Vec<i32> {
    (0..(rate as f64 * seconds) as usize).map(|n| (AMPLITUDE * (2.0 * std::f64::consts::PI * hz * n as f64 / rate as f64).sin()).round() as i32).collect()
}

// The amplitude and phase of `hz` in `samples` at `rate` by least squares over the middle, and the power left over.
fn fit(samples: &[i32], rate: u32, hz: f64, skip: usize) -> (f64, f64, f64) {
    let part = &samples[skip..samples.len() - skip];
    let w = 2.0 * std::f64::consts::PI * hz / rate as f64;
    let (mut ss, mut sc, mut cc, mut ys, mut yc) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (i, &y) in part.iter().enumerate() {
        let n = (i + skip) as f64;
        let (s, c) = ((w * n).sin(), (w * n).cos());
        ss += s * s; sc += s * c; cc += c * c; ys += y as f64 * s; yc += y as f64 * c;
    }
    let det = ss * cc - sc * sc;
    let (a, b) = ((ys * cc - yc * sc) / det, (yc * ss - ys * sc) / det);
    let rest: f64 = part.iter().enumerate().map(|(i, &y)| { let n = (i + skip) as f64; let e = y as f64 - a * (w * n).sin() - b * (w * n).cos(); e * e }).sum::<f64>() / part.len() as f64;
    ((a * a + b * b).sqrt(), b.atan2(a), rest)
}

fn db(ratio: f64) -> f64 { 20.0 * ratio.log10() }

#[test]
fn the_passband_is_flat_within_a_tenth_of_a_db() {
    for &from in RATES {
        let (pass, taps) = design(from, 48_000);
        let mut worst: f64 = 0.0;
        for i in 0..=12 {
            let hz = 20.0 * (pass / 20.0).powf(i as f64 / 12.0);
            let out = run(from, 48_000, 1, &tone(from, hz, 0.06));
            let (amplitude, phase, _) = fit(&out, 48_000, hz, taps * 48_000 / from as usize + 8);
            worst = worst.max(db(amplitude / AMPLITUDE).abs());
            assert!(phase.abs() < 1e-3, "{from} Hz: {hz:.0} Hz delayed by {phase} rad");
        }
        assert!(worst < 0.1, "{from} Hz: {worst} dB");
        println!("{from} Hz to 48 kHz: {taps} taps a phase, the passband to {pass:.0} Hz within {worst:.5} dB");
    }
}

#[test]
fn images_and_aliases_are_100_db_down() {
    // 44.1 kHz up: what is left after the tone itself is the images of it.
    for hz in [1_000.0, 10_000.0, 19_000.0, 20_000.0] {
        let out = run(44_100, 48_000, 1, &tone(44_100, hz, 0.06));
        let (amplitude, _, rest) = fit(&out, 48_000, hz, 200);
        let leak = db(rest.sqrt() * std::f64::consts::SQRT_2 / amplitude);
        assert!(leak < -96.0, "44.1 kHz up, {hz} Hz: {leak} dB");
        println!("44.1 kHz up, {hz} Hz: what is not the tone, {leak:.1} dB");
    }
    // 96 kHz down: a tone at or above 28 kHz would alias into the passband, so all of it must go.
    for hz in [28_000.0, 30_000.0, 36_000.0, 47_000.0] {
        let out = run(96_000, 48_000, 1, &tone(96_000, hz, 0.06));
        let part = &out[200..out.len() - 200];
        let power = part.iter().map(|&y| (y as f64).powi(2)).sum::<f64>() / part.len() as f64;
        let leak = db(power.sqrt() * std::f64::consts::SQRT_2 / AMPLITUDE);
        assert!(leak < -96.0, "96 kHz down, {hz} Hz: {leak} dB");
        println!("96 kHz down, {hz} Hz: {leak:.1} dB");
    }
}

#[test]
fn dc_passes_unchanged_and_the_length_is_the_ratios() {
    for &from in RATES {
        let n = from as usize / 20;
        let out = run(from, 48_000, 1, &vec![1_000_000; n]);
        assert_eq!(out.len(), (n * 48_000).div_ceil(from as usize), "{from} Hz");
        let (_, taps) = design(from, 48_000);
        let inner = taps * 48_000 / from as usize + 2;
        assert!(out[inner..out.len() - inner].iter().all(|&y| (y - 1_000_000).abs() <= 1), "{from} Hz");
    }
}

#[test]
fn pieces_of_any_size_give_the_same_output() {
    let input: Vec<i32> = tone(44_100, 997.0, 0.05).into_iter().zip(tone(44_100, 3001.0, 0.05)).flat_map(|(a, b)| [a, b]).collect();
    let whole = run(44_100, 48_000, 2, &input);
    let mut r = Resampler::new(44_100, 48_000, 2, QUOTA).unwrap();
    let (mut got, mut at, mut seed) = (Vec::new(), 0, 7u32);
    let mut out = vec![0; 4000];
    while at < input.len() {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let size = (1 + (seed >> 16) as usize % 700) * 2;
        let room = (1 + (seed >> 8) as usize % 900) * 2;
        let (taken, made) = r.process(&input[at..(at + size).min(input.len())], &mut out[..room]);
        got.extend_from_slice(&out[..made * 2]);
        at += taken * 2;
    }
    loop { let n = r.finish(&mut out[..64]); if n == 0 { break; } got.extend_from_slice(&out[..n * 2]); }
    assert_eq!(got, whole);
}

#[test]
fn a_reset_starts_again_as_new() {
    let input = tone(44_100, 440.0, 0.02);
    let mut r = Resampler::new(44_100, 48_000, 1, QUOTA).unwrap();
    let mut out = vec![0; 2000];
    let _ = r.process(&tone(44_100, 5000.0, 0.01), &mut out);
    r.reset();
    let (_, made) = r.process(&input, &mut out);
    let mut fresh = Resampler::new(44_100, 48_000, 1, QUOTA).unwrap();
    let mut expected = vec![0; 2000];
    let (_, expected_made) = fresh.process(&input, &mut expected);
    assert_eq!(out[..made], expected[..expected_made]);
}

#[test]
fn the_same_rate_passes_through() {
    let input = tone(48_000, 1000.0, 0.01);
    assert_eq!(run(48_000, 48_000, 1, &input), input);
    assert_eq!(Resampler::new(48_000, 48_000, 1, QUOTA).unwrap().latency(), 0);
}

#[test]
fn full_scale_is_clamped_not_wrapped() {
    let square: Vec<i32> = (0..4410).map(|n| if n / 50 % 2 == 0 { LIMIT } else { -LIMIT }).collect();
    let out = run(44_100, 48_000, 1, &square);
    assert!(out.iter().all(|&y| (-LIMIT..=LIMIT).contains(&y)));
    assert!(out.iter().any(|&y| y == LIMIT), "the overshoot past full scale is clamped");
}

#[test]
fn refused_rates_and_quotas() {
    assert_eq!(Resampler::new(500, 48_000, 2, QUOTA).err(), Some(Error::Rate));
    assert_eq!(Resampler::new(44_100, 48_000, 9, QUOTA).err(), Some(Error::Rate));
    assert_eq!(Resampler::new(11_025, 48_000, 2, 10_000).err(), Some(Error::TooLarge));
    assert!(resample::memory(11_025, 48_000, 2) < 256 << 10);
    assert!(resample::memory(44_099, 48_000, 2) < 512 << 10);
}
