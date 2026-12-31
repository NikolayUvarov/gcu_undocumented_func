#![no_std]
#![no_main]
// listen [TIME] [--until-key]: records from the microphone through audio_gw with a level meter, reports peak and RMS,
// then plays the recording back. TIME is 12, 90s or 5m; Esc stops early; --until-key ends at any key, with no TIME
// whenever one is pressed (551-APP-0161). A recording longer than memory holds keeps its last minutes, and says so.
// listen --vad [TIME] [--until-key]: speech detection on the microphone (mind::voice): every utterance with its start,
// length and level. listen --live [TIME] [--until-key]: the microphone straight to the output, nothing kept.
// listen [--vad] --wav FILE: the same for a 16-bit PCM WAV file instead of the microphone; without --vad the file is
// converted to 16 kHz mono, measured and played back.
extern crate alloc;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::BootInfo;
use mind::gfx::Screen;
use mind::mem::Pages;
use mind::voice::{Detector, Microphone, Source, Stream, Utterance, Wav};

mod ring;
use ring::Ring;

mind::request!(0, more: more::MICROPHONE);

const RATE: usize = 48_000;
const BACKGROUND: u32 = 0x00101018;
const USAGE: &str = "USAGE: LISTEN [TIME] [--until-key] | LISTEN --vad [TIME] [--until-key] | LISTEN --live [TIME] [--until-key] | LISTEN [--vad] --wav FILE  (TIME: 12, 90s, 5m)";

struct Options { vad: bool, live: bool, until_key: bool, wav: Option<&'static str>, seconds: Option<usize> }

fn options() -> Option<Options> {
    let mut options = Options { vad: false, live: false, until_key: false, wav: None, seconds: None };
    let mut words = mind::process::args_str().split_whitespace();
    while let Some(word) = words.next() {
        match word {
            "--vad" => options.vad = true,
            "--live" => options.live = true,
            "--until-key" => options.until_key = true,
            "--wav" => options.wav = Some(words.next()?),
            time => options.seconds = Some(ring::time(time)?),
        }
    }
    if options.wav.is_some() && (options.seconds.is_some() || options.until_key || options.live) { return None; }
    if options.live && options.vad { return None; }
    Some(options)
}

/// When the microphone's listening ends: after `seconds` (None: none), at a key, or at Esc alone.
#[derive(Clone, Copy)]
struct Until { seconds: Option<usize>, any_key: bool }

impl Until {
    /// The words that name it: `12 S`, `UNTIL A KEY`, `5 MIN OR UNTIL A KEY`.
    fn words(self) -> alloc::string::String {
        match (self.seconds, self.any_key) {
            (Some(s), false) => ring::said(s),
            (Some(s), true) => format!("{} OR UNTIL A KEY", ring::said(s)),
            (None, _) => alloc::string::String::from("UNTIL A KEY"),
        }
    }
    /// Whether a key pressed now ends it: any key, or Esc.
    fn key(self) -> bool { mind::input::read_key().is_some_and(|key| self.any_key || mind::input::is_escape(key)) }
}

fn samples(pages: &mut Pages) -> &mut [i16] {
    let bytes = pages.as_mut_slice();
    unsafe { core::slice::from_raw_parts_mut(bytes.as_mut_ptr() as *mut i16, bytes.len() / 2) }
}

fn meter(screen: &Option<Screen>, peak: i32, label: &[u8]) {
    let Some(screen) = screen else { return };
    let width = screen.width.saturating_sub(48);
    let filled = width * peak.min(32767) as usize / 32767;
    screen.fill(24, 96, width, 24, 0x00303040);
    screen.fill(24, 96, filled, 24, if peak > 26000 { 0x00FF6060 } else { 0x0060E080 });
    screen.fill(24, 136, width, 10, BACKGROUND);
    screen.text(24, 136, label, 1, 0x00E0E0E0, None);
}

fn peak(samples: &[i16]) -> i32 { samples.iter().map(|s| (*s as i32).abs()).max().unwrap_or(0) }

// Integer square root (no_std has no f64::sqrt).
fn isqrt(n: u64) -> u64 { let mut x = n; let mut y = (x + 1) / 2; while y < x { x = y; y = (x + n / x) / 2; } x }

fn rms(samples: &[i16]) -> i32 {
    let mean = if samples.is_empty() { 0 } else { samples.iter().map(|s| (*s as i64) * (*s as i64)).sum::<i64>() / samples.len() as i64 };
    isqrt(mean as u64) as i32
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("listen — records from the microphone, shows the level and plays the recording back; finds speech.\nUsage: listen [TIME] [--until-key] | listen --vad [TIME] [--until-key] | listen --live [TIME] [--until-key] | listen [--vad] --wav file\nTIME: 12 (seconds), 90s, 5m; 3 s by default, 10 s with --vad; Esc stops early. --until-key ends at any key: alone, whenever one is pressed; with TIME, at whichever comes first.\nA recording keeps for the playback all of it up to 10 minutes, its last minute until a key, less when memory holds less, and says so.\nA quiet recording is played back raised, at most 32 times, to a peak near full scale; the log says by how much.\n--vad prints each utterance (start, length, level); --live plays the microphone straight to the output and keeps nothing; --wav takes a WAV file instead of the microphone.");
    // In wm a window of its own (000-APP-0056: otherwise it ran unseen), where what went wrong is written too.
    let info = mind::windowed::pixels(info, 608, 336, "listen");
    let screen = Screen::new(info);
    match options() { Some(options) => run(&screen, options), None => note(&screen, USAGE) }
    mind::println!("[LISTEN] DONE");
    loop {
        // A new size: what was shown is gone, its end is said again.
        if let Some(resized) = mind::windowed::pixels_resized() {
            if let Some(s) = Screen::new(&resized) { s.clear(BACKGROUND); s.text(24, 24, b"LISTEN - DONE (ESC: EXIT)", 2, 0x0080FFC0, None); }
        }
        mind::input::wait_or_exit(200);
    }
}

// A line for the log and, below the meter, for the window: why nothing was recorded or played.
fn note(screen: &Option<Screen>, text: &str) {
    mind::println!("{}", text);
    let Some(screen) = screen else { return };
    screen.fill(24, 160, screen.width.saturating_sub(48), 16, BACKGROUND);
    screen.text16(24, 160, text.trim_start_matches("[LISTEN] "), 0x00FF9090, None);
}

fn run(screen: &Option<Screen>, options: Options) {
    let stop: &[u8] = if options.until_key { b"ANY KEY: STOP" } else { b"ESC: STOP" };
    let title = match (options.vad, options.live, options.wav.is_some()) {
        (false, false, false) => format!("LISTEN - MICROPHONE ({})", core::str::from_utf8(stop).unwrap_or("")),
        (true, _, false) => format!("LISTEN - SPEECH IN THE MICROPHONE ({})", core::str::from_utf8(stop).unwrap_or("")),
        (false, true, false) => format!("LISTEN - MICROPHONE TO THE OUTPUT ({})", core::str::from_utf8(stop).unwrap_or("")),
        (true, _, true) => String::from("LISTEN - SPEECH IN A FILE"),
        (false, _, true) => String::from("LISTEN - FILE"),
    };
    let title = title.as_bytes();
    if let Some(screen) = screen {
        screen.clear(BACKGROUND);
        screen.text(24, 24, title, 2, 0x0080FFC0, None);
    }
    // No TIME: 3 s (10 s for speech), or none with --until-key, which ends it; --live goes until a key unless timed.
    let default = |seconds: usize| if options.until_key { None } else { Some(seconds) };
    let until = |seconds| Until { seconds: options.seconds.or(seconds), any_key: options.until_key || (options.live && options.seconds.is_none()) };
    match (options.vad, options.wav) {
        (false, None) if options.live => live(screen, until(None)),
        (false, None) => record(screen, until(default(3))),
        (true, None) => match Microphone::start() {
            Ok(microphone) => detect(screen, Stream::new(microphone), Some(until(default(10)))),
            Err(error) => note(screen, &format!("[LISTEN] NO MICROPHONE: {:?}", error)),
        },
        (vad, Some(path)) => match Wav::open(path) {
            Ok(wav) => {
                mind::println!("[LISTEN] FILE {}: {} HZ, {} CHANNELS, {} MS", path, wav.rate(), wav.channels(), wav.duration_ms());
                if vad { detect(screen, Stream::new(wav), None) } else { file(screen, Stream::new(wav)) }
            }
            Err(error) => note(screen, &format!("[LISTEN] CANNOT READ {}: {:?}", path, error)),
        },
    }
}

// The room a recording keeps: as much as it asks, less while memory refuses, halved down to a second.
fn room(wanted: usize) -> Option<(Pages, usize)> {
    let mut samples = wanted.max(RATE * 2);
    loop {
        if let Some(pages) = Pages::new((samples * 2).next_multiple_of(4096)) { return Some((pages, samples)); }
        if samples <= RATE * 2 { return None; }
        samples = (samples / 2).max(RATE * 2) & !1;
    }
}

// Records 48 kHz stereo until `until`, reports the level of all of it and plays back what was kept: all of it, or its
// last minutes when memory holds less.
fn record(screen: &Option<Screen>, until: Until) {
    let total = until.seconds.map(|s| s * RATE * 2); // interleaved L/R
    let wanted = ring::wanted(until.seconds, RATE * 2);
    let Some((mut buffer, capacity)) = room(wanted) else { note(screen, "[LISTEN] OUT OF MEMORY"); return };
    if let Err(error) = mind::audio::record_start() { note(screen, &format!("[LISTEN] NO MICROPHONE: {:?}", error)); return; }
    mind::println!("[LISTEN] RECORDING {}", until.words());
    if total.is_none_or(|total| total > capacity) { mind::println!("[LISTEN] KEEPING THE LAST {} OF IT FOR THE PLAYBACK", ring::said(capacity / (RATE * 2))); }
    // The gateway hands out whole 4 KiB capture buffers: they come into a chunk, then into the ring.
    let mut chunk = alloc::vec![0i16; 8192];
    let mut ring = Ring::new(capacity);
    let (mut idle, mut overflows, mut loudest, mut squares) = (0usize, 0usize, 0i32, 0u64);
    let mut stopped = false;
    let mut keyed = false;
    while total.is_none_or(|total| ring.written < total as u64) {
        // Whole capture buffers into the chunk; what passes the end of the recording is cut.
        let left = total.map_or(chunk.len(), |total| (total as u64 - ring.written).min(chunk.len() as u64) as usize);
        let (count, overflow) = mind::audio::record_read(&mut chunk).unwrap_or((0, false));
        let count = count.min(left);
        overflows += overflow as usize;
        if count > 0 {
            let got = &chunk[..count];
            let p = peak(got);
            loudest = loudest.max(p);
            squares += got.iter().map(|s| (*s as i64 * *s as i64) as u64).sum::<u64>();
            ring.write(samples(&mut buffer), got);
            idle = 0;
            meter(screen, p, b"RECORDING");
        } else {
            idle += 1;
            if idle > 100 { note(screen, "[LISTEN] NO INPUT FROM THE MICROPHONE"); break; } // 2 s without data
            mind::time::sleep(20);
        }
        if until.key() { if until.any_key { keyed = true; } else { stopped = true; } break; }
    }
    let _ = mind::audio::record_stop();
    let written = ring.written as usize;
    let whole = if written == 0 { 0 } else { isqrt(squares / written as u64) as i32 };
    if keyed { mind::println!("[LISTEN] STOPPED BY A KEY AT {} MS", written / 2 * 1000 / RATE); }
    mind::println!("[LISTEN] RECORDED {} FRAMES ({} MS), PEAK {}, RMS {}, OVERFLOWS {}", written / 2, written / 2 * 1000 / RATE, loudest, whole, overflows);
    if ring.lost() { mind::println!("[LISTEN] KEPT THE LAST {} MS FOR THE PLAYBACK", ring.kept() / 2 * 1000 / RATE); }
    let filled = ring.in_order(samples(&mut buffer)).len();
    let peak = peak(&samples(&mut buffer)[..filled]);
    // A quiet microphone's recording is raised for the playback, and the log says by how much and from what level:
    // the recording's own level stays the one above (the microphone's gain is the drivers', 000-APP-0077).
    let gain = mind::voice::playback_gain(peak);
    let recorded = &mut samples(&mut buffer)[..filled];
    if gain > 16 {
        for s in recorded.iter_mut() { *s = (*s as i32 * gain / 16).clamp(i16::MIN as i32, i16::MAX as i32) as i16; }
        let (was, now) = (mind::voice::meter(&[peak.min(i16::MAX as i32) as i16]).0, mind::voice::meter(recorded).0);
        mind::println!("[LISTEN] PLAYBACK RAISED {}.{} TIMES: THE PEAK FROM {} DBFS TO {} DBFS", gain / 16, gain % 16 * 10 / 16, was, now);
    }
    let recorded = &samples(&mut buffer)[..filled];
    meter(screen, (peak * gain / 16).min(i16::MAX as i32), b"PLAYBACK");
    if !stopped && filled > 0 {
        match mind::audio::play_all(recorded) { Ok(()) => mind::println!("[LISTEN] PLAYED BACK"), Err(error) => note(screen, &format!("[LISTEN] PLAYBACK FAILED: {:?}", error)) }
    }
}

fn show(screen: &Option<Screen>, index: usize, utterance: &Utterance) {
    let line = format!("[LISTEN] SPEECH AT {} MS, {} MS, LEVEL {} DBFS", utterance.start_ms, utterance.length_ms(), utterance.level);
    mind::println!("{}", line);
    let Some(screen) = screen else { return };
    let y = 168 + 20 * index;
    if y + 16 < screen.height { screen.text16(24, y, &line[9..], 0x00E0E0E0, None); }
}

/// Speech detection over a stream: the microphone until `until`, or a file to its end.
fn detect<S: Source>(screen: &Option<Screen>, mut stream: Stream<S>, until: Option<Until>) where S::Error: core::fmt::Debug {
    if let Some(until) = until { mind::println!("[LISTEN] LISTENING FOR SPEECH {}", until.words()); }
    let limit = until.and_then(|u| u.seconds).map(|s| s * mind::voice::RATE as usize);
    let mut detector = Detector::new();
    let (mut chunk, mut heard, mut total, mut idle) = (Vec::new(), 0usize, 0usize, 0usize);
    loop {
        chunk.clear();
        match stream.read(&mut chunk) {
            Ok(_) => {}
            Err(error) => { mind::println!("[LISTEN] READ FAILED: {:?}", error); break; }
        }
        if let Some(limit) = limit { chunk.truncate(limit - total); }
        total += chunk.len();
        detector.push(&chunk, &mut |u| { show(screen, heard, &u); heard += 1; });
        if limit.is_some_and(|limit| total >= limit) || stream.finished() { break; }
        if until.is_some_and(|u| u.key()) { mind::println!("[LISTEN] STOPPED BY A KEY AT {} MS", total / 16); break; }
        if chunk.is_empty() {
            idle += 1;
            if idle > 100 { note(screen, "[LISTEN] NO INPUT FROM THE MICROPHONE"); break; } // 2 s without data
            mind::time::sleep(20);
        } else {
            idle = 0;
            meter(screen, peak(&chunk), if detector.speaking() { b"SPEECH" } else { b"LISTENING" });
        }
    }
    detector.finish(&mut |u| { show(screen, heard, &u); heard += 1; });
    meter(screen, 0, b"DONE");
    mind::println!("[LISTEN] {} UTTERANCES IN {} MS, NOISE FLOOR {} DBFS", heard, total / 16, detector.floor_dbfs());
}

/// The microphone straight to the output until `until`, nothing kept (551-APP-0161): a stream both ways of any length,
/// whose counters say what it lost.
fn live(screen: &Option<Screen>, until: Until) {
    if let Err(error) = mind::audio::record_start() { note(screen, &format!("[LISTEN] NO MICROPHONE: {:?}", error)); return; }
    let Ok(mut out) = mind::audio::Stream::new() else { let _ = mind::audio::record_stop(); note(screen, "[LISTEN] NO AUDIO OUTPUT"); return };
    mind::println!("[LISTEN] THE MICROPHONE TO THE OUTPUT {}", until.words());
    let total = until.seconds.map(|s| s * RATE * 2);
    let mut chunk = alloc::vec![0i16; 8192];
    let (mut passed, mut idle, mut overflows, mut loudest) = (0usize, 0usize, 0usize, 0i32);
    let mut failed = None;
    while total.is_none_or(|total| passed < total) {
        let left = total.map_or(chunk.len(), |total| (total - passed).min(chunk.len()));
        let (count, overflow) = mind::audio::record_read(&mut chunk).unwrap_or((0, false));
        let count = count.min(left);
        overflows += overflow as usize;
        if count > 0 {
            if let Err(error) = out.write(&chunk[..count]) { failed = Some(error); break; }
            let p = peak(&chunk[..count]);
            loudest = loudest.max(p);
            passed += count;
            idle = 0;
            meter(screen, p, b"LIVE");
        } else {
            idle += 1;
            if idle > 100 { note(screen, "[LISTEN] NO INPUT FROM THE MICROPHONE"); break; } // 2 s without data
            mind::time::sleep(5);
        }
        if until.key() { mind::println!("[LISTEN] STOPPED BY A KEY AT {} MS", passed / 2 * 1000 / RATE); break; }
    }
    let _ = mind::audio::record_stop();
    let _ = out.flush();
    if let Some(error) = failed { note(screen, &format!("[LISTEN] PLAYBACK FAILED: {:?}", error)); }
    meter(screen, 0, b"DONE");
    mind::println!("[LISTEN] LIVE: {} FRAMES ({} MS) FROM THE MICROPHONE TO THE OUTPUT, PEAK {}, OVERFLOWS {}", passed / 2, passed / 2 * 1000 / RATE, loudest, overflows);
}

/// A file as the recognizer would hear it: 16 kHz mono, measured and played back (upsampled to 48 kHz stereo).
fn file<S: Source>(screen: &Option<Screen>, mut stream: Stream<S>) where S::Error: core::fmt::Debug {
    let mut mono = Vec::new();
    while !stream.finished() {
        if let Err(error) = stream.read(&mut mono) { mind::println!("[LISTEN] READ FAILED: {:?}", error); return; }
    }
    let peak = peak(&mono);
    mind::println!("[LISTEN] 16 KHZ MONO: {} MS, PEAK {}, RMS {}", mono.len() / 16, peak, rms(&mono));
    meter(screen, peak, b"PLAYBACK");
    let Ok(mut out) = mind::audio::Stream::new() else { note(screen, "[LISTEN] NO AUDIO OUTPUT"); return };
    let mut previous = 0i32;
    let mut frames = [0i16; 6 * 256];
    for block in mono.chunks(256) {
        let mut at = 0;
        for &sample in block {
            let (a, b) = (previous, sample as i32);
            for value in [(2 * a + b) / 3, (a + 2 * b) / 3, b] { frames[at] = value as i16; frames[at + 1] = value as i16; at += 2; }
            previous = b;
        }
        if let Err(error) = out.write(&frames[..at]) { note(screen, &format!("[LISTEN] PLAYBACK FAILED: {:?}", error)); return; }
    }
    match out.flush() { Ok(()) => mind::println!("[LISTEN] PLAYED BACK"), Err(error) => note(screen, &format!("[LISTEN] PLAYBACK FAILED: {:?}", error)) }
}
