#![no_std]
#![no_main]
// dictate: speech to text with the dictation models (250). `dictate file.wav` reads a network file (convert.py's
// MINDNN01; by default the Russian model on the model disk), checks its checksum, and prints the text of a WAV
// (made 16 kHz mono) with the time each step took. A model on models: is used only if its SHA-256 is the one
// MANIFEST.json lists for it (MC-4.2). `dictate --features file.wav` prints Kaldi's log-mel filter bank,
// one line per frame, so the voice suite compares it with kaldi-native-fbank's. The text is only printed (MC-11.5).
// Built for x86_64 with SSE2 (targets/x86_64-mind-float.json), AVX2 where the processor has it; in soft float on aarch64.
// Named in data/memory.conf, it runs the large products on the other CPUs too (mind::nn_pool, 178-APP-0166);
// `dictate --bench file.wav` times products and the model on one CPU and on all, with and without SIMD.
extern crate alloc;
use alloc::vec::Vec;
use core::fmt::Write;
use mind::abi::BootInfo;
use mind::nn::{self, Model};
use mind::voice::dictation::Dictation;
use mind::voice::fbank::{Fbank, BANDS};
use mind::voice::{Stream, Wav};

// The model (71 MB), the features and the encoder's values of a long utterance, within the frame pool of a 512 MiB
// machine (383 MiB since ABI 13): the loader refuses a request larger than its own quota.
mind::request!(REQUEST_CONSOLE, memory: 320);

const USAGE: &str = "Usage: dictate [--bench] [--model FILE] file.wav | dictate --features file.wav";
/// The pool's shared memory: a long utterance's largest product, and the bench's.
const POOL_MIB: usize = 16;
/// The Russian model as `scripts/models.py disk --add` puts it on the model disk.
const MODEL: &str = "models:asr-ru-vosk-0.54/dictate.bin";

mind::entry!(main);
fn main(info: &'static BootInfo) {
    if mind::nn_pool::worker() { return; }
    mind::about!("dictate — speech to text (250).\nUsage: dictate [--model FILE] file.wav\n       dictate --features file.wav\n--model: a network file from scripts/voice_dictate/convert.py (default models:asr-ru-vosk-0.54/dictate.bin).\n--features: the 80 log-mel bands of every 10 ms, as Kaldi computes them.\n--bench: products and the model timed on one CPU and on all, with and without SIMD; all CPUs only when the owner names dictate in data/memory.conf.");
    let args = mind::process::args_str();
    let words: Vec<&str> = args.split_whitespace().collect();
    let bench = words.first() == Some(&"--bench");
    let (features, model, wav) = match words[bench as usize..] {
        ["--features", wav] if !bench => (true, MODEL, wav),
        ["--model", model, wav] => (false, model, wav),
        [wav] if !wav.starts_with("--") => (false, MODEL, wav),
        _ => { mind::println!("{}", USAGE); return }
    };
    let samples = match read_wav(wav) { Ok(s) => s, Err(error) => { mind::println!("dictate: {}: {:?}", wav, error); return } };
    if features { print_features(&samples); return; }
    let start = mind::time::monotonic_ns();
    let file = match mind::model_file::read(model) { Ok(f) => f, Err(error) => { mind::println!("dictate: {}; not used", error); return } };
    let read = mind::time::monotonic_ns();
    if model.starts_with("models:") { mind::println!("DICTATE: SHA256 MATCHES MANIFEST.JSON"); }
    let bytes = file.len();
    let dictation = match Model::parse(file.bytes(), true).and_then(Dictation::new) { Ok(d) => d, Err(error) => { mind::println!("dictate: {}: {:?}", model, error); return } };
    let parsed = mind::time::monotonic_ns();
    let cpus = info.cpu_count.max(1) as usize;
    let workers = if cpus > 1 { mind::nn_pool::start(cpus - 1, POOL_MIB) } else { Ok(0) };
    mind::println!("DICTATE: MODEL {} BYTES, READ IN {} MS, CHECKED IN {} MS; SIMD {}; WORKERS {}", bytes, (read - start) / 1_000_000, (parsed - read) / 1_000_000, nn::gemm::simd_name(), workers.unwrap_or(0));
    if let (Err(mind::Error::Rights), true) = (workers, bench) { mind::println!("BENCH: ONE CPU OF {}: THE OWNER DID NOT NAME DICTATE IN data/memory.conf", cpus); }
    if bench { return benchmark(&dictation, &samples, cpus); }
    let text = dictation.text(&samples);
    let done = mind::time::monotonic_ns();
    match text {
        Ok(text) => {
            mind::println!("DICTATE: {} MS OF SPEECH IN {} MS", samples.len() as u64 * 1000 / 16_000, (done - parsed) / 1_000_000);
            mind::println!("TEXT: {}", text);
        }
        Err(error) => mind::println!("dictate: {:?}", error),
    }
}

// Products of a model's size and the whole model, on this CPU and with the workers, with and without SIMD: their times,
// and whether the workers gave the same values (178-APP-0166).
fn benchmark(dictation: &Dictation, samples: &[i16], cpus: usize) {
    let workers = mind::nn_pool::workers();
    let all = if workers > 0 { alloc::format!("{} CPUS", workers + 1) } else { alloc::string::String::from("NO WORKERS") };
    let modes: &[bool] = if nn::gemm::simd(None) { &[true, false] } else { &[false] };
    let name = nn::gemm::simd_name();
    mind::println!("BENCH: {} CPUS, {} WORKERS; SIMD {}", cpus, workers, name);
    if modes[0] { simd_against_plain(name); }
    let (m, k, n) = (256, 256, 256);
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
    let fa: Vec<f32> = (0..m * k).map(|_| (next() % 2001) as f32 / 1000.0 - 1.0).collect();
    let fb: Vec<f32> = (0..k * n).map(|_| (next() % 2001) as f32 / 1000.0 - 1.0).collect();
    let ua: Vec<u8> = (0..m * k).map(|_| next() as u8).collect();
    let ib: Vec<i8> = (0..k * n).map(|_| next() as i8).collect();
    let (sa, sb, sc) = (nn::gemm::Shape::dense(m, k), nn::gemm::Shape::dense(k, n), nn::gemm::Shape::dense(m, n));
    for &simd in modes {
        nn::gemm::simd(Some(simd));
        let label = if simd { name } else { "NO SIMD" };
        // Each timed three times, the best kept: (microseconds, the values' bits).
        let f32_on = |offer: bool| best(|| { mind::nn_pool::offer(Some(offer)); let mut c = alloc::vec![0f32; m * n]; nn::gemm::f32(&fa, sa, &fb, sb, &mut c, sc); c.iter().map(|x| x.to_bits() as u64).sum::<u64>() });
        let (one, many) = (f32_on(false), f32_on(true));
        report(&alloc::format!("F32 {}X{}X{}, {}", m, k, n, label), one, many, &all, "VALUES");
        let i8_on = |offer: bool| best(|| { mind::nn_pool::offer(Some(offer)); let mut c = alloc::vec![0i32; m * n]; nn::gemm::i8(&ua, sa, 7, &ib, sb, nn::gemm::Layout::Panels, -3, &mut c); c.iter().map(|&x| x as u32 as u64).sum::<u64>() });
        let (one, many) = (i8_on(false), i8_on(true));
        report(&alloc::format!("I8 {}X{}X{} IN PANELS, {}", m, k, n, label), one, many, &all, "VALUES");
        // The model timed three times as well, the best kept, and the last text compared.
        let text_on = |offer: bool| {
            mind::nn_pool::offer(Some(offer));
            let mut out = (u64::MAX, None);
            for _ in 0..3 { let t = mind::time::monotonic_ns(); let text = dictation.text(samples).ok(); out = (out.0.min((mind::time::monotonic_ns() - t) / 1000), text); }
            out
        };
        let ((one, a), (many, b)) = (text_on(false), text_on(true));
        report(&alloc::format!("THE MODEL ON {} MS OF SPEECH, {}", samples.len() as u64 * 1000 / 16_000, label), (one, a.is_some() as u64), (many, (a == b) as u64 * a.is_some() as u64), &all, "TEXT");
        if simd == modes[0] { if let Some(text) = &b { mind::println!("TEXT: {}", text); } }
    }
    nn::gemm::simd(Some(true));
    mind::nn_pool::offer(Some(true));
}

// The SIMD products against the plain loops on this CPU, over shapes that leave every kernel's edges (rows past a
// multiple of 4 or 6, columns past 16 or 4, strides wider than the rows): i8 the same to the bit; f32 within 1e-5 of
// each element's size (the sum of |a b| and |c|), as the SIMD paths round once a step and the plain loops twice.
fn simd_against_plain(name: &str) {
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
    mind::nn_pool::offer(Some(false));
    let (mut count, mut i8_wrong, mut f32_wrong, mut worst) = (0, 0, 0, 0f64);
    for &m in &[1usize, 3, 4, 5, 7, 9] {
        for &k in &[1usize, 2, 7, 16, 33, 70] {
            for &n in &[1usize, 3, 4, 5, 16, 17, 31, 48] {
                let (sa, sb, sc) = (nn::gemm::Shape { rows: m, cols: k, stride: k + 3 }, nn::gemm::Shape { rows: k, cols: n, stride: n + 5 }, nn::gemm::Shape { rows: m, cols: n, stride: n + 2 });
                let fa: Vec<f32> = (0..m * sa.stride).map(|_| (next() % 2001) as f32 / 1000.0 - 1.0).collect();
                let fb: Vec<f32> = (0..k * sb.stride).map(|_| (next() % 2001) as f32 / 1000.0 - 1.0).collect();
                let c0: Vec<f32> = (0..m * sc.stride).map(|_| (next() % 2001) as f32 / 1000.0 - 1.0).collect();
                let (mut fast, mut plain) = (c0.clone(), c0.clone());
                nn::gemm::f32(&fa, sa, &fb, sb, &mut fast, sc);
                nn::gemm::simd(Some(false));
                nn::gemm::f32(&fa, sa, &fb, sb, &mut plain, sc);
                nn::gemm::simd(Some(true));
                let mut beyond = false;
                for i in 0..m {
                    for j in 0..n {
                        let size = (0..k).map(|kk| (fa[i * sa.stride + kk] as f64 * fb[kk * sb.stride + j] as f64).abs()).sum::<f64>() + (c0[i * sc.stride + j] as f64).abs();
                        let off = (fast[i * sc.stride + j] as f64 - plain[i * sc.stride + j] as f64).abs() / size.max(1e-30);
                        worst = worst.max(off);
                        beyond |= off > 1e-5;
                    }
                }
                let untouched = (0..m).all(|i| (n..sc.stride).all(|j| i * sc.stride + j >= fast.len() || fast[i * sc.stride + j].to_bits() == c0[i * sc.stride + j].to_bits()));
                f32_wrong += (beyond || !untouched) as usize;
                let ua: Vec<u8> = (0..m * sa.stride).map(|_| next() as u8).collect();
                let ib: Vec<i8> = (0..k * sb.stride).map(|_| next() as i8).collect();
                let (za, zb) = (next() as u8, next() as i8);
                let products = |layout, sb, b: &[i8]| {
                    let mut out = [Vec::new(), Vec::new()];
                    for (simd, out) in [true, false].into_iter().zip(out.iter_mut()) {
                        nn::gemm::simd(Some(simd));
                        *out = alloc::vec![0i32; m * n];
                        nn::gemm::i8(&ua, sa, za, b, sb, layout, zb, out);
                    }
                    nn::gemm::simd(Some(true));
                    out[0] != out[1]
                };
                i8_wrong += products(nn::gemm::Layout::Rows, sb, &ib) as usize;
                count += 2;
                if k % 2 == 0 && n % 16 == 0 {
                    let panels: Vec<i8> = (0..k * n).map(|_| next() as i8).collect();
                    i8_wrong += products(nn::gemm::Layout::Panels, nn::gemm::Shape::dense(k, n), &panels) as usize;
                    count += 1;
                }
            }
        }
    }
    mind::nn_pool::offer(Some(true));
    let i8_said = if i8_wrong == 0 { alloc::string::String::from("I8 THE SAME") } else { alloc::format!("I8 DIFFERENT IN {}", i8_wrong) };
    let f32_said = if f32_wrong == 0 { alloc::string::String::from("F32 WITHIN 1E-5 OF EACH ELEMENT'S SIZE") } else { alloc::format!("F32 BEYOND 1E-5 IN {}", f32_wrong) };
    mind::println!("BENCH: {} AGAINST THE PLAIN LOOPS: {} PRODUCTS, {}, {} (WORST {:.1E})", name, count, i8_said, f32_said, worst);
}

// The shortest of three runs in microseconds, with the last run's checksum.
fn best(mut run: impl FnMut() -> u64) -> (u64, u64) {
    let mut out = (u64::MAX, 0);
    for _ in 0..3 { let t = mind::time::monotonic_ns(); let sum = run(); out = (out.0.min((mind::time::monotonic_ns() - t) / 1000), sum); }
    out
}

// One line: this CPU's time, all CPUs' time and whether they agree (a checksum, or 1 for the same text).
fn report(what: &str, one: (u64, u64), many: (u64, u64), all: &str, kind: &str) {
    if mind::nn_pool::workers() == 0 { return mind::println!("BENCH: {}: 1 CPU {} US", what, one.0); }
    let same = if kind == "TEXT" { many.1 == 1 } else { one.1 == many.1 };
    mind::println!("BENCH: {}: 1 CPU {} US, {} {} US, {}", what, one.0, all, many.0, if same { alloc::format!("THE SAME {}", kind) } else { alloc::format!("DIFFERENT {}", kind) });
}

// The WAV's samples, 16 kHz mono.
fn read_wav(path: &str) -> Result<Vec<i16>, mind::voice::OpenError> {
    let mut stream = Stream::new(Wav::open(path)?);
    let mut samples: Vec<i16> = Vec::new();
    while !stream.finished() { if stream.read(&mut samples).unwrap_or(0) == 0 && stream.finished() { break; } }
    Ok(samples)
}

fn print_features(samples: &[i16]) {
    let start = mind::time::monotonic_ns();
    let features = Fbank::new().compute_i16(samples);
    let spent = mind::time::monotonic_ns() - start;
    let frames = features.len() / BANDS;
    mind::println!("FBANK SAMPLES={} FRAMES={} IN {} US", samples.len(), frames, spent / 1000);
    let mut line = alloc::string::String::new();
    for (frame, bands) in features.chunks_exact(BANDS).enumerate() {
        line.clear();
        let _ = write!(line, "F{}", frame);
        for value in bands { let _ = write!(line, " {:.5}", value); }
        mind::println!("{}", line);
    }
}
