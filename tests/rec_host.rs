//! rec's parts (269-APP-0270) on the host: the WAV it writes, and the same sound got back when the recording is cut
//! after any second; one channel or two as the sound shows; the split into files with nothing lost between; the marks
//! kept beside each file; a full disk; the names, times and the level meter; a recording played back, its marks, the trash
//! and new names (269-APP-0271); the same in FLAC, read from its file a window at a time (269-APP-0272), and in Opus (269-APP-0273).
extern crate alloc;
extern crate self as mind;

#[allow(dead_code)]
#[path = "../libmind/src/json.rs"]
mod json;
#[path = "../rec/src/deck.rs"]
mod deck;
#[allow(dead_code)]
#[path = "../libmind/src/flac.rs"]
mod flac;
#[path = "../libmind/src/flacenc.rs"]
mod flacenc;
#[allow(dead_code)]
#[path = "../rec/src/level.rs"]
mod level;
#[path = "../libmind/src/md5.rs"]
mod md5;
#[path = "../rec/src/names.rs"]
mod names;
#[path = "../rec/src/notes.rs"]
mod notes;
#[allow(dead_code)]
#[path = "../libmind/src/ogg.rs"]
mod ogg;
#[allow(dead_code)]
#[path = "../libmind/src/opus.rs"]
mod opus;
#[allow(dead_code)]
#[path = "../libmind/src/resample.rs"]
mod resample;
#[allow(dead_code)]
#[path = "../rec/src/shelf.rs"]
mod shelf;
#[path = "../rec/src/speech.rs"]
mod speech;
#[path = "../rec/src/stream.rs"]
mod stream;
#[path = "../libmind/src/stretch.rs"]
mod stretch;
#[path = "../rec/src/tape.rs"]
mod tape;
#[path = "../rec/src/wav.rs"]
mod wav;

use deck::Sound;
use names::{FLAC, OPUS, WAV};
use notes::Notes;
use opus::enc::{self as voice, BLOCK, SKIP};
use std::collections::BTreeMap;
use tape::{Disk, Tape, PIECE};
use wav::{header, state, Format, State, HEADER, OPEN};

const RATE: u32 = 48_000;
const U: usize = RATE as usize / 100; // the frames of a hundredth of a second

/// A disk in memory: its files, the one being written, a copy of them all as each flush found them, and the room it has.
#[derive(Default)]
struct Memory { files: BTreeMap<String, Vec<u8>>, open: Option<String>, after: Vec<BTreeMap<String, Vec<u8>>>, room: Option<usize> }

impl Disk for Memory {
    type Error = &'static str;
    fn begin(&mut self, name: &str, header: &[u8]) -> Result<(), Self::Error> {
        assert!(self.open.is_none() && self.files.insert(name.into(), header.to_vec()).is_none(), "{name} begun twice");
        self.open = Some(name.into());
        Ok(())
    }
    fn add(&mut self, sound: &[u8]) -> Result<(), Self::Error> {
        let file = self.files.get_mut(self.open.as_ref().unwrap()).unwrap();
        if let Some(room) = &mut self.room {
            // As a real one: what fits is written before the error.
            if *room < sound.len() { file.extend_from_slice(&sound[..*room]); *room = 0; return Err("full"); }
            *room -= sound.len();
        }
        assert!(!file.starts_with(b"RIFF") || sound.len() <= PIECE && (file.len() + sound.len()) / PIECE <= file.len() / PIECE + 1, "a piece crosses no multiple of itself");
        file.extend_from_slice(sound);
        Ok(())
    }
    fn flush(&mut self) -> Result<(), Self::Error> { self.after.push(self.files.clone()); Ok(()) }
    fn end(&mut self, at: u64, part: &[u8], size: u64) -> Result<(), Self::Error> {
        let file = self.files.get_mut(&self.open.take().unwrap()).unwrap();
        file[at as usize..][..part.len()].copy_from_slice(part);
        file.truncate(size as usize);
        self.flush()
    }
    fn notes(&mut self, name: &str, text: Option<&str>) -> Result<(), Self::Error> {
        match text { Some(text) => { self.files.insert(names::notes(name), text.into()); } None => { self.files.remove(&names::notes(name)).expect("notes that were there"); } }
        Ok(())
    }
}

/// What the program does with a file at its start (`complete` in main.rs), on bytes.
fn complete(file: &mut Vec<u8>) -> State {
    let was = state(&file[..file.len().min(HEADER)], file.len() as u64);
    if let State::Cut(format, frames) = was { let sound = frames as usize * format.frame(); file.truncate(HEADER + sound); file[..HEADER].copy_from_slice(&header(format, Some(sound as u32))); }
    was
}

/// The sound of a whole file as left and right, its format, checked against the RIFF grammar.
fn sound(file: &[u8]) -> (Format, Vec<i16>) {
    let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
    let half = |at: usize| u16::from_le_bytes(file[at..at + 2].try_into().unwrap());
    assert_eq!((&file[..4], &file[8..16], &file[36..40]), (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..]));
    assert_eq!((word(4) as usize + 8, word(40) as usize + HEADER, word(16), half(20), half(34)), (file.len(), file.len(), 16, 1, 16));
    let format = Format { rate: word(24), channels: half(22) };
    assert_eq!((word(28), half(32) as usize), (format.rate * format.channels as u32 * 2, format.channels as usize * 2));
    let samples: Vec<i16> = file[HEADER..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    (format, if format.channels == 2 { samples } else { samples.iter().flat_map(|&s| [s, s]).collect() })
}

/// Sound that never repeats: left and right alike, or not.
fn made(frames: usize, stereo: bool) -> Vec<i16> { (0..frames).flat_map(|i| { let s = ((i as u32).wrapping_mul(2_654_435_761) >> 17) as i32 - 16_384; [s as i16, if stereo { (s / 2 + 1) as i16 } else { s as i16 }] }).collect() }

/// Taken `step` frames at a time and written as far as it goes, as the program does it.
fn record(tape: &mut Tape, disk: &mut Memory, samples: &[i16], step: usize) { for piece in samples.chunks(step * 2) { tape.take(piece); while tape.work(disk).unwrap() {} } }

#[test]
fn a_recording_is_whole_whatever_pieces_it_came_in() {
    for (stereo, step) in [(false, 37), (false, 1024), (true, 480), (true, 1024), (true, 100_000)] {
        let samples = made(777 * U, stereo);
        let format = Format { rate: RATE, channels: 1 + stereo as u16 };
        let (mut tape, mut disk) = (Tape::new("a".into(), WAV, RATE, None, 3600 * RATE as u64), Memory::default());
        record(&mut tape, &mut disk, &samples, step);
        assert_eq!((tape.ms(), tape.files(), tape.name().as_str()), (7770, 1, "a.wav"));
        // All but a piece is in the file, and the file ends where a piece does.
        let size = disk.files["a.wav"].len();
        assert_eq!((size % PIECE, size / PIECE), (0, (HEADER + samples.len() * format.channels as usize) / PIECE));
        assert_eq!((state(&disk.files["a.wav"][..HEADER], size as u64), tape.behind() < 171), (State::Cut(format, ((size - HEADER) / format.frame()) as u64), true));
        assert_eq!(tape.finish(&mut disk), Ok(true));
        assert_eq!((sound(&disk.files["a.wav"]) == (format, samples), tape.behind()), (true, 0));
        assert_eq!((disk.files.len(), tape.files(), tape.ms(), tape.bytes()), (1, 1, 7770, 777 * U as u64 * format.frame() as u64));
        assert!(matches!(state(&disk.files["a.wav"][..HEADER], disk.files["a.wav"].len() as u64), State::Whole(..)));
    }
}

#[test]
fn a_cut_at_any_time_loses_a_second_at_most() {
    for stereo in [false, true] {
        let samples = made(12 * RATE as usize, stereo);
        let (mut tape, mut disk) = (Tape::new("a".into(), WAV, RATE, None, 5 * RATE as u64), Memory::default());
        // What was flushed after each step: the medium as a cut then leaves it.
        let mut then = Vec::new();
        for (i, piece) in samples.chunks(960).enumerate() {
            record(&mut tape, &mut disk, piece, 480);
            then.push(((i + 1) * 960, disk.after.len()));
        }
        for (heard, flushes) in then {
            // Before the first flush there may be no file yet: the first second says how many channels there are.
            if flushes == 0 { assert!(heard <= 2 * RATE as usize + 960, "{heard}"); continue; }
            for torn in [0, 1, 3] {
                // The file under way with bytes of a write that was cut, not a whole frame.
                let mut files = disk.after[flushes - 1].clone();
                let parts = files.len();
                files.get_mut(&names::part("a", parts, WAV)).unwrap().extend(std::iter::repeat_n(0x55u8, torn));
                let mut got = Vec::new();
                for part in 1..=parts {
                    let file = files.get_mut(&names::part("a", part, WAV)).unwrap();
                    let was = complete(file);
                    assert!(matches!(was, State::Cut(..)) || part < parts || torn == 0, "{heard}, part {part}: {was:?}");
                    got.extend(sound(file).1);
                }
                // What the cut write had of whole frames stays too: more is never less.
                let whole = got.len() - got.len().min(4);
                assert!(got[..whole] == samples[..whole] && got.len() + 2 * RATE as usize + 4 >= heard, "{} kept of {heard}", got.len());
            }
        }
    }
}

#[test]
fn what_is_not_a_recording_cut_short_is_left_alone() {
    let format = Format { rate: 48_000, channels: 2 };
    let whole = header(format, Some(400));
    assert_eq!(state(&whole, 444), State::Whole(format, 100));
    // The header of a file completed once and written on, or one that lost its end: what is there counts.
    assert_eq!((state(&whole, 844), state(&whole, 244)), (State::Cut(format, 200), State::Cut(format, 50)));
    let open = header(format, None);
    assert_eq!((&open[4..8], &open[40..44]), (&OPEN.to_le_bytes()[..], &OPEN.to_le_bytes()[..]));
    assert_eq!((state(&open, 44), state(&open, 47), state(&open, 48), state(&[], 0)), (State::Empty, State::Empty, State::Cut(format, 1), State::Empty));
    // Another program's: more chunks, another format, no WAV, too short for one.
    let mut other = whole;
    other[4] ^= 8;
    assert_eq!((state(&other, 444), state(&other, 452)), (State::Other, State::Other));
    for at in [0, 9, 12, 16, 20, 22, 28, 32, 34, 36] { let mut other = whole; other[at] ^= 4; assert_eq!(state(&other, 444), State::Other, "byte {at}"); }
    assert_eq!((state(&whole[..43], 43), state(b"notes", 5)), (State::Other, State::Other));
}

#[test]
fn one_microphone_makes_one_channel_and_a_second_one_that_begins_to_differ_two() {
    let rate = RATE as usize;
    // Nothing but zeros says nothing: both channels are kept.
    let mut disk = Memory::default();
    let mut tape = Tape::new("z".into(), WAV, RATE, None, 10 * RATE as u64);
    record(&mut tape, &mut disk, &vec![0; rate * 4], 480);
    assert_eq!((tape.finish(&mut disk), tape.channels()), (Ok(true), Some(2)));
    // Zeros for half a second, then one microphone: one channel, as the first second says.
    let mut samples = made(3 * rate, false);
    samples[..rate].fill(0);
    let (mut tape, mut disk) = (Tape::new("w".into(), WAV, RATE, None, 10 * RATE as u64), Memory::default());
    record(&mut tape, &mut disk, &samples, 480);
    assert_eq!((tape.finish(&mut disk), tape.channels(), sound(&disk.files["w.wav"]).1 == samples), (Ok(true), Some(1), true));
    // Alike for three seconds and a half, then not: the first file has the whole pieces before, the next goes on in two.
    let mut samples = made(5 * rate, false);
    for f in samples[rate * 7..].chunks_exact_mut(2) { f[1] = f[1].wrapping_add(9); }
    let (mut tape, mut disk) = (Tape::new("a".into(), WAV, RATE, None, 10 * RATE as u64), Memory::default());
    for (i, piece) in samples.chunks(rate / 5).enumerate() { if i == 30 || i == 46 { tape.mark(); } record(&mut tape, &mut disk, piece, 480); }
    assert_eq!((tape.finish(&mut disk), tape.files(), tape.ms(), tape.all_marks), (Ok(true), 2, 5000, 2));
    let (one, two) = (sound(&disk.files["a.wav"]), sound(&disk.files["a-2.wav"]));
    let first = one.1.len() / 2;
    assert_eq!((one.0.channels, two.0.channels, (HEADER + first * 2) % PIECE), (1, 2, 0));
    assert!(first <= rate * 7 / 2 && first + PIECE / 2 > rate * 7 / 2, "{first}");
    assert!([one.1, two.1].concat() == samples);
    // Each mark stands in the file that has its sound: at 3 s in the first, at 4.6 s in the second.
    let marks = |name: &str| Notes::read(&disk.files[name], 5000).unwrap().marks;
    assert_eq!((marks("a.json"), marks("a-2.json")), (vec![3000], vec![(rate * 46 / 10 - first) as u64 * 1000 / RATE as u64]));
    // As asked for: two that are alike, and two made one.
    for (asked, stereo) in [(2, false), (1, true)] {
        let (samples, mut disk, mut tape) = (made(250 * U, stereo), Memory::default(), Tape::new("a".into(), WAV, RATE, Some(asked), 10 * RATE as u64));
        record(&mut tape, &mut disk, &samples, 500);
        assert_eq!((tape.finish(&mut disk), tape.files()), (Ok(true), 1));
        let (format, got) = sound(&disk.files["a.wav"]);
        assert_eq!(format.channels, asked);
        if asked == 2 { assert!(got == samples); } else { assert!(got.len() == samples.len() && got.chunks(2).zip(samples.chunks(2)).all(|(g, s)| g[0] as i32 == (s[0] as i32 + s[1] as i32) / 2)); }
    }
}

#[test]
fn a_recording_longer_than_a_file_goes_on_in_the_next_with_its_marks() {
    // The split falls in the middle of a second, and on the last frame of the recording.
    let samples = made(750 * U, true);
    let (mut tape, mut disk) = (Tape::new("a".into(), WAV, RATE, None, 250 * U as u64), Memory::default());
    for (i, piece) in samples.chunks(50 * U).enumerate() {
        if [0, 3, 10, 12].contains(&i) { assert!(tape.mark()); }
        if i == 11 { tape.note_lost(); }
        record(&mut tape, &mut disk, piece, 25 * U);
    }
    assert!(tape.mark());
    assert_eq!((tape.finish(&mut disk), tape.files(), tape.ms(), tape.all_marks, tape.all_lost), (Ok(true), 3, 7500, 5, 1));
    assert_eq!((tape.last().as_str(), tape.name().as_str()), ("a-3.wav", "a-4.wav"));
    let parts: Vec<_> = ["a.wav", "a-2.wav", "a-3.wav"].iter().map(|name| sound(&disk.files[*name]).1).collect();
    assert_eq!((parts[0].len(), parts[1].len(), parts.concat() == samples), (500 * U, 500 * U, true));
    let notes = |name: &str| Notes::read(&disk.files[name], 2500).unwrap();
    // The mark at the first file's very end is the second's first; the one at the recording's end has no file after it.
    assert_eq!((notes("a.json"), notes("a-2.json")), (Notes { marks: vec![0, 750], lost: vec![] }, Notes { marks: vec![0, 500], lost: vec![250] }));
    assert_eq!(disk.files.keys().cloned().collect::<Vec<_>>(), ["a-2.json", "a-2.wav", "a-3.wav", "a.json", "a.wav"]);
}

#[test]
fn a_pause_writes_what_is_held_and_the_marks_with_it() {
    let samples = made(330 * U, true);
    let (mut tape, mut disk) = (Tape::new("a".into(), WAV, RATE, None, 1000 * U as u64), Memory::default());
    record(&mut tape, &mut disk, &samples[..300 * U], 480);
    assert!(tape.mark());
    assert!(!disk.files.contains_key("a.json"), "a mark waits for its sound");
    tape.rest(&mut disk).unwrap();
    assert_eq!((disk.files["a.wav"].len(), Notes::read(&disk.files["a.json"], 1500).unwrap().marks), (HEADER + 600 * U, vec![1500]));
    assert!(disk.after.last().unwrap()["a.wav"] == disk.files["a.wav"], "what a pause wrote is on the medium");
    assert!(tape.mark(), "marked while paused");
    tape.rest(&mut disk).unwrap();
    assert_eq!(Notes::read(&disk.files["a.json"], 1500).unwrap().marks, [1500, 1500]);
    record(&mut tape, &mut disk, &samples[300 * U..], 480);
    assert_eq!(tape.finish(&mut disk), Ok(true));
    assert!(sound(&disk.files["a.wav"]).1 == samples);
    // A pause in the first second, before any file, and a stop with nothing recorded.
    let (mut tape, mut disk) = (Tape::new("b".into(), WAV, RATE, None, 1000), Memory::default());
    tape.rest(&mut disk).unwrap();
    assert_eq!((tape.finish(&mut disk), disk.files.len()), (Ok(false), 0));
    // A pause within it writes what there is.
    record(&mut tape, &mut disk, &samples[..100], 480);
    assert!(disk.files.is_empty());
    tape.rest(&mut disk).unwrap();
    assert_eq!(disk.files["b.wav"].len(), HEADER + 200);
}

#[test]
fn a_full_disk_leaves_a_whole_file() {
    let (samples, format) = (made(1000 * U, true), Format { rate: RATE, channels: 2 });
    for room in [0, 3, PIECE - HEADER - 1, PIECE - HEADER, 5 * PIECE + 1, 1_000_001] {
        let (mut tape, mut disk) = (Tape::new("a".into(), WAV, RATE, None, 3600 * RATE as u64), Memory { room: Some(room), ..Memory::default() });
        let failed = samples.chunks(1000).find_map(|piece| { tape.take(piece); loop { match tape.work(&mut disk) { Ok(true) => {} Ok(false) => return None, Err(error) => return Some(error) } } });
        assert_eq!((failed, tape.give_up(&mut disk)), (Some("full"), Ok(true)));
        // The pieces that fitted, and no part of the one that did not.
        let whole = (HEADER + room) / PIECE * PIECE;
        let bytes = whole.saturating_sub(HEADER);
        assert!(sound(&disk.files["a.wav"]).1 == samples[..bytes / 2], "room {room}");
        assert_eq!(state(&disk.files["a.wav"][..HEADER], disk.files["a.wav"].len() as u64), State::Whole(format, bytes as u64 / 4));
    }
}

#[test]
fn notes_are_read_back_and_what_is_past_the_sound_is_left_out() {
    let notes = Notes { marks: vec![0, 1200, 90_000], lost: vec![33] };
    let text = notes.text("2026-12-13_1423_07.wav");
    assert_eq!(text, "{\"recording\":\"2026-12-13_1423_07.wav\",\"marks_ms\":[0, 1200, 90000],\"lost_ms\":[33]}\n");
    assert_eq!(Notes::read(text.as_bytes(), 90_000), Ok(notes));
    assert_eq!(Notes::read(text.as_bytes(), 1200).unwrap().marks, [0, 1200]);
    assert_eq!(Notes::read(b"{\"title\":{\"a\":[1]},\"marks_ms\":[5]}", 9).unwrap().marks, [5]);
    for bad in ["", "{", "[]", "{\"marks_ms\":[1,]}", "{\"marks_ms\":[-1]}", "{\"marks_ms\":[1]} x"] { assert!(Notes::read(bad.as_bytes(), 9).is_err(), "{bad}"); }
    // As many marks as are kept, and no more.
    let mut tape = Tape::new("a".into(), WAV, RATE, None, 1000);
    assert_eq!((0..notes::MOST + 5).filter(|_| tape.mark()).count(), notes::MOST);
}

#[test]
fn names_say_when_and_sort_newest_first() {
    assert_eq!(names::stem((2026, 12, 13), 14 * 3600 + 23 * 60 + 7), "2026-12-13_1423_07");
    assert_eq!((names::part("x", 1, WAV), names::part("x", 12, FLAC), names::undated(7), names::notes("x-2.wav"), names::notes("x-2.flac")), ("x.wav".into(), "x-12.flac".into(), "recording-007".into(), "x-2.json".into(), "x-2.json".into()));
    for name in ["2026-12-13_1423_07.wav", "2026-12-13_1423_07-2.wav", "recording-001.wav", "recording-1234-10.wav"] { assert!(names::ours(name), "{name}"); }
    for name in ["2026-12-13_1423_07.json", "2026-12-13_1423_7.wav", "2026-12-13_1423_07-.wav", "2026-12-13_1423_07b.wav", "song.wav", ".wav", "recording-1.wav", "recording-001x.wav", "2026-12-13_1423_0é.wav"] { assert!(!names::ours(name), "{name}"); }
    let mut list = ["2026-12-13_1423_07-10.wav", "2026-12-13_1423_07.wav", "2026-12-14_0000_00.wav", "2026-12-13_1423_07-2.wav", "2025-01-01_0000_00.wav"];
    list.sort_by(|a, b| names::order(a, b));
    assert_eq!(list, ["2026-12-14_0000_00.wav", "2026-12-13_1423_07.wav", "2026-12-13_1423_07-2.wav", "2026-12-13_1423_07-10.wav", "2025-01-01_0000_00.wav"]);
    let mut list = ["recording-002.wav", "recording-010-3.wav", "recording-010.wav"];
    list.sort_by(|a, b| names::order(a, b));
    assert_eq!(list, ["recording-010.wav", "recording-010-3.wav", "recording-002.wav"]);
}

#[test]
fn times_and_sizes_typed_and_said() {
    assert_eq!((names::count(1, "mark"), names::count(2, "mark")), ("1 mark".into(), "2 marks".into()));
    assert_eq!(["30", "90s", "5m", "2h"].map(names::time), [Some(30), Some(90), Some(300), Some(7200)]);
    for bad in ["", "0", "s", "1.5", "-3", "5x", "99999999999999999999", "9999999999999999999h"] { assert_eq!(names::time(bad), None, "{bad}"); }
    assert_eq!([0, 7_999, 750_000, 3_723_000].map(names::clock), ["0:00", "0:07", "12:30", "1:02:03"]);
    assert_eq!([59, 600, 6000].map(names::left), ["59 s left", "10 min left", "1 h left"]);
    assert_eq!([1, 100 << 10, 2_310_000, 3 << 30].map(names::size), ["1 KB", "100 KB", "2.2 MB", "3.0 GB"]);
}

#[test]
fn the_meter_jumps_up_falls_slowly_and_holds_the_highest() {
    // Whole decibels of a peak, as `mind::voice::meter` gives them.
    let db = |peak: i16| if peak == 0 { -90 } else { (20.0 * (peak as f64 / 32768.0).log10()).round() as i32 };
    let mut meter = level::Meter::default();
    meter.shown(10_000);
    assert_eq!(meter.shown(10_000), [(level::FLOOR, level::FLOOR); 2]);
    meter.take(&[16384, -328, 100, 0], 10_000, db);
    assert_eq!(meter.shown(10_000), [(-6, -6), (-40, -40)]);
    // 30 dB a second down; the highest stays for a second and a half.
    meter.take(&[0, 0], 11_000, db);
    assert_eq!(meter.shown(11_000), [(-36, -6), (-60, -40)]);
    meter.take(&[0, 0], 11_600, db);
    assert_eq!(meter.shown(11_600), [(-54, -60), (-60, -60)]);
    meter.take(&[i16::MIN, 1], 11_700, db);
    assert_eq!((meter.shown(11_700)[0], meter.peak), ((0, 0), 0));
}

/// A recording in memory, and the places it was read at.
struct Kept { samples: Vec<i16>, reads: Vec<u64> }

impl deck::Sound for Kept {
    fn read(&mut self, frame: u64, out: &mut [i16]) -> usize {
        let from = &self.samples[(frame as usize * 2).min(self.samples.len())..];
        let count = out.len().min(from.len());
        out[..count].copy_from_slice(&from[..count]);
        self.reads.push(frame);
        count / 2
    }
}

/// All that `deck` plays from here on, taken a buffer at a time.
fn played(deck: &mut deck::Deck, kept: &mut Kept) -> Vec<i16> {
    let mut out = Vec::new();
    while !deck.done() { deck.make(kept, 2048); let ready = deck.ready().0; let n = ready.len().min(2048); out.extend_from_slice(&ready[..n]); deck.taken(n); }
    out
}

#[test]
fn a_recording_plays_as_it_is_from_any_place_and_at_other_speeds() {
    let rate = RATE as usize;
    let mut kept = Kept { samples: made(4 * rate, true), reads: Vec::new() };
    let samples = kept.samples.clone();
    let mut deck = deck::Deck::new(RATE, 4 * rate as u64);
    assert_eq!((deck.length(), deck.ms(0), deck.done()), (4000, 0, false));
    assert!(played(&mut deck, &mut kept) == samples, "at its own speed: sample for sample");
    assert_eq!((deck.ms(0), deck.ms(rate as u64), deck.done()), (4000, 3000, true));
    // From the middle, twice as fast and then half: as long as that takes, and the place told by what is still queued.
    deck.seek(2000);
    assert_eq!((deck.ms(0), deck.done()), (2000, false));
    assert!(played(&mut deck, &mut kept) == samples[4 * rate..]);
    for (steps, percent, frames) in [(4, 200, 2 * rate), (2, 150, 4 * rate * 2 / 3), (-2, 50, 8 * rate), (-9, 50, 8 * rate), (9, 200, 2 * rate)] {
        let mut deck = deck::Deck::new(RATE, 4 * rate as u64);
        for _ in 0..i32::abs(steps) { deck.speed(steps > 0, 0); }
        assert_eq!(deck.percent(), percent);
        let got = played(&mut deck, &mut kept).len() / 2;
        assert!(got.abs_diff(frames) < rate * 8 / 100, "{got} frames for {frames} at {percent} %");
        assert_eq!((deck.ms(0), deck.ms(4800)), (4000, 4000 - percent as u64));
    }
    // A step on the way goes on from what is heard, not from what was read.
    let mut deck = deck::Deck::new(RATE, 4 * rate as u64);
    deck.make(&mut kept, rate * 2);
    let n = deck.ready().0.len();
    deck.taken(n);
    let heard = deck.ms(rate as u64 / 2);
    assert!((500..560).contains(&heard), "{heard}");
    assert_eq!(deck.speed(true, heard), 125);
    kept.reads.clear();
    deck.make(&mut kept, 100);
    assert_eq!((kept.reads[0], deck.ms(0) <= heard + 1), (heard * RATE as u64 / 1000, true));
    // Past the end is the end; an empty one ends at once.
    deck.seek(9999);
    assert_eq!((deck.ms(0), played(&mut deck, &mut kept).len()), (4000, 0));
    assert!(played(&mut deck::Deck::new(RATE, 0), &mut Kept { samples: Vec::new(), reads: Vec::new() }).is_empty());
}

#[test]
fn marks_are_gone_to_one_by_one() {
    let marks = [1000, 5000, 5200, 9000];
    let next = |ms| deck::mark(&marks, ms, true);
    assert_eq!([next(0), next(1000), next(5000), next(9000)], [Some(1000), Some(5000), Some(5200), None]);
    // Back goes to the mark just passed, pressed again soon after to the one before it, at last to the start.
    let back = |ms| deck::mark(&marks, ms, false);
    assert_eq!([back(20_000), back(9500), back(6000), back(2600), back(1200), back(0)], [Some(9000), Some(5200), Some(1000), Some(1000), Some(0), Some(0)]);
    assert_eq!((deck::mark(&[], 700, true), deck::mark(&[], 700, false)), (None, Some(0)));
}

#[test]
fn the_trash_keeps_a_recording_for_its_days_under_its_name() {
    let name = "2026-12-13_1423_07.wav";
    assert_eq!(shelf::thrown(Some((2026, 12, 24)), name), "2026-12-24 2026-12-13_1423_07.wav");
    assert_eq!(shelf::whence("2026-12-24 2026-12-13_1423_07.wav"), Some(((2026, 12, 24), name)));
    assert_eq!(shelf::whence(&shelf::thrown(None, "Урок 5.wav")), Some(((0, 0, 0), "Урок 5.wav")));
    for other in ["", "2026-12-24", "2026-12-24_a.wav", "2026-12-2x a.wav", "2026-12-24 a.json", "Урок пять, часть 2.wav", "+026-12-24 a.wav"] { assert_eq!(shelf::whence(other), None, "{other}"); }
    let stays = |thrown, today| shelf::stays(Some(thrown), Some(today));
    assert_eq!([stays(100, 100), stays(100, 129), stays(100, 130), stays(100, 500), stays(100, 99)], [Some(30), Some(1), Some(0), Some(0), None]);
    assert_eq!((shelf::stays(None, Some(5)), shelf::stays(Some(5), None)), (None, None));
}

#[test]
fn a_new_name_is_one_a_file_can_have() {
    let good = |typed: &str| shelf::title(typed, WAV).unwrap();
    assert_eq!([good(" Interview "), good("Урок 5.wav"), good("a.b"), good("end. ")], ["Interview.wav", "Урок 5.wav", "a.b.wav", "end.wav"]);
    for bad in ["", "  ", ".wav", "...", "a/b", "a\\b", "c:", "a\tb", ".hidden", "why?", &"x".repeat(61)] { assert!(shelf::title(bad, WAV).is_err(), "{bad:?}"); }
    assert_eq!(good(&"ж".repeat(60)).chars().count(), 64);
    let taken = ["a.wav", "a (2).wav"];
    let free = |name: &str| shelf::free(name, |name| taken.contains(&name));
    assert_eq!((free("b.wav"), free("a.wav")), ("b.wav".into(), "a (3).wav".into()));
    assert_eq!((shelf::title("a.wav", FLAC).unwrap(), shelf::title("a.flac", FLAC).unwrap(), shelf::free("a.flac", |name| name == "a.flac")), ("a.wav.flac".into(), "a.flac".into(), "a (2).flac".into()));
    assert_eq!((names::kind("FLAC"), names::kind("wav"), names::kind("opus"), names::kind("mp3"), names::called(FLAC)), (Some(FLAC), Some(WAV), Some(OPUS), None, "FLAC".into()));
    assert_eq!([WAV, FLAC, OPUS].map(names::next), [FLAC, OPUS, WAV]);
    assert_eq!([50, 75, 100, 125, 200].map(stretch::times), ["0.5", "0.75", "1", "1.25", "2"]);
}

impl stream::Bytes for &[u8] {
    fn read(&self, at: u64, out: &mut [u8]) -> usize { let from = &self[(at as usize).min(self.len())..]; let count = from.len().min(out.len()); out[..count].copy_from_slice(&from[..count]); count }
}

/// A sound a FLAC block says in fewer bytes: a tone with a little noise, never the same again.
fn tone(frames: usize, stereo: bool) -> Vec<i16> {
    made(frames, true).chunks(2).enumerate().flat_map(|(i, noise)| {
        let s = (9000.0 * (i as f64 * 0.031).sin()) as i32 + noise[0] as i32 / 200;
        [s as i16, if stereo { (s / 2 + noise[1] as i32 / 100) as i16 } else { s as i16 }]
    }).collect()
}

/// The sound of a whole FLAC file as left and right, checked against all its head says.
fn unpacked(file: &[u8]) -> Vec<i16> {
    let mut decoder = flac::Decoder::new(file, 1 << 20).unwrap();
    let (info, mut out, mut raw) = (*decoder.info(), Vec::new(), md5::Md5::default());
    while let Some(block) = decoder.next_frame() {
        assert_eq!(block.first as usize, out.len() / 2);
        for i in 0..block.samples {
            for c in 0..info.channels as usize { raw.update(&(decoder.samples(c)[i] as i16).to_le_bytes()); }
            out.extend([decoder.samples(0)[i] as i16, decoder.samples(info.channels as usize - 1)[i] as i16]);
        }
    }
    assert_eq!((decoder.skipped, decoder.junk, info.total as usize), (0, 0, out.len() / 2));
    assert!(info.md5 == raw.finish() || info.md5 == [0; 16]);
    out
}

/// All a reader gives from `from` on, `step` frames asked for at a time.
fn read(reader: &mut impl Sound, from: usize, step: usize) -> Vec<i16> {
    let (mut out, mut chunk) = (Vec::new(), vec![0; step * 2]);
    loop { let got = reader.read((from + out.len() / 2) as u64, &mut chunk); if got == 0 { return out; } out.extend_from_slice(&chunk[..got * 2]); }
}

#[test]
fn in_flac_the_same_sound_takes_less() {
    for (stereo, step) in [(false, 37), (true, 480), (true, 100_000)] {
        // A mark at 3 s, a pause, a split in the middle of a block, and a mark in the second file.
        let samples = tone(777 * U, stereo);
        let (mut tape, mut disk) = (Tape::new("a".into(), FLAC, RATE, None, 500 * U as u64), Memory::default());
        record(&mut tape, &mut disk, &samples[..600 * U], step);
        assert!(tape.mark());
        tape.rest(&mut disk).unwrap();
        // Only a stream's last block is short: what is left of one waits, and its mark with it.
        assert_eq!((tape.behind(), disk.files.contains_key("a.json")), ((300 * U % flacenc::BLOCK) as u64 * 1000 / RATE as u64, false));
        record(&mut tape, &mut disk, &samples[600 * U..1300 * U], step);
        assert!(tape.mark());
        record(&mut tape, &mut disk, &samples[1300 * U..], step);
        assert_eq!((tape.finish(&mut disk), tape.files(), tape.ms(), tape.last().as_str()), (Ok(true), 2, 7770, "a-2.flac"));
        let (one, two) = (&disk.files["a.flac"], &disk.files["a-2.flac"]);
        assert!([unpacked(one), unpacked(two)].concat() == samples);
        let marks = |name: &str| Notes::read(&disk.files[name], 5000).unwrap().marks;
        assert_eq!((marks("a.json"), marks("a-2.json")), (vec![3000], vec![1500]));
        assert_eq!(tape.bytes() as usize, one.len() + two.len() - 2 * flacenc::HEADER);
        let plain = 777 * U * 2 * (1 + stereo as usize);
        assert!((tape.bytes() as usize) < plain * 6 / 10 && tape.second() == tape.bytes() * 100 / 777, "{} of {plain}", tape.bytes());
        for (file, frames) in [(one, 500 * U), (two, 277 * U)] {
            assert_eq!(stream::state(&file[..HEADER], file.len() as u64), State::Whole(Format { rate: RATE, channels: 1 + stereo as u16 }, frames as u64));
        }
    }
    // A second microphone that begins to differ: a file of two channels goes on after whole blocks.
    let mut samples = tone(5 * RATE as usize, false);
    for f in samples[RATE as usize * 7..].chunks_exact_mut(2) { f[1] = f[1].wrapping_add(9); }
    let (mut tape, mut disk) = (Tape::new("a".into(), FLAC, RATE, None, 10 * RATE as u64), Memory::default());
    record(&mut tape, &mut disk, &samples, 480);
    assert_eq!((tape.finish(&mut disk), tape.files()), (Ok(true), 2));
    assert!([unpacked(&disk.files["a.flac"]), unpacked(&disk.files["a-2.flac"])].concat() == samples);
}

#[test]
fn a_flac_recording_cut_at_any_time_loses_a_second_at_most() {
    for stereo in [false, true] {
        let samples = tone(6 * RATE as usize, stereo);
        let (mut tape, mut disk, mut then) = (Tape::new("a".into(), FLAC, RATE, None, 3600 * RATE as u64), Memory::default(), Vec::new());
        for (i, piece) in samples.chunks(9600).enumerate() { record(&mut tape, &mut disk, piece, 480); then.push(((i + 1) * 4800, disk.after.len())); }
        assert_eq!(tape.finish(&mut disk), Ok(true));
        let whole = &disk.files["a.flac"];
        for (heard, flushes) in then {
            if flushes == 0 { assert!(heard <= RATE as usize + 4800); continue; }
            let flushed = disk.after[flushes - 1]["a.flac"].len();
            // What came after the flush was written in part, or was never written where the file says it is.
            for (torn, zeros) in [(0, 0), (1, 0), (700, 0), (0, 9000), (9000, 40_000)] {
                let mut file = whole[..(flushed + torn).min(whole.len())].to_vec();
                file.extend(std::iter::repeat_n(0, zeros));
                file[..flacenc::HEADER].copy_from_slice(&disk.after[flushes - 1]["a.flac"][..flacenc::HEADER]);
                let State::Cut(format, 0) = stream::state(&file[..HEADER], file.len() as u64) else { panic!("{heard}") };
                let (end, frames) = stream::Reader::open(&file[..], file.len() as u64).unwrap().last().unwrap();
                file.truncate(end as usize);
                file[..flacenc::HEADER].copy_from_slice(&flacenc::head(format.rate, format.channels, &flacenc::Whole { frames, ..Default::default() }));
                let got = unpacked(&file);
                assert!(end as usize >= flushed && got == samples[..frames as usize * 2] && frames as usize + RATE as usize + flacenc::BLOCK >= heard, "{frames} kept of {heard}");
                // Completed, it is told as such, and is found to be so again.
                assert_eq!(stream::state(&file[..HEADER], end), State::Cut(format, frames));
                assert_eq!(stream::Reader::open(&file[..], end).unwrap().last(), Some((end, frames)));
            }
        }
    }
}

#[test]
fn a_flac_file_is_read_from_any_place_and_past_what_is_damaged() {
    let samples = tone(9 * RATE as usize, true);
    let (mut tape, mut disk) = (Tape::new("a".into(), FLAC, RATE, None, 3600 * RATE as u64), Memory::default());
    record(&mut tape, &mut disk, &samples, 4800);
    assert_eq!(tape.finish(&mut disk), Ok(true));
    let mut file = disk.files.remove("a.flac").unwrap();
    let size = file.len() as u64;
    let mut reader = stream::Reader::open(&file[..], size).unwrap();
    assert!(size > 500_000 && read(&mut reader, 0, 2048) == samples, "{size}");
    for from in [0, 1, 4095, 4096, 4097, 200_000, 431_999, 77_777, 0, 300_000] { assert!(read(&mut reader, from, 3001) == samples[from * 2..], "from {from}"); }
    assert_eq!((reader.read(432_000, &mut [0; 8]), reader.read(1 << 40, &mut [0; 8])), (0, 0));
    // The same as it is played.
    let mut deck = deck::Deck::new(RATE, 9 * RATE as u64);
    let mut out = Vec::new();
    deck.seek(4000);
    while !deck.done() { deck.make(&mut reader, 2048); let ready = deck.ready().0; let n = ready.len(); out.extend_from_slice(ready); deck.taken(n); }
    assert!(out == samples[8 * RATE as usize..]);
    // Two blocks damaged: silence as long as they were, and all else in its place.
    let mut frames = flac::Frames::new(flac::Info::read(&file).unwrap(), 1 << 20).unwrap();
    let mut starts = vec![flacenc::HEADER];
    while let Some((_, end)) = frames.decode(&file, *starts.last().unwrap()) { starts.push(end); }
    for block in [30, 31] { file[starts[block] + 900] ^= 0x10; }
    let mut hushed = samples.clone();
    hushed[30 * 4096 * 2..32 * 4096 * 2].fill(0);
    let mut reader = stream::Reader::open(&file[..], size).unwrap();
    assert!(read(&mut reader, 0, 2048) == hushed);
    for from in [30 * 4096 - 5, 30 * 4096 + 5, 32 * 4096 - 1, 32 * 4096] { assert!(read(&mut reader, from, 2048) == hushed[from * 2..], "from {from}"); }
    // Another program's stream, one of another kind, and no stream.
    let first = &file[..HEADER];
    let with = |at: usize, value: u8| { let mut other = first.to_vec(); other[at] = value; stream::state(&other, size) };
    assert_eq!([with(4, 0), with(8, 0x20), with(10, 0x20), with(0, b'F'), with(20, 0x03)], [State::Other; 5]);
    assert_eq!((stream::state(&first[..41], 41), stream::state(first, 42), stream::state(&[], 0), stream::state(&header(Format { rate: RATE, channels: 1 }, None), 99)), (State::Other, State::Empty, State::Empty, State::Other));
    assert!(stream::Reader::open(&b"fLaC"[..], 4).is_none());
}

#[test]
fn a_full_disk_leaves_a_whole_flac_file() {
    let samples = tone(500 * U, true);
    for room in [0, 5, 60_000, 200_001] {
        let (mut tape, mut disk) = (Tape::new("a".into(), FLAC, RATE, None, 3600 * RATE as u64), Memory { room: Some(room), ..Memory::default() });
        let failed = samples.chunks(1000).find_map(|piece| { tape.take(piece); loop { match tape.work(&mut disk) { Ok(true) => {} Ok(false) => return None, Err(error) => return Some(error) } } });
        // Tried once more, as at a recording's end; then the file is what fitted.
        assert_eq!((failed, tape.finish(&mut disk), tape.give_up(&mut disk)), (Some("full"), Err("full"), Ok(true)));
        let got = unpacked(&disk.files["a.flac"]);
        assert!(got == samples[..got.len()] && disk.files["a.flac"].len() <= flacenc::HEADER + room, "room {room}");
        assert!(flac::Info::read(&disk.files["a.flac"]).unwrap().md5 != [0; 16]);
    }
}

/// The sound of a whole Opus file as left and right, by the player's decoder; its frames are those its last page says.
fn heard(file: &[u8]) -> Vec<i16> {
    let mut decoder = opus::ogg::Decoder::new(file, 1 << 20).unwrap();
    let (info, mut out) = (*decoder.info(), Vec::new());
    while let Some(block) = decoder.next_block() { for i in 0..block.samples { out.extend([0, info.channels as usize - 1].map(|c| (decoder.sample(i, c) >> 8) as i16)); } }
    assert_eq!((decoder.lost(), decoder.junk(), info.skip as usize), (0, 0, SKIP));
    out.drain(..SKIP * 2);
    out.truncate(info.total as usize * 2);
    out
}

/// What the program does with an Opus file at its start.
fn mend(file: &mut Vec<u8>) -> State {
    let was = speech::state(&&file[..], file.len() as u64);
    if let State::Cut(..) = was { let end = speech::last(&&file[..], file.len() as u64).map_or(0, |(end, _, _)| end); file.truncate(end as usize); }
    was
}

/// How far what is unlike in `b` is below `a`, in dB.
fn like(a: &[i16], b: &[i16]) -> f64 {
    assert_eq!(a.len(), b.len());
    let (mut own, mut apart) = (1.0, 1.0);
    for (&a, &b) in a.iter().zip(b) { let (a, b) = (a as f64, b as f64); own += a * a; apart += (a - b) * (a - b); }
    10.0 * (own / apart).log10()
}

#[test]
fn in_opus_the_sound_is_as_long_and_takes_a_thirtieth() {
    for (stereo, step) in [(false, 37), (true, 480), (true, 100_000)] {
        let format = Format { rate: RATE, channels: 1 + stereo as u16 };
        // A mark at 3 s, a split in the middle of a packet, a mark in the second file, and a pause.
        let samples = tone(777 * U, stereo);
        let (mut tape, mut disk) = (Tape::new("a".into(), OPUS, RATE, None, 500 * U as u64), Memory::default());
        record(&mut tape, &mut disk, &samples[..300 * U * 2], step);
        assert!(tape.mark());
        record(&mut tape, &mut disk, &samples[300 * U * 2..650 * U * 2], step);
        assert!(tape.mark());
        tape.rest(&mut disk).unwrap();
        // What is left of a packet waits, as only the stream's last holds less.
        let (paused, packets) = (&disk.files["a-2.opus"], 150 * U / BLOCK);
        assert_eq!((tape.behind(), speech::state(&&paused[..], paused.len() as u64)), (0, State::Cut(format, (packets * BLOCK - SKIP) as u64)));
        record(&mut tape, &mut disk, &samples[650 * U * 2..], step);
        assert_eq!((tape.finish(&mut disk), tape.files(), tape.ms(), tape.last().as_str()), (Ok(true), 2, 7770, "a-2.opus"));
        let (one, two) = (&disk.files["a.opus"], &disk.files["a-2.opus"]);
        let got = [heard(one), heard(two)].concat();
        assert!(like(&samples, &got) > 14.0, "{} dB", like(&samples, &got));
        let marks = |name: &str| Notes::read(&disk.files[name], 5000).unwrap().marks;
        assert_eq!((marks("a.json"), marks("a-2.json")), (vec![3000], vec![1500]));
        assert_eq!(tape.bytes() as usize, one.len() + two.len() - 2 * voice::HEADER);
        assert!((tape.bytes() as usize) < 777 * U * 2 * format.channels as usize / 20 && tape.second() == tape.bytes() * 100 / 777, "{}", tape.bytes());
        for (file, frames) in [(one, 500 * U), (two, 277 * U)] { assert_eq!(speech::state(&&file[..], file.len() as u64), State::Whole(format, frames as u64)); }
    }
    // A second microphone that begins to differ: a file of two channels goes on after whole packets.
    let mut samples = tone(5 * RATE as usize, false);
    for f in samples[RATE as usize * 7..].chunks_exact_mut(2) { f[1] /= 2; }
    let (mut tape, mut disk) = (Tape::new("a".into(), OPUS, RATE, None, 10 * RATE as u64), Memory::default());
    record(&mut tape, &mut disk, &samples, 480);
    assert_eq!((tape.finish(&mut disk), tape.files()), (Ok(true), 2));
    let got = [heard(&disk.files["a.opus"]), heard(&disk.files["a-2.opus"])].concat();
    assert!(like(&samples, &got) > 14.0, "{} dB", like(&samples, &got));
    // Hardly any sound: as long as it was, in a file by itself.
    for frames in [1, 2879, 2880 - SKIP, 2881] {
        let (mut tape, mut disk) = (Tape::new("a".into(), OPUS, RATE, Some(1), 10 * RATE as u64), Memory::default());
        record(&mut tape, &mut disk, &samples[..frames * 2], 480);
        assert_eq!((tape.finish(&mut disk), heard(&disk.files["a.opus"]).len()), (Ok(true), frames * 2));
    }
}

#[test]
fn an_opus_recording_cut_at_any_time_loses_a_second_at_most() {
    for stereo in [false, true] {
        let samples = tone(6 * RATE as usize, stereo);
        let (mut tape, mut disk, mut then) = (Tape::new("a".into(), OPUS, RATE, None, 3600 * RATE as u64), Memory::default(), Vec::new());
        for (i, piece) in samples.chunks(9600).enumerate() { record(&mut tape, &mut disk, piece, 480); then.push(((i + 1) * 4800, disk.after.len())); }
        assert_eq!(tape.finish(&mut disk), Ok(true));
        let whole = &disk.files["a.opus"];
        let all = heard(whole);
        for (now, flushes) in then {
            if flushes == 0 { assert!(now <= RATE as usize + 4800); continue; }
            let flushed = disk.after[flushes - 1]["a.opus"].len();
            // What came after the flush was written in part, or was never written where the file says it is.
            for (torn, zeros) in [(0, 0), (1, 0), (300, 0), (0, 9000), (300, 40_000)] {
                let mut file = whole[..(flushed + torn).min(whole.len())].to_vec();
                file.extend(std::iter::repeat_n(0, zeros));
                let State::Cut(format, frames) = mend(&mut file) else { panic!("{now}") };
                let frames = frames as usize;
                assert!(file.len() == flushed && heard(&file) == all[..frames * 2] && frames + RATE as usize + 480 >= now, "{frames} kept of {now}");
                // Completed, it is told as such, and is found to be so again.
                assert_eq!((mend(&mut file), file.len()), (State::Cut(format, frames as u64), flushed));
            }
        }
    }
    // Cut before the first page: no sound in it.
    let head = voice::head(1, 7);
    assert_eq!((speech::state(&&head[..], head.len() as u64), speech::state(&&[head.clone(), vec![0; 900]].concat()[..], head.len() as u64 + 900)), (State::Empty, State::Cut(Format { rate: RATE, channels: 1 }, 0)));
}

#[test]
fn an_opus_file_is_read_from_any_place_and_past_what_is_damaged() {
    for stereo in [false, true] {
        // As speech has them, pauses: 0.1 s in each 0.6 s.
        let frames = 40 * RATE as usize - 777;
        let mut samples = tone(frames, stereo);
        for words in samples.chunks_mut(57_600) { words.iter_mut().skip(48_000).for_each(|s| *s /= 100); }
        let (mut tape, mut disk) = (Tape::new("a".into(), OPUS, RATE, None, 3600 * RATE as u64), Memory::default());
        record(&mut tape, &mut disk, &samples, 4800);
        assert_eq!(tape.finish(&mut disk), Ok(true));
        let mut file = disk.files.remove("a.opus").unwrap();
        let (size, all) = (file.len() as u64, heard(&file));
        let mut reader = speech::Reader::open(&file[..], size).unwrap();
        assert!(all.len() == frames * 2 && read(&mut reader, 0, 2048) == all);
        // Each packet is told by the sound before it, so from another place it is near to it at first, and then all but it.
        let near = |a: &[i16], b: &[i16]| if a.len() > 96_000 { like(&a[48_000..], &b[48_000..]) } else { 99.0 };
        for from in [1, 2879, 2880, 46_080 - SKIP, 200_000, 1_431_999, 377_777, 0, 1_300_000, frames - 5000] {
            let got = read(&mut reader, from, 3001);
            assert_eq!(got.len(), all.len() - from * 2);
            assert!(near(&all[from * 2..], &got) > 30.0, "from {from}: {} dB", near(&all[from * 2..], &got));
        }
        assert_eq!((reader.read(frames as u64, &mut [0; 8]), reader.read(1 << 40, &mut [0; 8]), reader.read(frames as u64 - 3, &mut [0; 8])), (0, 0, 3));
        // As it is played.
        let mut deck = deck::Deck::new(RATE, frames as u64);
        let mut out = Vec::new();
        deck.seek(0);
        while !deck.done() { deck.make(&mut reader, 2048); let ready = deck.ready().0; let n = ready.len(); out.extend_from_slice(ready); deck.taken(n); }
        assert!(out == all);
        // A page damaged: silence as long as it was, and all else in its place.
        let starts: Vec<usize> = (0..file.len()).filter(|&at| file[at..].starts_with(b"OggS")).collect();
        file[starts[2 + 5] + 900] ^= 0x10;
        let mut reader = speech::Reader::open(&file[..], size).unwrap();
        let (got, page) = (read(&mut reader, 0, 2048), BLOCK * voice::PACKETS);
        let (from, to) = ((page * 5 - SKIP) * 2, (page * 6 - SKIP) * 2);
        assert!(got.len() == all.len() && got[..from] == all[..from] && got[from..to].iter().all(|&s| s == 0));
        assert!(near(&all[to..], &got[to..]) > 30.0, "{} dB", near(&all[to..], &got[to..]));
        // From within it: the same silence, and the same after it, as the decoder begins anew there.
        for from in [from / 2 + 5, to / 2 - 1] { assert!(read(&mut reader, from, 2048) == got[from * 2..], "from {from}"); }
    }
    // Another program's stream, and no stream.
    let file = std::fs::read("tests/data/opus/silk16m_60ms.opus").unwrap();
    assert_eq!(speech::state(&&file[..], file.len() as u64), State::Other);
    assert_eq!((speech::state(&&b"OggS"[..], 4), speech::state(&&b""[..], 0)), (State::Other, State::Empty));
    assert!(speech::Reader::open(&file[..], file.len() as u64).is_none());
}

#[test]
fn a_full_disk_leaves_a_whole_opus_file() {
    let samples = tone(900 * U, true);
    let first = { let (mut tape, mut disk) = (Tape::new("a".into(), OPUS, RATE, None, 3600 * RATE as u64), Memory::default()); record(&mut tape, &mut disk, &samples, 1000); tape.finish(&mut disk).unwrap(); heard(&disk.files["a.opus"]) };
    for room in [0, 5, 6000, 20_001] {
        let (mut tape, mut disk) = (Tape::new("a".into(), OPUS, RATE, None, 3600 * RATE as u64), Memory { room: Some(room), ..Memory::default() });
        let failed = samples.chunks(1000).find_map(|piece| { tape.take(piece); loop { match tape.work(&mut disk) { Ok(true) => {} Ok(false) => return None, Err(error) => return Some(error) } } });
        assert_eq!((failed, tape.finish(&mut disk), tape.give_up(&mut disk)), (Some("full"), Err("full"), Ok(true)));
        let file = &disk.files["a.opus"];
        if file.len() == voice::HEADER { assert!(room < 6000 && tape.ms() == 0); continue; }
        let got = heard(file);
        assert!(got == first[..got.len()] && file.len() <= voice::HEADER + room && tape.ms() == got.len() as u64 / 96, "room {room}");
        assert!(matches!(speech::state(&&file[..], file.len() as u64), State::Whole(_, frames) if frames as usize == got.len() / 2));
    }
    // A disk that takes no page once and has room again: the same file as if nothing had been.
    let (mut tape, mut disk) = (Tape::new("a".into(), OPUS, RATE, None, 3600 * RATE as u64), Memory::default());
    for (n, piece) in samples.chunks(9600).enumerate() {
        tape.take(piece);
        disk.room = (n % 7 == 3).then_some(0);
        while let Ok(true) = tape.work(&mut disk) {}
    }
    disk.room = None;
    assert!(tape.finish(&mut disk) == Ok(true) && heard(&disk.files["a.opus"]) == first);
}
