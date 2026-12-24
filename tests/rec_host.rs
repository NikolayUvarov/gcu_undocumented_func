//! rec's parts (269-APP-0270) on the host: the WAV it writes, and the same sound got back when the recording is cut
//! after any second; one channel or two as the sound shows; the split into files with nothing lost between; the marks
//! kept beside each file; a full disk; the names, times and the level meter.
extern crate alloc;
extern crate self as mind;

#[allow(dead_code)]
#[path = "../libmind/src/json.rs"]
mod json;
#[allow(dead_code)]
#[path = "../rec/src/level.rs"]
mod level;
#[path = "../rec/src/names.rs"]
mod names;
#[path = "../rec/src/notes.rs"]
mod notes;
#[path = "../rec/src/tape.rs"]
mod tape;
#[path = "../rec/src/wav.rs"]
mod wav;

use notes::Notes;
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
        assert!(sound.len() <= PIECE && (file.len() + sound.len()) / PIECE <= file.len() / PIECE + 1, "a piece crosses no multiple of itself");
        file.extend_from_slice(sound);
        Ok(())
    }
    fn flush(&mut self) -> Result<(), Self::Error> { self.after.push(self.files.clone()); Ok(()) }
    fn end(&mut self, header: &[u8], size: u64) -> Result<(), Self::Error> {
        let file = self.files.get_mut(&self.open.take().unwrap()).unwrap();
        file[..HEADER].copy_from_slice(header);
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
    if let State::Cut(format, sound) = was { file.truncate(HEADER + sound as usize); file[..HEADER].copy_from_slice(&header(format, Some(sound))); }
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
        let (mut tape, mut disk) = (Tape::new("a".into(), RATE, None, 3600 * RATE as u64), Memory::default());
        record(&mut tape, &mut disk, &samples, step);
        assert_eq!((tape.ms(), tape.files(), tape.name().as_str()), (7770, 1, "a.wav"));
        // All but a piece is in the file, and the file ends where a piece does.
        let size = disk.files["a.wav"].len();
        assert_eq!((size % PIECE, size / PIECE), (0, (HEADER + samples.len() * format.channels as usize) / PIECE));
        assert_eq!((state(&disk.files["a.wav"][..HEADER], size as u64), tape.behind() < 171), (State::Cut(format, (size - HEADER) as u32), true));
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
        let (mut tape, mut disk) = (Tape::new("a".into(), RATE, None, 5 * RATE as u64), Memory::default());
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
                files.get_mut(&names::part("a", parts)).unwrap().extend(std::iter::repeat_n(0x55u8, torn));
                let mut got = Vec::new();
                for part in 1..=parts {
                    let file = files.get_mut(&names::part("a", part)).unwrap();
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
    assert_eq!(state(&whole, 444), State::Whole(format, 400));
    // The header of a file completed once and written on, or one that lost its end: what is there counts.
    assert_eq!((state(&whole, 844), state(&whole, 244)), (State::Cut(format, 800), State::Cut(format, 200)));
    let open = header(format, None);
    assert_eq!((&open[4..8], &open[40..44]), (&OPEN.to_le_bytes()[..], &OPEN.to_le_bytes()[..]));
    assert_eq!((state(&open, 44), state(&open, 47), state(&open, 48), state(&[], 0)), (State::Empty, State::Empty, State::Cut(format, 4), State::Empty));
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
    let mut tape = Tape::new("z".into(), RATE, None, 10 * RATE as u64);
    record(&mut tape, &mut disk, &vec![0; rate * 4], 480);
    assert_eq!((tape.finish(&mut disk), tape.channels()), (Ok(true), Some(2)));
    // Zeros for half a second, then one microphone: one channel, as the first second says.
    let mut samples = made(3 * rate, false);
    samples[..rate].fill(0);
    let (mut tape, mut disk) = (Tape::new("w".into(), RATE, None, 10 * RATE as u64), Memory::default());
    record(&mut tape, &mut disk, &samples, 480);
    assert_eq!((tape.finish(&mut disk), tape.channels(), sound(&disk.files["w.wav"]).1 == samples), (Ok(true), Some(1), true));
    // Alike for three seconds and a half, then not: the first file has the whole pieces before, the next goes on in two.
    let mut samples = made(5 * rate, false);
    for f in samples[rate * 7..].chunks_exact_mut(2) { f[1] = f[1].wrapping_add(9); }
    let (mut tape, mut disk) = (Tape::new("a".into(), RATE, None, 10 * RATE as u64), Memory::default());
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
        let (samples, mut disk, mut tape) = (made(250 * U, stereo), Memory::default(), Tape::new("a".into(), RATE, Some(asked), 10 * RATE as u64));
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
    let (mut tape, mut disk) = (Tape::new("a".into(), RATE, None, 250 * U as u64), Memory::default());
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
    let (mut tape, mut disk) = (Tape::new("a".into(), RATE, None, 1000 * U as u64), Memory::default());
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
    let (mut tape, mut disk) = (Tape::new("b".into(), RATE, None, 1000), Memory::default());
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
        let (mut tape, mut disk) = (Tape::new("a".into(), RATE, None, 3600 * RATE as u64), Memory { room: Some(room), ..Memory::default() });
        let failed = samples.chunks(1000).find_map(|piece| { tape.take(piece); loop { match tape.work(&mut disk) { Ok(true) => {} Ok(false) => return None, Err(error) => return Some(error) } } });
        assert_eq!((failed, tape.give_up(&mut disk)), (Some("full"), Ok(true)));
        // The pieces that fitted, and no part of the one that did not.
        let whole = (HEADER + room) / PIECE * PIECE;
        let bytes = whole.saturating_sub(HEADER);
        assert!(sound(&disk.files["a.wav"]).1 == samples[..bytes / 2], "room {room}");
        assert_eq!(state(&disk.files["a.wav"][..HEADER], disk.files["a.wav"].len() as u64), State::Whole(format, bytes as u32));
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
    let mut tape = Tape::new("a".into(), RATE, None, 1000);
    assert_eq!((0..notes::MOST + 5).filter(|_| tape.mark()).count(), notes::MOST);
}

#[test]
fn names_say_when_and_sort_newest_first() {
    assert_eq!(names::stem((2026, 12, 13), 14 * 3600 + 23 * 60 + 7), "2026-12-13_1423_07");
    assert_eq!((names::part("x", 1), names::part("x", 12), names::undated(7), names::notes("x-2.wav")), ("x.wav".into(), "x-12.wav".into(), "recording-007".into(), "x-2.json".into()));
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
