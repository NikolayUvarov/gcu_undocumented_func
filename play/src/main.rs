#![no_std]
#![no_main]
// play (268-APP-0255): WAV, FLAC, MP3 (268-APP-0256), Ogg Vorbis (268-APP-0257), Ogg Opus (268-APP-0258) and Apple Lossless (268-APP-0267) files
// through the audio gateway. Each file is read whole through the program's own read-only file client, decoded by its
// adapter, mixed to stereo, changed to the gateway's rate by mind::resample and written as 16-bit PCM at most AHEAD_MS
// ahead of what has played, as the gateway's free buffers tell it; the file after it follows with no gap (268-APP-0261). Its screen (or wm window) shows
// the file and where it is; a program in front gets the keys, which a console program in the shell does not. Space
// pauses, ← and → go 10 s back and on, N or Enter is the next file, P the one before, R repeats, S shuffles, Esc or Q
// stops; the mouse does the same on the screen (268-APP-0259). A playlist may name any file that client reads, no other.
// The last list, the place in it and the lists kept with K are in the program's own directory (268-APP-0260). The cover in
// a file's tags shows beside the list (268-APP-0264). [ and ] change the speed, not the pitch (268-APP-0403).
extern crate alloc;

mod ahead;
mod buttons;
mod keep;
mod layout;
mod level;
mod output;
mod queue;
mod source;
mod stream;
mod view;

use alloc::string::String;
use alloc::vec::Vec;
use ahead::{Ahead, Track, QUOTA};
use keep::Call;
use layout::{Act, Buttons, CLOSE, NOTHING};
use mind::abi::BootInfo;
use mind::input::Input;
use mind::fs::own;
use mind::keys::Key;
use mind::picture::Picture;
use mind::stretch;
use mind::unsaved::Own;
use queue::{Kept, Repeat, LAST};
use level::Levels;
use output::{Output, BUFFER, FRAMES_PER_BUFFER, PRIME};
use source::{clock, Source};
use stream::Stream;
use view::{Now, View};

// A screen of its own (no REQUEST_CONSOLE), for the keys; its own directory for the lists; memory for a whole file.
mind::request!(REQUEST_OWN, memory: 192);

/// The file the place in the last list is kept in.
const PLACE: &str = "place.txt";
/// The file that says whose gains are applied: a preference, not a list's, so it holds for whatever plays next.
const LEVELS: &str = "levels.txt";
/// The largest playlist read.
const MAX_PLAYLIST: usize = 1 << 20;
/// The next file is read in the last seconds of the one playing.
const NEXT_S: u64 = 30;
/// How far ahead of what has played the output is written.
const AHEAD_MS: u64 = 600;
/// What a step of ← or → moves, in seconds.
const STEP_S: u64 = 10;
/// The place is kept this often while a file plays.
const KEEP_S: u64 = 60;

enum After { Ended, Refused, Next, Previous, File(usize), List(Kept), Quit }

mind::entry!(main);
fn main(boot: &'static BootInfo) {
    mind::about!("play — WAV, FLAC, MP3, Ogg Vorbis, Ogg Opus and Apple Lossless (MP4) files through the audio gateway.\nUsage: play [FILE|DIRECTORY|PLAYLIST|@NAME ...]\nAlone it goes on with the last list where it stopped. A directory plays its .wav, .flac, .mp3, .ogg, .oga, .opus and .m4a files in name order; a playlist (.m3u8 or .m3u, UTF-8) the files its lines name, from its own directory on; @NAME a list kept under that name. A name with spaces is given alone. Space pauses, ← and → go 10 s back and on, N or Enter plays the next file, P the one before (or this one again after 3 s), R repeats all, one or none, S shuffles, K keeps the list under a name, L shows the kept lists to play or remove, G makes files of different loudness sound alike by their ReplayGain or R128 tags, by track, by album or not at all, ] and [ make it faster and slower at its own pitch, from half its speed to twice, Esc or Q stops. The mouse: a press on the bar goes there, on a file plays it, on a word of the bottom lines does what it says; the wheel moves the list.\nWAV: PCM of 8 to 32 bits or 32-bit floating point; FLAC: 4 to 32 bits; 1 to 8 channels, mixed down to stereo; MP3: MPEG-1, 2 and 2.5 Layer III, mono or stereo, without its encoder's delay and padding; Ogg Vorbis: Vorbis I of 1 to 8 channels, trimmed as its granule positions say; Ogg Opus: channel mappings 0 and 1 (1 to 8 channels), its pre-skip and output gain applied; any rate, changed to the output's.");
    let args = mind::process::args_str().trim();
    let (kept, index, second, speed) = if args.is_empty() { last() } else { None }.unwrap_or_else(|| (Kept { files: list(args), ..Kept::default() }, 0, 0, 100));
    // Started in a window, `play` says there what is missing rather than ending unseen (268-APP-0269).
    let windowed = mind::windowed::requested();
    if kept.files.is_empty() { mind::println!("PLAY: NAME A FILE OR A DIRECTORY (PLAY --HELP)"); if !windowed { return; } }
    let device = match mind::audio::info() {
        Ok(info) if info.present => info.rate as u32,
        info => {
            let why = match info { Ok(_) => String::from("NO AUDIO DEVICE"), Err(error) => alloc::format!("GATEWAY ERROR: {:?}", error) };
            mind::println!("[PLAY] {}", why);
            if windowed { wait(&mut View::open(boot, Kept::default(), 0), why.to_lowercase(), CLOSE); }
            return;
        }
    };
    let mut output = Output::new();
    let (mut stream, mut ahead) = (Stream::new(device, QUOTA), Ahead::Nothing);
    let mut view = View::open(boot, kept, index);
    view.speed = speed;
    stream.set_speed(speed);
    view.levels = Levels::read(&own_text(LEVELS).unwrap_or_default());
    if view.files.is_empty() {
        let why = if args.is_empty() { String::from("Nothing to play yet") } else { alloc::format!("No sound files in {}", args) };
        let Some(kept) = wait(&mut view, why, NOTHING) else { mind::println!("[PLAY] DONE"); return };
        view.now = Now::default();
        view.take(kept, 0);
    }
    keep_last(&mut view);
    let (mut next, mut from) = (view.queue.current(), second);
    while let Some(index) = next {
        let second = core::mem::take(&mut from);
        begin(&mut view, index, second);
        let after = match ahead.take(index, &view.files[index]) {
            Ok(track) => play(&mut view, &mut stream, &mut output, device, track, second, &mut ahead),
            Err(why) => refuse(&mut view, why),
        };
        next = match after {
            After::Ended => view.queue.ended(),
            After::Refused => view.queue.refused(),
            After::Next => view.queue.next(),
            After::Previous => view.queue.previous(),
            After::File(index) => view.queue.choose(index),
            After::List(kept) => {
                view.take(kept, 0);
                (view.speed, ahead) = (100, Ahead::Nothing); // its number means a file of the list before
                stream.set_speed(100);
                keep_last(&mut view);
                view.queue.first()
            }
            After::Quit => break,
        };
        // The list has ended: `play` alone begins it again.
        if next.is_none() { let first = view.queue.first().unwrap_or(0); keep_place(&mut view, first, 0); }
    }
    while keep_on(&mut view) {}
    mind::input::pointer(false);
    mind::println!("[PLAY] DONE");
}

// The window with nothing playing, `why` in it, until it is closed or a kept list is picked.
fn wait(view: &mut View, why: String, buttons: Buttons) -> Option<Kept> {
    view.nothing = (why, buttons);
    if buttons == NOTHING { (view.now.format, view.now.tags) = (String::from("In fm, Enter on a sound plays it"), String::from("or start it with a name: play music")); }
    view.draw();
    loop {
        match asked(view) {
            Some(Act::Quit) => return None,
            Some(act @ (Act::Lists | Act::Leave | Act::Load | Act::Remove)) if buttons == NOTHING => if let Some(kept) = lists(view, act) { return Some(kept); },
            Some(_) => {}
            None => { mind::time::sleep(50); }
        }
    }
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

// The last list, the file and the second it stopped at, and its speed.
fn last() -> Option<(Kept, usize, u64, u32)> {
    let kept = Kept::read(&own_text(&alloc::format!("{}.m3u8", LAST)).ok()?)?;
    let (index, second, speed) = queue::place_read(&own_text(PLACE).unwrap_or_default(), kept.files.len());
    mind::println!("[PLAY] THE LAST LIST: {} FILES, FROM FILE {} AT {}:{:02}{}", kept.files.len(), index + 1, second / 60, second % 60, if speed == 100 { String::new() } else { alloc::format!(", AT {} % OF ITS SPEED", speed) });
    Some((kept, index, second, speed))
}

// The list as the last one, to go on with.
fn keep_last(view: &mut View) { view.keep.ask(&alloc::format!("{}.m3u8", LAST), Kept::new(&view.files, &view.queue).text()); }

// One of the calls that write what is to be kept; false: there is none, or no directory for it, which is no fault.
fn keep_on(view: &mut View) -> bool {
    let View { keep, own: Some(own), .. } = view else { return false };
    let made = keep.step(|name, call| match call {
        Call::Remove => { own.remove(name); Ok(()) }
        Call::Create => own.create(name),
        Call::Write(at, part) => own.write(at, part),
        Call::Finish => own.finish(),
    });
    if let Some(Err((name, why))) = &made {
        let _ = own.finish(); // its file is closed
        mind::println!("[PLAY] {} IS NOT KEPT: {}", name, why);
    }
    made.is_some()
}

fn keep_place(view: &mut View, index: usize, second: u64) { view.keep.ask(PLACE, queue::place_text(index, second, view.speed)); }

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
        if found.is_empty() { mind::println!("[PLAY] {}: NO WAV, FLAC, MP3, OGG OR M4A FILES", name); }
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

// File `index` begins, from `second` on: in the log, on the screen and as the place to go on from.
fn begin(view: &mut View, index: usize, second: u64) {
    view.begin(index);
    mind::println!("[PLAY] {}/{} {}", index + 1, view.files.len(), view.files[index]);
    keep_place(view, index, second);
}

// What the file is, in the log and on the screen, from `origin` on; `filter`: the milliseconds a filter for its rate took.
fn announce(view: &mut View, track: &Track, device: u32, origin: u64, filter: Option<u64>) {
    let (source, rate) = (&track.source, track.rate);
    let (minutes, seconds) = clock(track.total, rate);
    mind::println!("[PLAY] {}: {} {} HZ, {} CHANNELS, {}, {}:{:02}", track.path, source.kind(), rate, source.channels(), source.detail().to_ascii_uppercase(), minutes, seconds);
    let ((streams, left_out), link) = (source.links(), source.link_at(origin));
    if streams + left_out > 1 { mind::println!("[PLAY] {}: {} STREAMS ONE AFTER ANOTHER, {} LEFT OUT", track.path, streams, left_out); }
    if streams == 1 { for name in ["TITLE", "ARTIST", "ALBUM"] { if let Some(value) = source.tag(name) { mind::println!("[PLAY] {}: {}", name, value); } } }
    if let Some(ms) = filter { mind::println!("[PLAY] {} HZ TO {} HZ, THE FILTER MADE IN {} MS", rate, device, ms); }
    if streams > 1 { say_stream(view, track, link); } else { view.now.tags = source.link_tags(0); }
    say_level(view, track, link);
    let channels = match source.channels() { 1 => String::from("mono"), 2 => String::from("stereo"), n => alloc::format!("{} channels mixed to stereo", n) };
    view.now.format = alloc::format!("{} · {} Hz{} · {} · {}", source.kind(), rate, if rate != device { alloc::format!(" → {} Hz", device) } else { String::new() }, channels, source.detail());
    if streams > 1 { view.now.format += &alloc::format!(" · {} streams", streams); }
    (view.now.rate, view.now.total, view.now.position, view.now.paused) = (rate, track.total, origin, false);
    view.draw();
}

// Stream `link` of a chained file is heard, in the log and on the screen.
fn say_stream(view: &mut View, track: &Track, link: usize) {
    view.now.tags = track.source.link_tags(link);
    mind::println!("[PLAY] STREAM {}/{}: {}", link + 1, track.source.links().0, if view.now.tags.is_empty() { "NO TITLE" } else { &view.now.tags });
}

// How loud stream `link` of the file plays, in the log and on the screen, when levels are asked for.
fn say_level(view: &mut View, track: &Track, link: usize) {
    let level = track.level.get(link).copied().unwrap_or_default();
    view.now.level = level.text();
    if view.levels != Levels::Off { mind::println!("[PLAY] LEVEL BY {}: {}", view.levels.word().to_ascii_uppercase(), match level.stated { Some(_) => view.now.level.as_str(), None => "NONE IN ITS TAGS" }); }
}

// The cover in a file's tags on the screen, or none in its place.
fn show_cover(view: &mut View, path: &str, cover: Option<Result<Picture, &str>>, started: u64) {
    match &cover {
        Some(Ok(cover)) => mind::println!("[PLAY] {}: A {} COVER OF {}x{} PIXELS, READ IN {} MS", path, cover.kind, cover.stored.0, cover.stored.1, (mind::time::monotonic_ns() - started) / 1_000_000),
        Some(Err(why)) => mind::println!("[PLAY] {}: ITS COVER IS NOT SHOWN: {}", path, why.to_ascii_uppercase()),
        None => {}
    }
    view.set_cover(cover.and_then(Result::ok));
}

// The end of a file in the log, at its frame `position`.
fn ended(track: &Track, position: u64, underruns: u32) {
    let (m, s) = clock(position, track.rate);
    let skipped = match &track.source { Source::Wav(_) => String::new(), source => alloc::format!(", {} DAMAGED FRAMES SKIPPED", source.skipped()) };
    mind::println!("[PLAY] {} ENDED AT {}:{:02}, {} UNDERRUNS{}", track.path, m, s, underruns, skipped);
}

// The file whose sound is being made after the one heard: the stream's place it begins at, and the milliseconds its filter took.
type Joined = (Track, u64, Option<u64>);

// A track joined to the stream: where it begins, and how long its filter took, if it is a new one.
fn join(stream: &mut Stream, track: &mut Track) -> Result<(u64, Option<u64>), String> {
    let new = stream.needs_filter(track.rate);
    let mut ms = None;
    match track.filter.take() {
        Some((filter, took)) if new => { stream.give(track.rate, filter); ms = Some(took); }
        _ => {}
    }
    let started = mind::time::monotonic_ns();
    let at = stream.begin(track.rate).map_err(|error| alloc::format!("{} HZ CANNOT BE PLAYED ({:?})", track.rate, error))?;
    Ok((at, new.then(|| ms.unwrap_or_else(|| (mind::time::monotonic_ns() - started) / 1_000_000))))
}

// Turned, kept, and applied to what is made from now on: what is queued, at most AHEAD_MS, plays as it is.
fn turn_levels(view: &mut View, now: &mut Track, link: usize, joined: Option<&mut Track>) {
    view.levels = view.levels.turn();
    view.keep.ask(LEVELS, String::from(view.levels.word()));
    now.set_level(view.levels);
    if let Some(track) = joined { track.set_level(view.levels); }
    if view.levels == Levels::Off { mind::println!("[PLAY] LEVELS OFF"); }
    say_level(view, now, link);
    view.draw();
}

// `now` from `second` on, and the files that follow it with no gap, until one ends with none ready, or a key.
fn play(view: &mut View, stream: &mut Stream, output: &mut Output, device: u32, mut now: Track, second: u64, ahead: &mut Ahead) -> After {
    stream.clear();
    output.written = 0;
    let filter = match join(stream, &mut now) { Ok((_, filter)) => filter, Err(why) => return refuse(view, why) };
    // `now`'s frame `origin` sounds at the stream's place `start`.
    let mut origin = if second > 0 { now.source.seek(second * now.rate as u64) } else { 0 };
    let mut start = 0u64;
    now.set_level(view.levels);
    announce(view, &now, device, origin, filter);
    let mut joined: Option<Joined> = None;
    let most = (device as u64 * AHEAD_MS / 1000 / FRAMES_PER_BUFFER * FRAMES_PER_BUFFER).min(output.room().saturating_sub(2 * FRAMES_PER_BUFFER));
    // `kept`: the minute of the place last kept; `before`: the underruns of the files before.
    let (mut paused, mut shown, mut kept, mut before) = (false, u64::MAX, origin / now.rate as u64 / KEEP_S, output.underruns);
    // The cover is still to be shown: once enough sound is queued; the one of the file before stays until then.
    let mut uncovered = view.shows();
    // The stream of a chained file that is heard.
    let mut link = now.source.link_at(origin);
    // What ends the playing, and whether a key did (what is queued is then dropped).
    let (after, by_key) = loop {
        let played = played(output, stream);
        if let Some((track, at, filter)) = joined.take_if(|(_, at, _)| played >= *at) {
            ended(&now, origin + at.saturating_sub(start) * now.rate as u64 / device as u64, output.underruns - before);
            view.queue.ended();
            (now, start, origin, before) = (track, at, 0, output.underruns);
            begin(view, now.index, 0);
            announce(view, &now, device, 0, filter);
            (shown, kept, uncovered, link) = (u64::MAX, 0, view.shows(), 0);
        }
        let (rate, total) = (now.rate as u64, now.total);
        let position = origin + played.saturating_sub(start) * rate / device as u64;
        if let Some(act) = asked(view) {
            let step = STEP_S * rate;
            let mut target = match act {
                Act::Quit => break (After::Quit, true),
                Act::Next => break (After::Next, true),
                Act::Row(index) => break (After::File(index), true),
                Act::Previous if position >= 3 * rate => Some(0),
                Act::Previous => break (After::Previous, true),
                Act::Back => Some(position.saturating_sub(step)),
                Act::On => Some(position + step),
                Act::Seek { cell, of } => (total > 0).then(|| total * cell as u64 / of.max(1) as u64),
                Act::Pause => {
                    paused = !paused;
                    mind::println!("[PLAY] {}", if paused { "PAUSED" } else { "GOES ON" });
                    view.now.paused = paused;
                    view.draw();
                    if paused { keep_place(view, view.now.index, position / rate); }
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
                Act::Slower | Act::Faster => {
                    let speed = stretch::step(view.speed, act == Act::Faster);
                    let other = speed != view.speed;
                    if other {
                        view.speed = speed;
                        mind::println!("[PLAY] {} % OF ITS SPEED FROM {} MS", speed, position * 1000 / rate);
                        view.draw();
                        keep_place(view, view.now.index, position / rate);
                    }
                    other.then_some(position)
                }
                Act::Levels => { turn_levels(view, &mut now, link, joined.as_mut().map(|(track, ..)| track)); None }
                act => { if let Some(kept) = lists(view, act) { break (After::List(kept), true); } None }
            };
            // Another file comes next now than the one whose sound is being made.
            if joined.as_ref().is_some_and(|(track, ..)| view.queue.after() != Some(track.index)) { target = target.or(Some(position)); }
            // A pause, a seek, another speed or another next file: what is queued is dropped, and the file goes on from `target`.
            if let Some(target) = target {
                let _ = mind::audio::stop();
                if let Some((track, ..)) = joined.take() { put_back(ahead, track); }
                stream.set_speed(view.speed);
                stream.clear();
                output.written = 0;
                if let Err(why) = join(stream, &mut now) { break (refuse(view, why), true); }
                (origin, start, shown) = (now.source.seek(target), 0, u64::MAX);
            }
            continue;
        }
        let heard = now.source.link_at(position);
        if position / rate != shown || heard != link {
            if heard != link {
                (link, uncovered) = (heard, view.shows());
                say_stream(view, &now, link);
                say_level(view, &now, link);
            }
            shown = position / rate;
            view.now.position = position;
            view.draw();
            if shown / KEEP_S != kept { kept = shown / KEEP_S; keep_place(view, view.now.index, shown); }
        }
        let near = total.saturating_sub(position) <= NEXT_S * rate * view.speed as u64 / 100;
        if uncovered && (paused || output.queued() > most || stream.ended()) {
            uncovered = false;
            // The picture is in the file's own pages, or copied from them, and the sound goes on from them meanwhile.
            let (path, started, picture) = (now.path.clone(), mind::time::monotonic_ns(), if now.source.link() == link { now.source.picture() } else { None });
            // The files that follow come in as well: a cover may take longer to read than its file to play (000-APP-0388).
            let cover = picture.map(|picture| Picture::decode(&picture, 0, view::COVER, &mut || while !paused {
                let full = output.queued() > most;
                if !matches!(make(view, stream, output, &mut now, &mut joined, ahead, most, near), Ok(true)) || full { break; }
            }));
            show_cover(view, &path, cover, started);
            continue;
        }
        if paused { if !keep_on(view) { mind::time::sleep(50); } continue; }
        if stream.ended() && stream.pcm.is_empty() && output.queued() == 0 && joined.is_none() { break (After::Ended, false); }
        match make(view, stream, output, &mut now, &mut joined, ahead, most, near) {
            Ok(true) => {}
            // Enough is queued, and the disk is not busy with the next file: time for what is to be kept.
            Ok(false) => if ahead.reads() || !keep_on(view) { mind::time::sleep(10); }
            Err(error) => { mind::println!("[PLAY] PLAY ERROR: {:?}", error); break (After::Quit, true); }
        }
    };
    let played = origin + played(output, stream).saturating_sub(start) * now.rate as u64 / device as u64;
    if by_key { let _ = mind::audio::stop(); }
    ended(&now, played, output.underruns - before);
    if let Some((track, ..)) = joined { put_back(ahead, track); }
    if matches!(after, After::Quit) { keep_place(view, view.now.index, played / now.rate as u64); }
    // A file that reads and holds no sound would repeat without end.
    if matches!(after, After::Ended) && origin == 0 && stream.made() == start { return refuse(view, String::from("NO SOUND IN IT")); }
    after
}

// The next file again from its start, as it was before its sound was made.
fn put_back(ahead: &mut Ahead, mut track: Track) { track.source.seek(0); *ahead = Ahead::Ready(track); }

// How far the stream was heard since the last start or seek.
fn played(output: &mut Output, stream: &Stream) -> u64 { let queued = output.queued(); stream.place(output.written - queued) }

// Whole buffers of the sound made, or what is left at its end, to the device.
fn write(output: &mut Output, stream: &mut Stream) -> mind::Result<()> {
    let done = output.write(&stream.pcm, stream.ended())?;
    stream.pcm.drain(..done);
    Ok(())
}

// One step of the sound: some of it written while no more than `most` is queued, or made, of `now` or of the file joined to it;
// after its end the next file joined. `near`: `now` is near its end, and the next file is read. False: nothing is to be done yet.
fn make(view: &View, stream: &mut Stream, output: &mut Output, now: &mut Track, joined: &mut Option<Joined>, ahead: &mut Ahead, most: u64, near: bool) -> mind::Result<bool> {
    let queued = output.queued();
    let full = queued > most;
    // With nothing queued (a start, a seek, a pause's end, an underrun) PRIME buffers are made before the device goes on.
    let want = if queued == 0 { PRIME } else { 1 } * BUFFER;
    if !full && (stream.pcm.len() >= want || stream.ended() && !stream.pcm.is_empty()) { return write(output, stream).map(|()| true); }
    let (room, ready) = (now.room(), stream.rates());
    let next = view.queue.after().filter(|_| joined.is_none());
    // Its thread reads the next file beside the sound, begun once a start has put some of that in the queue.
    if let Some(index) = next.filter(|_| near && queued > most / 4 || stream.ended()) {
        if ahead.step(index, &view.files[index], room, ready) { return Ok(true); }
    }
    let made = joined.as_mut().map_or(now, |(track, ..)| track);
    if !full && !stream.ended() && stream.feed(&mut made.source, &made.level) { return Ok(true); }
    // No sound is left in the file being made: the next one is joined.
    if !full {
        if let Some(mut track) = next.and_then(|index| ahead.ready(index)) {
            track.set_level(view.levels);
            match join(stream, &mut track) { Ok((at, filter)) => *joined = Some((track, at, filter)), Err(why) => *ahead = Ahead::Refused(track.index, why) }
            return Ok(true);
        }
        // A file still being read has until the queue is half empty; after that the sound so far is made to its end.
        if let Some(index) = next.filter(|_| !stream.ended() && queued > most / 2) {
            if ahead.step(index, &view.files[index], room, ready) { return Ok(true); }
            if ahead.reads() { return Ok(false); }
        }
        stream.finish();
        if !stream.pcm.is_empty() { return Ok(true); }
    }
    Ok(false)
}
