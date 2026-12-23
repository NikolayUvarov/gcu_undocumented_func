#![no_std]
#![no_main]
// play (268-APP-0255): WAV, FLAC, MP3 (268-APP-0256), Ogg Vorbis (268-APP-0257) and Ogg Opus (268-APP-0258) files through the audio gateway. Each file is read whole through the program's file
// client, decoded by its adapter, mixed to stereo, changed to the gateway's rate by mind::resample and written as 16-bit
// PCM at most AHEAD_MS ahead of what has played, as the gateway's free buffers tell it. Its screen (or wm window) shows
// the file and where it is; a program in front gets the keys, which a console program in the shell does not. Space
// pauses, ← and → go 10 s back and on, N or Enter is the next file, P the one before, Esc or Q stops.
extern crate alloc;

mod source;
mod view;

use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::BootInfo;
use mind::keys::Code;
use mind::mem::Pages;
use mind::resample::Resampler;
use source::{clock, Source};
use view::View;

// A screen of its own (no REQUEST_CONSOLE), for the keys; memory for a whole file.
mind::request!(0, memory: 192);

/// The largest file read.
const MAX_FILE: usize = 160 << 20;
/// Memory for a decoder's blocks and a resampler's table.
const QUOTA: usize = 8 << 20;
/// Frames decoded at a time.
const CHUNK: usize = 1024;
/// How far ahead of what has played the output is written.
const AHEAD_MS: u64 = 400;
/// What a step of ← or → moves, in seconds.
const STEP_S: u64 = 10;

enum After { Next, Previous, Quit }

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("play — WAV, FLAC, MP3, Ogg Vorbis and Ogg Opus files through the audio gateway.\nUsage: play FILE|DIRECTORY ...\nA directory plays its .wav, .flac, .mp3, .ogg, .oga and .opus files in name order. Space pauses, ← and → go 10 s back and on, N or Enter plays the next file, P the one before (or this one again after 3 s), Esc or Q stops.\nWAV: PCM of 8 to 32 bits or 32-bit floating point; FLAC: 4 to 32 bits; 1 to 8 channels, mixed down to stereo; MP3: MPEG-1, 2 and 2.5 Layer III, mono or stereo, without its encoder's delay and padding; Ogg Vorbis: Vorbis I of 1 to 8 channels, trimmed as its granule positions say; Ogg Opus: channel mappings 0 and 1 (1 to 8 channels), its pre-skip and output gain applied; any rate, changed to the output's.");
    let files = list(mind::process::args_str().trim());
    if files.is_empty() { mind::println!("PLAY: NAME A FILE OR A DIRECTORY (PLAY --HELP)"); return; }
    let device = match mind::audio::info() {
        Ok(info) if info.present => info.rate as u32,
        Ok(_) => { mind::println!("[PLAY] NO AUDIO DEVICE"); return; }
        Err(error) => { mind::println!("[PLAY] GATEWAY ERROR: {:?}", error); return; }
    };
    // The ring's free buffers while nothing plays; more seen later (another program was playing) are taken instead.
    let mut max_free = mind::audio::wait_space(1).unwrap_or(1).max(1);
    let mut view = View::open(info, files);
    while view.now.index < view.files.len() {
        mind::println!("[PLAY] {}/{} {}", view.now.index + 1, view.files.len(), view.files[view.now.index]);
        match play(&mut view, device, &mut max_free) {
            After::Next => view.now.index += 1,
            After::Previous => view.now.index = view.now.index.saturating_sub(1),
            After::Quit => break,
        }
    }
    mind::println!("[PLAY] DONE");
}

// The files named: a directory's .wav, .flac, .mp3, .ogg, .oga and .opus files in name order.
fn list(args: &str) -> Vec<String> {
    let mut files = Vec::new();
    for name in args.split_whitespace() {
        let Ok(dir) = mind::fs::Dir::open(name) else { files.push(String::from(name)); continue };
        let mut found = Vec::new();
        let _ = dir.list(|entry| {
            let lower = entry.name_str().to_ascii_lowercase();
            if !entry.is_dir && [".wav", ".flac", ".mp3", ".ogg", ".oga", ".opus"].iter().any(|kind| lower.ends_with(kind)) { found.push(alloc::format!("{}/{}", name.trim_end_matches('/'), entry.name_str())); }
        });
        found.sort();
        if found.is_empty() { mind::println!("[PLAY] {}: NO WAV, FLAC, MP3 OR OGG FILES", name); }
        files.extend(found);
    }
    files
}

// The whole file in pages filled by the file service in one call.
fn load(path: &str) -> Result<(Pages, usize), String> {
    let file = mind::fs::File::open(path).map_err(|e| alloc::format!("CANNOT OPEN IT: {:?}", e))?;
    let size = file.size();
    if size > MAX_FILE { return Err(alloc::format!("{} BYTES, OVER {} MIB", size, MAX_FILE >> 20)); }
    let pages = Pages::new(size.max(1).next_multiple_of(4096)).ok_or_else(|| String::from("NO MEMORY FOR IT"))?;
    let lent = pages.share().map_err(|e| alloc::format!("CANNOT SHARE ITS PAGES: {:?}", e))?;
    let filled = file.fill(0, lent).map_err(|e| alloc::format!("CANNOT READ IT: {:?}", e))? as usize;
    let _ = mind::ipc::drop_cap(lent);
    Ok((pages, filled.min(size)))
}

// A file refused: why, in the log and in the list.
fn refuse(view: &mut View, why: String) -> After {
    let index = view.now.index;
    mind::println!("[PLAY] {}: {}", view.files[index], why);
    view.notes[index] = why.to_lowercase();
    view.draw();
    After::Next
}

fn play(view: &mut View, device: u32, max_free: &mut usize) -> After {
    let path = view.files[view.now.index].clone();
    let (pages, size) = match load(&path) { Ok(loaded) => loaded, Err(why) => return refuse(view, why) };
    let bytes = &pages.as_slice()[..size];
    let mut source = match Source::open(bytes, QUOTA) {
        Ok(source) => source,
        Err(refusal) => return refuse(view, refusal.describe().to_ascii_uppercase()),
    };
    let (rate, total) = (source.rate(), source.frames());
    let (minutes, seconds) = clock(total, rate);
    mind::println!("[PLAY] {}: {} {} HZ, {} CHANNELS, {}, {}:{:02}", path, source.kind(), rate, source.channels(), source.detail().to_ascii_uppercase(), minutes, seconds);
    let mut tags = Vec::new();
    for name in ["TITLE", "ARTIST", "ALBUM"] { if let Some(value) = source.tag(name) { mind::println!("[PLAY] {}: {}", name, value); tags.push(value); } }
    let started = mind::time::monotonic_ns();
    let mut resampler = match Resampler::new(rate, device, 2, QUOTA) {
        Ok(resampler) => resampler,
        Err(error) => return refuse(view, alloc::format!("{} HZ CANNOT BE PLAYED ({:?})", rate, error)),
    };
    let channels = match source.channels() { 1 => String::from("mono"), 2 => String::from("stereo"), n => alloc::format!("{} channels mixed to stereo", n) };
    view.now.format = alloc::format!("{} · {} Hz{} · {} · {}", source.kind(), rate, if rate != device { alloc::format!(" → {} Hz", device) } else { String::new() }, channels, source.detail());
    view.now.tags = tags.join(" — ");
    (view.now.rate, view.now.total, view.now.position, view.now.paused) = (rate, total, 0, false);
    view.draw();
    if rate != device { mind::println!("[PLAY] {} HZ TO {} HZ, THE FILTER MADE IN {} MS", rate, device, (mind::time::monotonic_ns() - started) / 1_000_000); }
    let room = CHUNK * device as usize / rate.min(device) as usize + 64;
    let (mut decoded, mut resampled) = (alloc::vec![0i32; CHUNK * 2], alloc::vec![0i32; room * 2]);
    // 16-bit samples not yet queued: the gateway gets whole buffers, as HD Audio pads one given in part with silence.
    let mut pcm: Vec<i16> = Vec::with_capacity((room + FRAMES_PER_BUFFER as usize) * 2);
    let ahead = (device as u64 * AHEAD_MS / 1000 / FRAMES_PER_BUFFER) as usize;
    let mut output = Output { max_free: *max_free, written: 0, underruns: 0 };
    // `origin`: the source frame the output's first frame since the last seek or pause stands for.
    let (mut origin, mut paused, mut ended, mut shown) = (0u64, false, false, u64::MAX);
    // What ends the file, and whether a key did (what is queued is then dropped).
    let (after, by_key) = loop {
        let position = origin + output.played() * rate as u64 / device as u64;
        if let Some(key) = mind::input::read_key() {
            let letter = key.latin().map(|c| c.to_ascii_lowercase());
            let target = match key.code() {
                Code::Esc => break (After::Quit, true),
                Code::Enter => break (After::Next, true),
                Code::Left => Some(position.saturating_sub(STEP_S * rate as u64)),
                Code::Right => Some(position + STEP_S * rate as u64),
                _ if key.char() == Some(' ') => {
                    paused = !paused;
                    mind::println!("[PLAY] {}", if paused { "PAUSED" } else { "GOES ON" });
                    view.now.paused = paused;
                    view.draw();
                    paused.then_some(position)
                }
                _ => match letter {
                    Some('q') => break (After::Quit, true),
                    Some('n') => break (After::Next, true),
                    Some('p') if position >= 3 * rate as u64 => Some(0),
                    Some('p') => break (After::Previous, true),
                    _ => None,
                },
            };
            // A pause or a seek: what is queued is dropped, and the file goes on from `target`.
            if let Some(target) = target {
                let _ = mind::audio::stop();
                origin = source.seek(target);
                resampler.reset();
                pcm.clear();
                output.written = 0;
                ended = false;
            }
            continue;
        }
        if paused { mind::time::sleep(50); continue; }
        if position / rate as u64 != shown {
            shown = position / rate as u64;
            view.now.position = position;
            view.draw();
        }
        if ended && pcm.is_empty() { if output.queued() == 0 { break (After::Next, false); } mind::time::sleep(20); continue; }
        if output.queued() > ahead as u64 * FRAMES_PER_BUFFER { mind::time::sleep(10); continue; }
        // At a start, a seek or a pause's end four buffers are made first, so the device does not start on one alone.
        let want = if output.written == 0 { PRIME } else { 1 } * 2 * FRAMES_PER_BUFFER as usize;
        if !ended && pcm.len() < want {
            let read = source.read(&mut decoded);
            let made = if read > 0 {
                resampler.process(&decoded[..read * 2], &mut resampled).1
            } else {
                ended = true;
                let mut made = 0;
                loop { let n = resampler.finish(&mut resampled[made * 2..]); if n == 0 { break; } made += n; }
                made
            };
            pcm.extend(resampled[..made * 2].iter().map(|&sample| ((sample + 128) >> 8).clamp(-32_768, 32_767) as i16));
            continue;
        }
        // Whole buffers, or what is left at the end.
        let whole = if ended { pcm.len() } else { pcm.len() / (2 * FRAMES_PER_BUFFER as usize) * 2 * FRAMES_PER_BUFFER as usize };
        output.note_underrun();
        match mind::audio::play(&pcm[..whole]) {
            Ok(0) => { let _ = mind::audio::wait_space(1); }
            Ok(accepted) => { pcm.drain(..accepted); output.written += accepted as u64 / 2; }
            Err(error) => { mind::println!("[PLAY] PLAY ERROR: {:?}", error); break (After::Quit, true); }
        }
    };
    let played = origin + output.played() * rate as u64 / device as u64;
    let (m, s) = clock(played, rate);
    let skipped = match &source { Source::Wav(_) => String::new(), _ => alloc::format!(", {} DAMAGED FRAMES SKIPPED", source.skipped()) };
    mind::println!("[PLAY] {} ENDED AT {}:{:02}, {} UNDERRUNS{}", path, m, s, output.underruns, skipped);
    if by_key { let _ = mind::audio::stop(); }
    *max_free = output.max_free;
    after
}

/// The gateway's queue as its free buffers tell it (`audio.wit`'s wait): `max_free` when it is empty, each buffer 4096
/// bytes of 16-bit stereo. What has played is what was written less what is queued, by the device's own clock.
struct Output { max_free: usize, written: u64, underruns: u32 }

/// Frames in one of the gateway's buffers.
const FRAMES_PER_BUFFER: u64 = 1024;
/// Buffers the first write gives at once: `audio::play`'s most, 8192 samples.
const PRIME: usize = 4;

impl Output {
    fn free(&mut self) -> usize { let free = mind::audio::wait_space(1).unwrap_or(self.max_free); self.max_free = self.max_free.max(free); free }
    fn queued(&mut self) -> u64 { let free = self.free(); ((self.max_free - free) as u64 * FRAMES_PER_BUFFER).min(self.written) }
    fn played(&mut self) -> u64 { self.written - self.queued() }
    // A write that finds the queue empty after the first came too late: the device ran dry.
    fn note_underrun(&mut self) { if self.written > 0 && self.free() >= self.max_free { self.underruns += 1; } }
}
