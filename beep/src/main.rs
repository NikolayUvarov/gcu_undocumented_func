#![no_std]
#![no_main]
// beep (issue u005): tones through the audio gateway, and nothing on the screen. `beep 440` sounds 440 Hz for 500 ms;
// `beep 440 200 660 300` a series of notes, frequency and duration each (0 Hz: a pause). Without arguments, the
// opening of "Also sprach Zarathustra" as beep's own samples (551-APP-0149). `beep left …` and `beep right …` play on that channel alone
// (551-APP-0138). It ends when the sound has played.
mod notes;

use core::fmt::Write;
use mind::abi::BootInfo;
use mind::mem::Pages;
use mind::util::FixedBuf;
use notes::{Channel, Note, DEFAULT_HZ, DEFAULT_MS, MAX_NOTES, OPENING};

mind::request!(REQUEST_CONSOLE);

// Frames generated at a time (stereo i16), then written to one output stream for every note.
const CHUNK_FRAMES: usize = 4800;

fn demo(rate: usize) -> bool { play(&OPENING, rate, Channel::Both) }

// Every note's blocks go to one stream, flushed once at the end (100004-APP-0165): the gateway pads a buffer it is given
// only in part with silence, so a block played on its own left a gap after it.
fn play(notes: &[Note], rate: usize, channel: Channel) -> bool {
    let Some(mut pcm) = Pages::new(CHUNK_FRAMES * 4) else { mind::println!("[BEEP] NO MEMORY"); return false };
    let chunk = unsafe { core::slice::from_raw_parts_mut(pcm.as_mut_slice().as_mut_ptr() as *mut i16, CHUNK_FRAMES * 2) };
    let mut out = match mind::audio::Stream::new() { Ok(out) => out, Err(error) => { mind::println!("[BEEP] PLAY ERROR: {:?}", error); return false } };
    for note in notes {
        let total = rate * note.ms as usize / 1000;
        let (mut at, mut phase) = (0, 0u32);
        while at < total {
            let frames = (total - at).min(CHUNK_FRAMES);
            phase = notes::fill(&mut chunk[..frames * 2], note.hz, rate as u32, phase, at, total, channel);
            if let Err(error) = out.write(&chunk[..frames * 2]) { mind::println!("[BEEP] PLAY ERROR: {:?}", error); return false; }
            at += frames;
        }
    }
    if let Err(error) = out.flush() { mind::println!("[BEEP] PLAY ERROR: {:?}", error); return false; }
    true
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("beep — tones through the audio gateway (no screen).\nUsage: beep [left | right] [hz] | beep [left | right] hz ms [hz ms ...]\nOne frequency sounds 500 ms; pairs of frequency and duration (ms) play one after the other, 0 Hz is a pause\n(20-20000 Hz, up to 10000 ms each, 64 notes). Without arguments: the opening of \"Also sprach Zarathustra\".\nleft or right first: the notes on that channel alone, the other silent; the word alone sounds 440 Hz for 500 ms.");
    let (channel, args) = notes::channel(mind::process::args_str().trim());
    let mut notes = [Note::default(); MAX_NOTES];
    let count = match notes::parse(args, &mut notes) {
        Ok(0) if channel != Channel::Both => { notes[0] = Note { hz: DEFAULT_HZ, ms: DEFAULT_MS }; 1 }
        Ok(count) => count,
        Err(error) => { let mut text = FixedBuf::<96>::new(); let _ = error.describe(&mut text); mind::println!("BEEP: {}", text.as_str()); return; }
    };
    let info = match mind::audio::info() {
        Ok(info) => info,
        Err(error) => { mind::println!("[BEEP] GATEWAY ERROR: {:?}", error); return; }
    };
    mind::println!("[BEEP] DEVICE={} RATE={}", info.present, info.rate);
    if !info.present { return; }
    let start = mind::time::uptime_ms();
    let total: usize = if count == 0 {
        if !demo(info.rate) { return; }
        mind::println!("[BEEP] PLAYED THE OPENING, {} MS", notes::opening_ms());
        notes::opening_ms() as usize
    } else {
        if !play(&notes[..count], info.rate, channel) { return; }
        let mut line = FixedBuf::<80>::new();
        let total = notes[..count].iter().map(|n| n.ms as usize).sum();
        let _ = write!(line, "[BEEP] PLAYED {} NOTES, {} MS{}", count, total, channel.words());
        mind::println!("{}", line.as_str());
        total
    };
    mind::println!("[BEEP] DONE");
    // The gateway plays what was queued; the program ends with the sound.
    let elapsed = mind::time::uptime_ms() - start;
    if total > elapsed { mind::time::sleep(total - elapsed); }
}
