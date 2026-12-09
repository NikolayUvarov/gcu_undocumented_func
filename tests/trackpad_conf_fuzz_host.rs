// A fuzzer of data/input/trackpad.conf's parser (700-BLT-0014): libmind's GestureSettings::parse and set, and the
// driver's SettingsFile over it, with a fixed seed, from files the writers make and lines near them. A finding fails
// the test with the input that made it. Evidence for this parser on the host only (MC-12.2: a fuzzer finds, it does
// not prove).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/hid.rs"]
mod hid;
#[path = "../libmind/src/keys.rs"]
mod keys;

use hid::*;

// xorshift64*: the same inputs on every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 >> 12; self.0 ^= self.0 << 25; self.0 ^= self.0 >> 27; self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) }
    fn below(&mut self, n: usize) -> usize { if n == 0 { 0 } else { (self.next() % n as u64) as usize } }
}

// Bytes the format is made of, so that a mutation often stays near a form the parser takes.
const INTERESTING: &[u8] = b"0123456789.-# \t\r\n\x00\x80\xffonfOFtrackpad-config";

// Every key's line, at and past its limits.
fn words(rng: &mut Rng) -> Vec<u8> {
    let key = &KEYS[rng.below(KEYS.len())];
    let (min, max) = key.range();
    let value = match rng.below(6) {
        0 => key.shown(min).to_string(),
        1 => key.shown(max).to_string(),
        2 => key.shown(min + rng.below((max - min) as usize + 1) as u16).to_string(),
        3 => (max as u64 + 1 + rng.below(100_000) as u64).to_string(),
        4 => ["on", "off", "ON", "0.5", "10.0", "2.", ".5", "1e3", "-1", ""][rng.below(10)].to_string(),
        _ => format!("{} extra", key.shown(key.default)),
    };
    format!("{} {}\n", key.name, value).into_bytes()
}

fn mutate(rng: &mut Rng, seeds: &[Vec<u8>], input: &[u8]) -> Vec<u8> {
    let mut v = input.to_vec();
    for _ in 0..1 + rng.below(4) {
        let at = rng.below(v.len() + 1);
        match rng.below(9) {
            0 | 1 if !v.is_empty() => { let i = at.min(v.len() - 1); v[i] = INTERESTING[rng.below(INTERESTING.len())]; }
            2 if !v.is_empty() => { let i = at.min(v.len() - 1); v[i] ^= 1 << rng.below(8); }
            3 => v.insert(at, INTERESTING[rng.below(INTERESTING.len())]),
            4 if !v.is_empty() => { let n = 1 + rng.below(8); let end = (at + n).min(v.len()); v.drain(at.min(v.len())..end); }
            5 => { let line = words(rng); let at = v.iter().enumerate().filter(|(_, &b)| b == b'\n').map(|(i, _)| i + 1).nth(rng.below(12)).unwrap_or(v.len()); v.splice(at..at, line); }
            6 => { // a range of another seed put in place of one of this input
                let other = &seeds[rng.below(seeds.len())];
                let from = rng.below(other.len()); let n = (1 + rng.below(60)).min(other.len() - from);
                let end = (at + rng.below(60)).min(v.len());
                v.splice(at..end, other[from..from + n].iter().copied());
            }
            7 => v.truncate(at),
            _ if !v.is_empty() => { // a digit run made longer, to reach the values' and the version's edges
                let i = at.min(v.len() - 1);
                if v[i].is_ascii_digit() { let n = 1 + rng.below(12); v.splice(i..i, std::iter::repeat(b'9').take(n)); }
            }
            _ => {}
        }
    }
    v.truncate(4096);
    v
}

// The properties a parse must have: every value within its key's range; the skipped lines numbered in order, within
// the input, none twice; the text of what was taken read back as it is, passing nothing over; and a refusal only of a
// file whose first line is not version 1's.
fn check(input: &[u8]) -> bool {
    let mut skipped: Vec<usize> = Vec::new();
    let result = GestureSettings::parse(input, |n, line, why| {
        skipped.push(n);
        assert!(!line.contains(&b'\n'), "a skipped line holds a line end: {:?}", String::from_utf8_lossy(input));
        let _ = format!("{} {}", why, Said::Skipped { line: n, text: line, why });
    });
    let lines = input.split(|&b| b == b'\n').count();
    assert!(skipped.windows(2).all(|w| w[0] < w[1]) && skipped.iter().all(|&n| n >= 1 && n <= lines), "lines {:?} of {}: {:?}", skipped, lines, String::from_utf8_lossy(input));
    match result {
        Ok(settings) => {
            for (i, key) in KEYS.iter().enumerate() {
                let (min, max) = key.range();
                assert!((min..=max).contains(&settings.get(SETTINGS[i])), "{} out of range: {:?}", key.name, String::from_utf8_lossy(input));
            }
            let text = settings.text();
            let mut again = 0;
            assert_eq!(GestureSettings::parse(text.as_bytes(), |_, _, _| again += 1), Ok(settings), "{:?}", String::from_utf8_lossy(input));
            assert_eq!(again, 0);
            let _ = settings.to_string();
            true
        }
        Err(why) => { assert!(skipped.is_empty(), "a refused file named lines: {:?}", String::from_utf8_lossy(input)); let _ = why.to_string(); false }
    }
}

#[test]
fn the_seeds_are_taken_as_they_are() {
    for s in seeds().iter().take(3) { assert!(check(s)); }
}

fn seeds() -> Vec<Vec<u8>> {
    let mut changed = GestureSettings::DEFAULTS;
    for (key, value) in [("tap-ms", "300"), ("tap-travel-mm", "3.5"), ("tap-to-click", "off"), ("scroll-fingers", "2"), ("speed", "150")] { changed.set(key, value).unwrap(); }
    vec![GestureSettings::DEFAULTS.text().as_bytes().to_vec(), changed.text().as_bytes().to_vec(),
         b"# the maintainer's\r\n\r\ntrackpad-config 1 # version\r\ntap-ms 300 # mine\r\ndouble-tap-ms 500\r\nnatural-scroll off\r\n".to_vec(),
         b"trackpad-config 2\ntap-ms 300\n".to_vec(), b"tap-ms 300\n".to_vec(), b"trackpad-config 1\nspeed 9000\ntap-size 1\n\xff\n".to_vec()]
}

#[test]
fn mutated_files_never_break_the_parsers_properties() {
    let seeds = seeds();
    let mut rng = Rng(0x0700_0014_7AC0_0001);
    let mut taken = 0u32;
    let mut current = seeds[0].clone();
    // Mutations of mutations: a quarter start again from a seed.
    for i in 0..300_000u32 {
        if i % 4 == 0 { current = seeds[rng.below(seeds.len())].clone(); }
        let input = mutate(&mut rng, &seeds, &current);
        if check(&input) { taken += 1; }
        current = input;
    }
    // The mutations reach taken files too, or the properties above would be checked on nothing.
    assert!(taken > 50_000, "taken: {}", taken);
}

#[test]
fn set_takes_only_what_it_shows_again() {
    let mut rng = Rng(0x0700_0014_5E70_0002);
    for _ in 0..100_000 {
        let key = &KEYS[rng.below(KEYS.len())];
        let line = words(&mut rng);
        let value = mutate(&mut rng, &[b"0.5 10.0 on off 1000 25".to_vec()], &line);
        let value = String::from_utf8_lossy(&value).split_whitespace().nth(1).unwrap_or("").to_string();
        let mut s = GestureSettings::DEFAULTS;
        let setting = Setting::named(key.name.as_bytes()).unwrap();
        match s.set(key.name, &value) {
            Ok(()) => {
                // A value taken is within range and is the one its shown form gives again.
                let shown = s.shown(setting).to_string();
                let mut again = GestureSettings::DEFAULTS;
                assert_eq!(again.set(key.name, &shown), Ok(()));
                assert_eq!(again.get(setting), s.get(setting), "{} {:?}", key.name, value);
            }
            Err(why) => { assert_eq!(why, Refusal::Value(setting)); assert_eq!(s, GestureSettings::DEFAULTS); }
        }
    }
}

#[test]
fn a_driver_never_says_more_than_a_change_gives() {
    let seeds = seeds();
    let mut rng = Rng(0x0700_0014_F11E_0003);
    let mut file = SettingsFile::new();
    let mut current = seeds[0].clone();
    for i in 0..50_000u32 {
        if i % 4 == 0 { current = seeds[rng.below(seeds.len())].clone(); }
        current = mutate(&mut rng, &seeds, &current);
        let look = match rng.below(12) { 0 => Look::Missing, 1 => Look::Failed, 2 => Look::NoScope, 3 => Look::Text { text: &current, cut: true }, _ => Look::Text { text: &current, cut: false } };
        let before = file.settings();
        let mut lines = 0;
        let mut in_force = None;
        let changed = file.seen(look, &mut |said| { lines += 1; let _ = said.to_string(); if let Said::InForce(s) = said { in_force = Some(s); } });
        // Lines named: a summary, at most LINES_NAMED, one for more, one for a cut, one for the settings in force.
        assert!(lines <= 4 + LINES_NAMED, "{} lines", lines);
        assert_eq!(changed, in_force);
        if let Some(s) = changed { assert!(i == 0 || s != before); assert_eq!(file.settings(), s); } else { assert_eq!(file.settings(), before); }
    }
}
