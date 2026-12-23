#![no_std]
#![no_main]
// play (268-APP-0255): WAV, FLAC, MP3 (268-APP-0256), Ogg Vorbis (268-APP-0257) and Ogg Opus (268-APP-0258) files
// through the audio gateway. Each file is read whole through the program's own read-only file client, decoded by its
// adapter, mixed to stereo, changed to the gateway's rate by mind::resample and written as 16-bit PCM at most AHEAD_MS
// ahead of what has played, as the gateway's free buffers tell it. Its screen (or wm window) shows
// the file and where it is; a program in front gets the keys, which a console program in the shell does not. Space
// pauses, ← and → go 10 s back and on, N or Enter is the next file, P the one before, R repeats, S shuffles, Esc or Q
// stops; the mouse does the same on the screen (268-APP-0259). A playlist may name any file that client reads, no other.
// The last list, the place in it and the lists kept with K are in the program's own directory (268-APP-0260).
extern crate alloc;

mod layout;
mod queue;
mod source;
mod view;

use alloc::string::String;
use alloc::vec::Vec;
use layout::Act;
use mind::abi::BootInfo;
use mind::input::Input;
use mind::fs::own;
use mind::keys::Key;
use mind::mem::Pages;
use mind::resample::Resampler;
use queue::{Kept, Repeat, LAST};
use source::{clock, Source};
use view::View;

// A screen of its own (no REQUEST_CONSOLE), for the keys; its own directory for the lists; memory for a whole file.
mind::request!(REQUEST_OWN, memory: 192);

/// The largest file read.
const MAX_FILE: usize = 160 << 20;
/// The file the place in the last list is kept in.
const PLACE: &str = "place.txt";
/// The largest playlist read.
const MAX_PLAYLIST: usize = 1 << 20;
/// Memory for a decoder's blocks and a resampler's table.
const QUOTA: usize = 8 << 20;
/// Frames decoded at a time.
const CHUNK: usize = 1024;
/// How far ahead of what has played the output is written.
const AHEAD_MS: u64 = 400;
/// What a step of ← or → moves, in seconds.
const STEP_S: u64 = 10;
/// The place is kept this often while a file plays.
const KEEP_S: u64 = 60;

enum After { Ended, Refused, Next, Previous, File(usize), List(Kept), Quit }

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("play — WAV, FLAC, MP3, Ogg Vorbis and Ogg Opus files through the audio gateway.\nUsage: play [FILE|DIRECTORY|PLAYLIST|@NAME ...]\nAlone it goes on with the last list where it stopped. A directory plays its .wav, .flac, .mp3, .ogg, .oga and .opus files in name order; a playlist (.m3u8 or .m3u, UTF-8) the files its lines name, from its own directory on; @NAME a list kept under that name. A name with spaces is given alone. Space pauses, ← and → go 10 s back and on, N or Enter plays the next file, P the one before (or this one again after 3 s), R repeats all, one or none, S shuffles, K keeps the list under a name, L shows the kept lists to play or remove, Esc or Q stops. The mouse: a press on the bar goes there, on a file plays it, on a word of the bottom lines does what it says; the wheel moves the list.\nWAV: PCM of 8 to 32 bits or 32-bit floating point; FLAC: 4 to 32 bits; 1 to 8 channels, mixed down to stereo; MP3: MPEG-1, 2 and 2.5 Layer III, mono or stereo, without its encoder's delay and padding; Ogg Vorbis: Vorbis I of 1 to 8 channels, trimmed as its granule positions say; Ogg Opus: channel mappings 0 and 1 (1 to 8 channels), its pre-skip and output gain applied; any rate, changed to the output's.");
    let args = mind::process::args_str().trim();
    let (kept, index, second) = if args.is_empty() { last().unwrap_or_default() } else { (Kept { files: list(args), ..Kept::default() }, 0, 0) };
    if kept.files.is_empty() { mind::println!("PLAY: NAME A FILE OR A DIRECTORY (PLAY --HELP)"); return; }
    let device = match mind::audio::info() {
        Ok(info) if info.present => info.rate as u32,
        Ok(_) => { mind::println!("[PLAY] NO AUDIO DEVICE"); return; }
        Err(error) => { mind::println!("[PLAY] GATEWAY ERROR: {:?}", error); return; }
    };
    // The ring's free buffers while nothing plays; more seen later (another program was playing) are taken instead.
    let mut max_free = mind::audio::wait_space(1).unwrap_or(1).max(1);
    let mut view = View::open(info, kept, index);
    keep_last(&view);
    let (mut next, mut from) = (view.queue.current(), second);
    while let Some(index) = next {
        view.begin(index);
        mind::println!("[PLAY] {}/{} {}", index + 1, view.files.len(), view.files[index]);
        let second = core::mem::take(&mut from);
        keep_place(index, second);
        next = match play(&mut view, device, &mut max_free, second) {
            After::Ended => view.queue.ended(),
            After::Refused => view.queue.refused(),
            After::Next => view.queue.next(),
            After::Previous => view.queue.previous(),
            After::File(index) => view.queue.choose(index),
            After::List(kept) => {
                view.take(kept, 0);
                keep_last(&view);
                view.queue.first()
            }
            After::Quit => break,
        };
        // The list has ended: `play` alone begins it again.
        if next.is_none() { keep_place(view.queue.first().unwrap_or(0), 0); }
    }
    mind::input::pointer(false);
    mind::println!("[PLAY] DONE");
}

// The text of `name` in the program's own directory.
fn own_text(name: &str) -> Result<Vec<u8>, String> {
    let mut bytes = alloc::vec![0u8; MAX_PLAYLIST];
    let size = own::read(name, &mut bytes).map_err(|e| alloc::format!("CANNOT READ IT: {:?}", e))?;
    bytes.truncate(size);
    Ok(bytes)
}

// The list kept under `name`.
fn kept(name: &str) -> Result<Kept, String> {
    let file = queue::kept_as(name).ok_or_else(|| String::from("NO SUCH NAME FOR A LIST"))?;
    Kept::read(&own_text(&file)?).ok_or_else(|| String::from("NO FILES IN IT"))
}

// The last list, the file and the second it stopped at.
fn last() -> Option<(Kept, usize, u64)> {
    let kept = Kept::read(&own_text(&alloc::format!("{}.m3u8", LAST)).ok()?)?;
    let (index, second) = queue::place_read(&own_text(PLACE).unwrap_or_default(), kept.files.len());
    mind::println!("[PLAY] THE LAST LIST: {} FILES, FROM FILE {} AT {}:{:02}", kept.files.len(), index + 1, second / 60, second % 60);
    Some((kept, index, second))
}

// The list as the last one, to go on with; a program run by its path has no directory for it, which is no fault.
fn keep_last(view: &View) {
    if !own::given() { return; }
    if let Err(error) = own::write(&alloc::format!("{}.m3u8", LAST), Kept::new(&view.files, &view.queue).text().as_bytes()) { mind::println!("[PLAY] THE LIST IS NOT KEPT: {:?}", error); }
}

fn keep_place(index: usize, second: u64) {
    if !own::given() { return; }
    if let Err(error) = own::write(PLACE, queue::place_text(index, second).as_bytes()) { mind::println!("[PLAY] THE PLACE IS NOT KEPT: {:?}", error); }
}

// The names of the kept lists, in order.
fn names() -> Vec<String> {
    let mut names = Vec::new();
    let _ = own::list(|entry| {
        if let Some(name) = entry.name_str().strip_suffix(".m3u8").filter(|name| !entry.is_dir && queue::kept_as(name).is_some()) { names.push(String::from(name)); }
    });
    names.sort();
    names
}

// What K, L and the keys of their panes ask for; the list to play instead, when one was picked.
fn lists(view: &mut View, act: Act) -> Option<Kept> {
    let name = view.name().unwrap_or_default();
    match act {
        Act::Leave => view.leave(String::new()),
        Act::Lists => view.show_lists(names()),
        Act::Name => {
            let taken = names();
            let free = (1..).map(|i| alloc::format!("list {}", i)).find(|name| !taken.contains(name)).unwrap_or_default();
            view.ask_name(&free);
        }
        Act::Keep => {
            let Some(file) = queue::kept_as(&name) else { view.say(String::from("a name is 1 to 40 characters, without / \\ : * ? \" < > |")); return None };
            if view.replaces != file && names().iter().any(|kept| kept.to_lowercase() == name.trim().to_lowercase()) {
                view.replaces = file;
                view.say(alloc::format!("{} is kept already: Enter again replaces it", name.trim()));
                return None;
            }
            match own::write(&file, Kept { files: view.files.clone(), ..Kept::default() }.text().as_bytes()) {
                Ok(()) => { mind::println!("[PLAY] KEPT AS {}", name.trim()); view.leave(alloc::format!("kept as {}", name.trim())); }
                Err(error) => { mind::println!("[PLAY] {} NOT KEPT: {:?}", name.trim(), error); view.say(alloc::format!("not kept: {:?}", error)); }
            }
        }
        Act::Remove => if let Some(file) = queue::kept_as(&name) {
            match own::remove(&file) {
                Ok(()) => mind::println!("[PLAY] {} REMOVED", name),
                Err(error) => { mind::println!("[PLAY] {} NOT REMOVED: {:?}", name, error); view.say(alloc::format!("not removed: {:?}", error)); return None; }
            }
            view.show_lists(names());
        },
        Act::Load if !name.is_empty() => match kept(&name) {
            Ok(kept) => { mind::println!("[PLAY] LIST {}: {} FILES", name, kept.files.len()); return Some(kept); }
            Err(why) => { mind::println!("[PLAY] LIST {}: {}", name, why); view.say(why.to_lowercase()); }
        },
        _ => {}
    }
    None
}

// The files named: a playlist's or a kept list's, and a directory's sounds in name order. A line that is one name with
// spaces is tried whole first, as fm gives it.
fn list(args: &str) -> Vec<String> {
    let whole = args.contains(char::is_whitespace) && match args.strip_prefix('@') {
        Some(name) => kept(name).is_ok(),
        None => mind::fs::File::open(args).is_ok() || mind::fs::Dir::open(args).is_ok(),
    };
    let names: Vec<&str> = if whole { alloc::vec![args] } else { args.split_whitespace().collect() };
    let mut files = Vec::new();
    for name in names {
        if let Some(list) = name.strip_prefix('@') {
            match kept(list) {
                Ok(kept) => { mind::println!("[PLAY] LIST {}: {} FILES", list, kept.files.len()); files.extend(kept.files); }
                Err(why) => mind::println!("[PLAY] LIST {}: {}", list, why),
            }
            continue;
        }
        if queue::is_playlist(name) {
            match text(name) {
                Ok(bytes) => {
                    let (named, skipped) = queue::playlist(name, &bytes);
                    mind::println!("[PLAY] {}: {} FILES, {} LINES SKIPPED", name, named.len(), skipped);
                    files.extend(named);
                }
                Err(why) => mind::println!("[PLAY] {}: {}", name, why),
            }
            continue;
        }
        let Ok(dir) = mind::fs::Dir::open(name) else { files.push(String::from(name)); continue };
        let mut found = Vec::new();
        let _ = dir.list(|entry| {
            if !entry.is_dir && queue::is_sound(entry.name_str()) { found.push(alloc::format!("{}/{}", name.trim_end_matches('/'), entry.name_str())); }
        });
        found.sort();
        if found.is_empty() { mind::println!("[PLAY] {}: NO WAV, FLAC, MP3 OR OGG FILES", name); }
        files.extend(found);
    }
    files
}

// A playlist's bytes.
fn text(path: &str) -> Result<Vec<u8>, String> {
    let file = mind::fs::File::open(path).map_err(|e| alloc::format!("CANNOT OPEN IT: {:?}", e))?;
    if file.size() > MAX_PLAYLIST { return Err(alloc::format!("{} BYTES, OVER {} KIB", file.size(), MAX_PLAYLIST >> 10)); }
    let (mut bytes, mut at) = (alloc::vec![0u8; file.size()], 0);
    while at < bytes.len() {
        match file.read_at(at, &mut bytes[at..]).map_err(|e| alloc::format!("CANNOT READ IT: {:?}", e))? { 0 => break, n => at += n }
    }
    bytes.truncate(at);
    Ok(bytes)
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
    After::Refused
}

// The next thing a key or the pointer asks for; events that ask for nothing are read past.
fn asked(view: &mut View) -> Option<Act> {
    while let Some(input) = mind::input::read_input() {
        let act = match input { Input::Key(event) => Key::from_event(event.to_word()).and_then(|key| view.key(key)), Input::Pointer(p) => view.pointer(p) };
        if act.is_some() { return act; }
    }
    view.settle();
    None
}

// File `view.now.index` from `second` on.
fn play(view: &mut View, device: u32, max_free: &mut usize, second: u64) -> After {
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
    // `origin`: the source frame the output's first frame since the last seek or pause stands for.
    let mut origin = if second > 0 { source.seek(second * rate as u64) } else { 0 };
    (view.now.rate, view.now.total, view.now.position, view.now.paused) = (rate, total, origin, false);
    view.draw();
    if rate != device { mind::println!("[PLAY] {} HZ TO {} HZ, THE FILTER MADE IN {} MS", rate, device, (mind::time::monotonic_ns() - started) / 1_000_000); }
    let room = CHUNK * device as usize / rate.min(device) as usize + 64;
    let (mut decoded, mut resampled) = (alloc::vec![0i32; CHUNK * 2], alloc::vec![0i32; room * 2]);
    // 16-bit samples not yet queued: the gateway gets whole buffers, as HD Audio pads one given in part with silence.
    let mut pcm: Vec<i16> = Vec::with_capacity((room + FRAMES_PER_BUFFER as usize) * 2);
    let ahead = (device as u64 * AHEAD_MS / 1000 / FRAMES_PER_BUFFER) as usize;
    let mut output = Output { max_free: *max_free, written: 0, underruns: 0 };
    // `kept`: the minute of the place last kept.
    let (mut paused, mut ended, mut shown, mut kept) = (false, false, u64::MAX, origin / rate as u64 / KEEP_S);
    // What ends the file, and whether a key did (what is queued is then dropped).
    let (after, by_key) = loop {
        let position = origin + output.played() * rate as u64 / device as u64;
        if let Some(act) = asked(view) {
            let step = STEP_S * rate as u64;
            let target = match act {
                Act::Quit => break (After::Quit, true),
                Act::Next => break (After::Next, true),
                Act::Row(index) => break (After::File(index), true),
                Act::Previous if position >= 3 * rate as u64 => Some(0),
                Act::Previous => break (After::Previous, true),
                Act::Back => Some(position.saturating_sub(step)),
                Act::On => Some(position + step),
                Act::Seek { cell, of } => (total > 0).then(|| total * cell as u64 / of.max(1) as u64),
                Act::Pause => {
                    paused = !paused;
                    mind::println!("[PLAY] {}", if paused { "PAUSED" } else { "GOES ON" });
                    view.now.paused = paused;
                    view.draw();
                    if paused { keep_place(view.now.index, position / rate as u64); }
                    paused.then_some(position)
                }
                Act::Repeat => {
                    view.queue.turn_repeat();
                    mind::println!("[PLAY] REPEAT {}", match view.queue.repeat { Repeat::Off => "OFF", Repeat::All => "ALL", Repeat::One => "ONE" });
                    view.draw();
                    keep_last(view);
                    None
                }
                Act::Shuffle => {
                    view.queue.turn_shuffle(mind::time::monotonic_ns() as u64);
                    mind::println!("[PLAY] {}", if view.queue.shuffled() { "SHUFFLED" } else { "IN ORDER" });
                    view.draw();
                    keep_last(view);
                    None
                }
                act => { if let Some(kept) = lists(view, act) { break (After::List(kept), true); } None }
            };
            // A pause or a seek: what is queued is dropped, and the file goes on from `target`.
            if let Some(target) = target {
                let _ = mind::audio::stop();
                origin = source.seek(target);
                resampler.reset();
                pcm.clear();
                output.written = 0;
                (ended, shown) = (false, u64::MAX);
            }
            continue;
        }
        if position / rate as u64 != shown {
            shown = position / rate as u64;
            view.now.position = position;
            view.draw();
            if shown / KEEP_S != kept { kept = shown / KEEP_S; keep_place(view.now.index, shown); }
        }
        if paused { mind::time::sleep(50); continue; }
        if ended && pcm.is_empty() { if output.queued() == 0 { break (After::Ended, false); } mind::time::sleep(20); continue; }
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
    if matches!(after, After::Quit) { keep_place(view.now.index, played / rate as u64); }
    *max_free = output.max_free;
    // A file that reads and holds no sound would repeat without end.
    if matches!(after, After::Ended) && origin == 0 && output.written == 0 { return refuse(view, String::from("NO SOUND IN IT")); }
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
