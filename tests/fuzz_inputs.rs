//! What the parsers' fuzz tests share (500-ASR-0019): a seeded generator, the mutations, and the loop that names the input a
//! target failed on. MIND_FUZZ_SEED and MIND_FUZZ_ITERATIONS change the seed and the count; MIND_FUZZ_TARGET runs one target.
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use std::time::{Duration, Instant};

/// A xorshift generator: the same numbers from the same seed on every machine.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self { Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1) }
    pub fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    /// A number below `n`; 0 when `n` is 0.
    pub fn below(&mut self, n: usize) -> usize { if n == 0 { 0 } else { ((self.next() >> 11) % n as u64) as usize } }
    pub fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T { &of[self.below(of.len())] }
}

/// First of a target's words, it says that the samples are JSON and the words after it whole values.
pub const JSON: &[u8] = b"\0json";

/// The longest one input may take, on a busy machine and without optimization.
const LONGEST: Duration = Duration::from_secs(60);

/// The largest input a mutation makes of a small one: repeats stop there.
pub const MOST: usize = 256 * 1024;

/// One to eight changes of `bytes`: a bit, a byte, a cut, an insertion, a piece taken out, doubled or moved, a number at its
/// edges, a word of `words` put in, over or many times in a row.
pub fn mutate(random: &mut Random, bytes: &mut Vec<u8>, words: &[&[u8]]) {
    for _ in 0..1 + random.below(8) {
        if bytes.is_empty() { bytes.push(random.next() as u8); }
        let at = random.below(bytes.len());
        match random.below(12) {
            0 => bytes[at] ^= 1 << random.below(8),
            1 => bytes[at] = random.next() as u8,
            2 => bytes[at] = *random.pick(&[0, 1, 0x7F, 0x80, 0xFF, b'\r', b'\n', b'"', b'<', b';', b'=', 0xD0]),
            3 => bytes.insert(at, random.next() as u8),
            4 => { let end = (at + 1 + random.below(16)).min(bytes.len()); bytes.drain(at..end); }
            5 => { let end = (at + 1 + random.below(64)).min(bytes.len()); let piece = bytes[at..end].to_vec(); bytes.splice(at..at, piece); }
            6 => { let end = (at + 1 + random.below(64)).min(bytes.len()); let piece = bytes[at..end].to_vec(); let to = random.below(bytes.len()); bytes.splice(to..to, piece); }
            7 => { let n = *random.pick(&[1usize, 2, 4]); if at + n <= bytes.len() { let edge = *random.pick(&[0u64, 1, 0x7F, 0x80, 0xFF, 0x7FFF, 0x8000, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF]); let raw = edge.to_be_bytes(); let mut part = raw[8 - n..].to_vec(); if random.below(2) == 0 { part.reverse(); } bytes[at..at + n].copy_from_slice(&part); } }
            8 if random.below(4) == 0 => bytes.truncate(at),
            9 | 10 if !words.is_empty() => { let word = random.pick(words); bytes.splice(at..at, word.iter().copied()); }
            11 if !words.is_empty() && random.below(16) == 0 => {
                let word = random.pick(words).to_vec();
                let times = (1usize << random.below(12)).min((MOST - bytes.len().min(MOST)) / word.len().max(1));
                bytes.splice(at..at, word.repeat(times));
            }
            _ => { let to = random.below(bytes.len()); bytes.swap(at, to); }
        }
    }
}

/// Ends the guard's watch when the target's run does, a panic included.
struct Ends(Arc<AtomicBool>);
impl Drop for Ends { fn drop(&mut self) { self.0.store(true, Ordering::Relaxed); } }

/// Up to six values of the JSON text `bytes` changed for others of `values`, so that the text stays JSON: a value starts after
/// `:`, `,` or `[` outside a string and ends where its brackets close.
pub fn mutate_json(random: &mut Random, bytes: &mut Vec<u8>, values: &[&[u8]]) {
    for _ in 0..1 + random.below(6) {
        let (mut starts, mut quoted, mut i) = (Vec::new(), false, 0);
        while i < bytes.len() {
            match bytes[i] {
                b'\\' if quoted => i += 1,
                b'"' => quoted = !quoted,
                b':' | b'[' if !quoted => starts.push(i + 1),
                _ => {}
            }
            i += 1;
        }
        if starts.is_empty() { return; }
        let start = *random.pick(&starts);
        let (mut end, mut depth, mut quoted) = (start, 0i32, false);
        while end < bytes.len() {
            match bytes[end] {
                b'\\' if quoted => end += 1,
                b'"' => quoted = !quoted,
                b'{' | b'[' if !quoted => depth += 1,
                b',' if !quoted && depth == 0 => break,
                b'}' | b']' if !quoted => { if depth == 0 { break; } depth -= 1; }
                _ => {}
            }
            end += 1;
        }
        let value = if random.below(5) == 0 { let other = *random.pick(&starts); bytes[other..(other + random.below(200)).min(bytes.len())].to_vec() } else { random.pick(values).to_vec() };
        let end = end.min(bytes.len());
        bytes.splice(start..end, value);
    }
}

fn number(name: &str) -> Option<u64> { std::env::var(name).ok().and_then(|text| text.parse().ok()) }

/// Runs `target` on `rounds` mutations of `corpus`, and first on `corpus` itself, each of which it must accept. `target`
/// answers whether it accepted the input and panics when a rule is broken: the input is then written out and named.
pub fn fuzz(name: &str, seed: u64, rounds: usize, corpus: &[Vec<u8>], words: &[&[u8]], target: impl Fn(&[u8], &mut Random) -> bool) {
    if std::env::var("MIND_FUZZ_TARGET").is_ok_and(|only| only != name) { return; }
    let seed = number("MIND_FUZZ_SEED").unwrap_or(seed);
    let rounds = number("MIND_FUZZ_ITERATIONS").map_or(rounds, |n| n as usize);
    let mut random = Random::new(seed);
    let started = Instant::now();
    let (mut accepted, mut slowest) = (0usize, (Duration::ZERO, 0usize));
    // An input whose reading does not end within `LONGEST` is named too, and the test ends there.
    let (now, over) = (Arc::new(Mutex::new((Instant::now(), Vec::new()))), Arc::new(AtomicBool::new(false)));
    let _guard = { let (now, over, name) = (now.clone(), over.clone(), String::from(name)); std::thread::spawn(move || while !over.load(Ordering::Relaxed) {
        std::thread::park_timeout(Duration::from_secs(1));
        let (since, input) = &*now.lock().unwrap();
        if since.elapsed() > LONGEST && !over.load(Ordering::Relaxed) {
            let path = std::env::temp_dir().join(format!("fuzz-{name}-{seed}.bin"));
            let _ = std::fs::write(&path, input);
            eprintln!("{name}: no end after {} s on {} bytes, seed {seed}, kept in {}: {}", LONGEST.as_secs(), input.len(), path.display(), String::from_utf8_lossy(&input[..input.len().min(400)]).escape_debug());
            std::process::exit(101);
        }
    }) };
    let _ends = Ends(over.clone());
    let run = |input: &[u8], random: &mut Random, what: &str| {
        let before = random.0;
        { let mut now = now.lock().unwrap(); now.0 = Instant::now(); now.1.clear(); now.1.extend_from_slice(input); }
        catch_unwind(AssertUnwindSafe(|| target(input, random))).unwrap_or_else(|_| {
            let path = std::env::temp_dir().join(format!("fuzz-{name}-{seed}.bin"));
            let _ = std::fs::write(&path, input);
            let head: String = String::from_utf8_lossy(&input[..input.len().min(400)]).escape_debug().collect();
            panic!("{name}: {what}, seed {seed}, generator {before:#x}, {} bytes, kept in {}: {head}", input.len(), path.display());
        })
    };
    for (i, whole) in corpus.iter().enumerate() { assert!(run(whole, &mut random, "a whole sample"), "{name}: sample {i} is not accepted"); }
    for round in 0..rounds {
        let mut input = corpus[random.below(corpus.len())].clone();
        // `values` of a JSON target first, in three rounds of four: the text stays JSON and reaches what reads its values.
        if words.first() == Some(&JSON) && round % 4 != 0 { mutate_json(&mut random, &mut input, &words[1..]); } else { mutate(&mut random, &mut input, words); }
        let began = Instant::now();
        accepted += usize::from(run(&input, &mut random, &format!("round {round}")));
        let took = began.elapsed();
        if took > slowest.0 {
            slowest = (took, input.len());
            if number("MIND_FUZZ_SLOW").is_some_and(|ms| took.as_millis() as u64 > ms) { let _ = std::fs::write(std::env::temp_dir().join(format!("slow-{name}.bin")), &input); }
        }
    }
    println!("{name}: {accepted} of {rounds} accepted, seed {seed}, {:.1} s, the slowest {:.1} ms on {} bytes", started.elapsed().as_secs_f32(), slowest.0.as_secs_f32() * 1000.0, slowest.1);
    assert!(rounds < 200 || accepted > 0, "{name}: no mutated input was accepted, the readers were not reached");
}
