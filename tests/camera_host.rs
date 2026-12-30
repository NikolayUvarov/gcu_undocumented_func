//! Host tests of `camera`'s choice of camera (camera/src/pick.rs, 158-APP-0147): `-c <n>` within what the gateway lists,
//! the next one round from the last, and the window's title. The camera's modes (camera/src/modes.rs, 158-APP-0152):
//! `-m <n>` checked, `m` and Shift+`m` round the offered ones, a mode in words. A recording's sound (camera/src/sound.rs,
//! 205-APP-0196): whole blocks, lined up with the first frame, as long as the frames, and its drift. A recording in
//! segments (camera/src/segments.rs): its list written and read again, a time found, a part exported. The application
//! (267-APP-0282): where a frame goes in its space (camera/src/place.rs); the names of photos and videos, the mode they are
//! taken in, what is told of them beside them and inside a JPEG, which gallery reads (camera/src/shots.rs).
#![allow(dead_code)]
extern crate alloc;
#[path = "../camera/src/segments.rs"]
mod segments;
#[path = "../camera/src/pick.rs"]
mod pick;
#[path = "../camera/src/modes.rs"]
mod modes;
#[path = "../camera/src/sound.rs"]
mod sound;
#[path = "../camera/src/place.rs"]
mod place;
#[path = "../camera/src/shots.rs"]
mod shots;
#[path = "../gallery/src/exif.rs"]
mod exif;
#[path = "../gallery/src/turn.rs"]
mod turn;
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[path = "../rec/src/names.rs"]
mod names;
use shots::Kind;

#[test]
fn a_camera_chosen_and_the_next_one() {
    assert_eq!(pick::chosen(0, 2), Ok(0));
    assert_eq!(pick::chosen(1, 2), Ok(1));
    assert_eq!(pick::chosen(2, 2), Err("camera 2: the video gateway lists 2 cameras, numbers 0 to 1".into()));
    assert_eq!(pick::chosen(1, 1), Err("camera 1: the video gateway lists one camera, number 0".into()));
    assert_eq!(pick::chosen(0, 0), Err("no camera (the video gateway lists none)".into()));
    assert_eq!((pick::next(0, 3), pick::next(1, 3), pick::next(2, 3)), (1, 2, 0), "round from the last to the first");
    assert_eq!((pick::next(0, 1), pick::next(0, 0)), (0, 0));
    assert_eq!(pick::title(1, 3, "USB2.0 HD UVC WebCam"), "camera 2/3: USB2.0 HD UVC WebCam");
}

#[test]
fn the_cameras_modes_stepped_and_named() {
    // The Ryzen's camera 0 lists MJPEG modes not offered yet beside YUY2 ones (DRV, 2026-11-21): steps skip them.
    let offered = [true, false, true, false, true];
    assert_eq!((modes::step(&offered, Some(0), true), modes::step(&offered, Some(2), true), modes::step(&offered, Some(4), true)), (Some(2), Some(4), Some(0)));
    assert_eq!((modes::step(&offered, Some(0), false), modes::step(&offered, Some(4), false)), (Some(4), Some(2)), "Shift+m: the one before, round");
    assert_eq!((modes::step(&offered, None, true), modes::step(&offered, None, false)), (Some(0), Some(4)), "a size none of the modes has: from either end");
    assert_eq!(modes::step(&offered, Some(1), true), Some(2), "from a mode no longer offered");
    assert_eq!((modes::step(&[true], Some(0), true), modes::step(&[false, true], Some(1), false), modes::step(&[], None, true)), (None, None, None), "one mode only, or none");
    // The test pattern's three modes (DRV's 158-DRV-0083): 640x480 at 30, 320x240 at 10, 160x120 at 5.
    assert_eq!(modes::chosen(1, &[true, true, true], 0), Ok(1));
    assert_eq!(modes::chosen(3, &[true, true, true], 0), Err("mode 3: the gateway lists 3 modes for camera 0, numbers 0 to 2".into()));
    assert_eq!(modes::chosen(1, &offered, 0), Err("mode 1 of camera 0 is listed but not offered now".into()));
    assert_eq!(modes::chosen(0, &[], 1), Err("camera 1: the gateway lists no modes".into()));
    assert_eq!((modes::describe(0, 640, 480, 30), modes::describe(3, 160, 120, 5), modes::encoding(9)), ("640x480 at 30/s YUY2".into(), "160x120 at 5/s SYNTHETIC".into(), "UNKNOWN"));
}

fn samples(bytes: &[u8]) -> Vec<i16> { bytes.chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect() }

#[test]
fn sound_taken_in_whole_blocks() {
    let (mut blocks, mut out) = (sound::Blocks::new(2), Vec::new());
    blocks.take(&[1, 2, 3], &mut out);
    assert_eq!(samples(&out), [1, 2], "a part block waits");
    blocks.take(&[4, 5, 6, 7], &mut out);
    assert_eq!(samples(&out), [1, 2, 3, 4, 5, 6]);
    assert_eq!((blocks.read, blocks.written, blocks.short()), (3, 3, 0), "no limit, nothing short");
    blocks.limit(5);
    assert_eq!(blocks.short(), 2);
}

#[test]
fn sound_lined_up_with_the_first_frame_and_as_long_as_the_frames() {
    // The capture began 2 blocks before the first frame's time: those are dropped, across reads.
    let (mut blocks, mut out) = (sound::Blocks::new(2), Vec::new());
    blocks.align(2, &mut out);
    blocks.take(&[1, 1], &mut out);
    blocks.take(&[2, 2, 3, 3, 4, 4], &mut out);
    assert_eq!(samples(&out), [3, 3, 4, 4]);
    assert_eq!((blocks.read, blocks.written), (4, 2), "every block read counts for the drift, only those kept are written");
    // It began 2 blocks after: silence first; and no more than the limit, the rest read and not written.
    let (mut blocks, mut out) = (sound::Blocks::new(2), Vec::new());
    blocks.limit(4);
    blocks.align(-2, &mut out);
    blocks.take(&[5, 5, 6, 6, 7, 7], &mut out);
    assert_eq!(samples(&out), [0, 0, 0, 0, 5, 5, 6, 6]);
    assert_eq!((blocks.read, blocks.written, blocks.short()), (3, 4, 0));
    blocks.take(&[8, 8], &mut out);
    assert_eq!(out.len(), 16, "past the limit nothing is written");
    // Silence never goes past the limit either.
    let (mut blocks, mut out) = (sound::Blocks::new(1), Vec::new());
    blocks.limit(3);
    blocks.align(-10, &mut out);
    assert_eq!((out.len(), blocks.written), (6, 3));
}

#[test]
fn the_first_frames_place_in_the_sound_and_the_drift() {
    // 48 kHz: a frame due 10 ms after the capture began is 480 blocks into it; 10 ms before, -480.
    assert_eq!(sound::offset(1_010_000, 1_000_000_000, 48_000), 480);
    assert_eq!(sound::offset(990_000, 1_000_000_000, 48_000), -480);
    assert_eq!(sound::offset(1_000_000, 1_000_000_000, 48_000), 0);
    // 2 s at 48 kHz read over 2.05 s: 50 ms behind.
    assert_eq!(sound::drift_us(96_000, 48_000, 2_050_000_000), -50_000);
    assert_eq!(sound::drift_us(96_000, 48_000, 2_000_000_000), 0);
    assert_eq!((sound::ms(-50_000), sound::ms(1_234), sound::ms(0)), ("-50.0".into(), "1.2".into(), "0.0".into()));
    let line = sound::Summary { written: 96_000, short: 0, lost: 0, rate: 48_000, chunks: 20, overflows: 0, capture_after_frame_us: -12_300, drift_us: -50_000, over_us: 2_050_000 }.line();
    assert_eq!(line, "SOUND 96000 SAMPLES AT 48000 HZ (2000.0 MS) IN 20 CHUNKS, 0 OVERFLOWS, THE MICROPHONE FROM -12.3 MS (THE FIRST FRAME AT 0), DRIFT -50.0 MS OVER 2050.0 MS");
    let line = sound::Summary { written: 95_000, short: 1_000, lost: 4_800, rate: 48_000, chunks: 20, overflows: 1, capture_after_frame_us: 4_000, drift_us: -80_000, over_us: 2_059_100 }.line();
    assert_eq!(line, "SOUND 95000 SAMPLES AT 48000 HZ (1979.1 MS), SHORT BY 1000 SAMPLES IN 20 CHUNKS, 1 OVERFLOWS (100.0 MS LOST, SILENCE IN THEIR PLACE), THE MICROPHONE FROM 4.0 MS (THE FIRST FRAME AT 0), DRIFT -80.0 MS OVER 2059.1 MS");
}

#[test]
fn samples_the_device_lost_given_back_as_silence() {
    // 48 kHz: 500 ms since the capture began, 12 000 blocks read; 20 ms may wait in the device: 11 040 behind.
    assert_eq!(sound::behind(500_000_000, 48_000, 12_000, 960), 11_040);
    assert_eq!(sound::behind(500_000_000, 48_000, 24_000, 960), 0, "nothing lost");
    assert_eq!(sound::behind(500_000_000, 48_000, 23_500, 960), 0, "within what the device may hold");
    // Two blocks read, then an overflow: three lost blocks go in as silence where they were lost, before the next read.
    let (mut blocks, mut out) = (sound::Blocks::new(2), Vec::new());
    blocks.take(&[1, 1, 2, 2], &mut out);
    let at = out.len();
    blocks.take(&[7, 7], &mut out);
    blocks.fill(3, &mut out, at);
    assert_eq!(samples(&out), [1, 1, 2, 2, 0, 0, 0, 0, 0, 0, 7, 7]);
    assert_eq!((blocks.read, blocks.lost, blocks.written), (3, 3, 6), "the clock counts the lost blocks, the file their silence");
    // Lost before the first frame's time: those were to be dropped anyway; within the limit only.
    let (mut blocks, mut out) = (sound::Blocks::new(1), Vec::new());
    blocks.align(4, &mut out);
    blocks.limit(5);
    blocks.fill(10, &mut out, 0);
    assert_eq!((out.len(), blocks.lost, blocks.written), (10, 10, 5), "4 were to be dropped, 6 more lost, 5 fit");
    blocks.take(&[9], &mut out);
    assert_eq!(out.len(), 10, "past the limit nothing is written");
}

fn listed(segments: &[(u64, u32)], rate: u32) -> segments::List {
    let head = segments::Head { width: 320, height: 240, fps: 10, rate, channels: if rate > 0 { 2 } else { 0 } };
    let segments = segments.iter().enumerate().map(|(n, &(first_frame, frames))| segments::Segment {
        name: format!("rec-{:03}.avi", n), first_frame, frames,
        first_sample: segments::sample_of(first_frame, rate, 10), samples: segments::sample_of(first_frame + frames as u64, rate, 10) - segments::sample_of(first_frame, rate, 10), bytes: 1000 + n as u64,
    }).collect();
    let mut list = segments::List { head, segments, whole: 0 };
    list.whole = list.text().len();
    list
}

#[test]
fn sound_ahead_of_the_frames_waits_for_its_segment() {
    // 1 s segments at 48 kHz: the sound reaches past the last open segment, as on a fast host with a slow encoder.
    let end = |frame| segments::sample_of(frame, 48_000, 10);
    assert_eq!(segments::shares(0, 106_699, &[end(10)]), vec![48_000]);
    // The rest waits: the next read starts where the first segment ended, with the second segment open.
    assert_eq!(segments::shares(48_000, 58_699 + 37_301, &[end(10), end(20)]), vec![0, 48_000]);
    assert_eq!(segments::shares(96_000, 48_000, &[end(20), end(30)]), vec![0, 48_000]);
    // Two segments still open share one read at their boundary; nothing is taken past the last end.
    assert_eq!(segments::shares(40_000, 20_000, &[end(10), end(20)]), vec![8_000, 12_000]);
    assert_eq!(segments::shares(90_000, 20_000, &[end(10), end(20)]), vec![0, 6_000]);
    // One file without segments takes everything.
    assert_eq!(segments::shares(5, 7, &[u64::MAX]), vec![7]);
}

#[test]
fn a_segments_list_written_and_read_again() {
    let list = listed(&[(0, 10), (10, 10), (20, 7)], 48_000);
    let text = list.text();
    assert_eq!(text, "MIND RECORDING 1 320X240 10/S SOUND 48000 2\nrec-000.avi 0 10 0 48000 1000\nrec-001.avi 10 10 48000 48000 1001\nrec-002.avi 20 7 96000 33600 1002\n");
    assert_eq!(segments::parse(&text), Ok(list.clone()));
    assert_eq!(list.frames(), 27);
    // A line cut short by the power going is not read, and `whole` says where it began.
    let cut = format!("{}rec-003.avi 27 1", text);
    assert_eq!(segments::parse(&cut).map(|l| (l.segments.len(), l.whole)), Ok((3, text.len())));
    // Without sound.
    let quiet = listed(&[(0, 10)], 0);
    assert_eq!(quiet.text(), "MIND RECORDING 1 320X240 10/S SOUND 0 0\nrec-000.avi 0 10 0 0 1000\n");
    assert_eq!(segments::parse(&quiet.text()), Ok(quiet));
}

#[test]
fn a_list_not_as_written_refused() {
    assert_eq!(segments::parse("MIND RECORDING 2 320X240 10/S SOUND 0 0\n"), Err("MIND RECORDING 2: this camera reads version 1 only".into()), "another version, by name");
    assert_eq!(segments::parse("RIFF....AVI "), Err("not a recording list (MIND RECORDING 1)".into()));
    assert_eq!(segments::parse("MIND RECORDING 1 320X240 0/S SOUND 0 0\n"), Err("line 1: MIND RECORDING 1 320X240 0/S SOUND 0 0".into()), "no rate");
    assert_eq!(segments::parse("MIND RECORDING 1 320X240 10/S SOUND 0 0\nrec-000.avi 0 ten 0 0 1\n"), Err("line 2: rec-000.avi 0 ten 0 0 1".into()));
    assert_eq!(segments::parse("MIND RECORDING 1 320X240 10/S SOUND 0 0\n../x.avi 0 1 0 0 1\n"), Err("line 2: ../x.avi 0 1 0 0 1".into()), "a name beside the list only");
}

#[test]
fn segments_named_beside_their_list() {
    assert_eq!(segments::segment_path("data/rec.lst", 0), "data/rec-000.avi");
    assert_eq!(segments::segment_path("ram:rec", 12), "ram:rec-012.avi");
    assert_eq!(segments::segment_path("data.d/rec", 1), "data.d/rec-001.avi", "a dot in a directory is not an extension");
    assert_eq!(segments::file_name("data/rec-001.avi"), "rec-001.avi");
    assert_eq!((segments::beside("data/rec.lst", "rec-001.avi"), segments::beside("rec.lst", "rec-001.avi")), ("data/rec-001.avi".into(), "rec-001.avi".into()));
    // The sound splits where the frames do: the segments' samples add up to the whole.
    let (rate, fps) = (44_100, 30);
    let edges: Vec<u64> = [0, 30, 60, 77].iter().map(|&f| segments::sample_of(f, rate, fps)).collect();
    assert_eq!(edges, [0, 44_100, 88_200, 113_190]);
}

#[test]
fn a_time_found_and_a_part_exported() {
    let list = listed(&[(0, 10), (10, 10), (20, 7)], 48_000);
    assert_eq!((segments::at(&list, 0), segments::at(&list, 999), segments::at(&list, 1000), segments::at(&list, 2650)), (Some((0, 0)), Some((0, 9)), Some((1, 0)), Some((2, 6))));
    assert_eq!(segments::at(&list, 2700), None, "past the end");
    assert_eq!(segments::covering(&list, 1200, 2100), 1..3);
    assert_eq!(segments::covering(&list, 1000, 2000), 1..2, "a segment ending where the part begins is not in it");
    assert_eq!((segments::covering(&list, 0, 5000), segments::covering(&list, 2700, 3000), segments::covering(&list, 500, 500)), (0..3, 0..0, 0..0));
    let part = segments::export(&list, 1..3, "out/part.lst");
    assert_eq!(part.text(), "MIND RECORDING 1 320X240 10/S SOUND 48000 2\npart-000.avi 0 10 0 48000 1001\npart-001.avi 10 7 48000 33600 1002\n");
    assert_eq!(part.whole, part.text().len());
}

#[test]
fn the_picture_shown_at_a_frame() {
    // An empty frame repeats the one before it.
    let frames = [(4, 900), (912, 0), (920, 0), (928, 880), (1016, 0)];
    assert_eq!([0, 1, 2, 3, 4, 9].map(|f| segments::picture_at(&frames, f)), [Some(0), Some(0), Some(0), Some(3), Some(3), Some(3)]);
    assert_eq!(segments::picture_at(&[(4, 0), (12, 0)], 1), None, "the picture is in an earlier segment");
    assert_eq!(segments::picture_at(&[], 0), None);
}

#[test]
fn a_frame_in_the_space_there_is() {
    let frame: Vec<u32> = (0..12).collect();
    let drawn = |space: (usize, usize), fit: bool| {
        let (place, mut out) = (place::Place::new(space, 4, 3, fit), vec![99; space.0 * space.1]);
        place.draw(&frame, 4, &mut out, space.0);
        out
    };
    assert_eq!(drawn((4, 3), true), frame, "at its own size it is copied unchanged");
    assert_eq!(drawn((8, 6), true), (0..48).map(|at| (at / 8 / 2 * 4 + at % 8 / 2) as u32).collect::<Vec<_>>(), "twice as large");
    let wide = drawn((9, 3), true);
    assert_eq!((&wide[..9], &wide[9..18]), (&[99, 99, 0, 1, 2, 3, 99, 99, 99][..], &[99, 99, 4, 5, 6, 7, 99, 99, 99][..]), "in the middle of a wider space, its aspect kept");
    let high = drawn((2, 5), true);
    assert_eq!(high, [99, 99, 99, 99, 0, 2, 99, 99, 99, 99], "smaller: every second pixel, one row of three");
    assert_eq!(drawn((2, 2), false), [0, 1, 4, 5], "at its own size on a smaller screen its corner is seen");
    // A space of nothing but a pixel holds one: nothing is drawn past it.
    assert_eq!(drawn((1, 1), true), [0]);
}

#[test]
fn photos_and_videos_are_named_by_their_time() {
    let taken = ["2026-12-24_1423_07", "2026-12-24_1423_07-2"];
    let stem = names::stem((2026, 12, 24), 14 * 3600 + 23 * 60 + 7);
    assert_eq!(shots::free(&stem, |_| false), "2026-12-24_1423_07");
    assert_eq!(shots::free(&stem, |name| taken.contains(&name)), "2026-12-24_1423_07-3", "three within one second");
    assert_eq!((shots::beside("data/photos/2026-12-24_1423_07.jpg").as_str(), shots::beside("video-001").as_str()), ("data/photos/2026-12-24_1423_07.json", "video-001.json"));
    assert_eq!((Kind::Photo.place(), Kind::Video.place(), Kind::Photo.other(), Kind::Video.other()), ("data/photos", "data/videos", Kind::Video, Kind::Photo));
    assert_eq!([0, 3, 10, 7].map(shots::next_timer), [3, 10, 0, 0]);
}

#[test]
fn the_mode_a_photo_and_a_video_are_taken_in() {
    let best = |modes: &[(usize, usize, u8)], kind| shots::best(modes.iter().enumerate().map(|(i, m)| (m.0, m.1, m.2, i)), kind);
    let pattern = [(640, 480, 30), (320, 240, 10), (160, 120, 5)];
    assert_eq!((best(&pattern, Kind::Photo), best(&pattern, Kind::Video)), (Some(0), Some(0)));
    // A camera whose largest pictures come slowly, as YUY2 over USB 2.0 does.
    let camera = [(640, 480, 30), (640, 480, 60), (1280, 720, 10), (1920, 1080, 5), (1920, 1080, 3), (320, 240, 30)];
    assert_eq!(best(&camera, Kind::Photo), Some(3), "the largest picture, the sooner of the two");
    assert_eq!(best(&camera, Kind::Video), Some(0), "the largest that moves smoothly, no faster than it needs");
    let slow = [(640, 480, 15), (1280, 720, 15), (1920, 1080, 15), (320, 240, 15)];
    assert_eq!((best(&slow, Kind::Photo), best(&slow, Kind::Video)), (Some(2), Some(1)), "a video of 1280x720 at most");
    assert_eq!((best(&[(1920, 1080, 30)], Kind::Video), best(&[], Kind::Photo), best(&[(0, 0, 30)], Kind::Photo)), (Some(0), None, None));
}

#[test]
fn what_is_told_of_a_photo() {
    let taken = Some(((2026, 12, 24), 14 * 3600 + 23 * 60 + 7));
    assert_eq!(shots::told(Kind::Photo, "2026-12-24_1423_07.jpg", "test pattern", "640x480 at 30/s SYNTHETIC", (640, 480), taken, 180),
               "{\"photo\":\"2026-12-24_1423_07.jpg\",\"camera\":\"test pattern\",\"mode\":\"640x480 at 30/s SYNTHETIC\",\"width\":640,\"height\":480,\"taken\":\"2026-12-24T14:23:07+03:00\"}\n");
    assert!(shots::told(Kind::Video, "a.avi", "", "", (1, 1), taken, -210).ends_with("T14:23:07-03:30\"}\n"), "west of UTC by three hours and a half");
    // A camera names itself, and may say anything; without a clock there is no time.
    assert_eq!(shots::told(Kind::Video, "video-001.avi", "a \"b\" \\ \u{1}c", "", (4, 3), None, 0), "{\"video\":\"video-001.avi\",\"camera\":\"a \\\"b\\\" \\\\  c\",\"mode\":\"\",\"width\":4,\"height\":3}\n");
}

#[test]
fn a_photo_says_its_camera_and_time_and_still_decodes() {
    let pixels: Vec<u32> = (0..32 * 16).map(|at| if at % 32 < 16 { 0xFF_0000 } else { 0x00_00FF }).collect();
    let mut plain = Vec::new();
    jpeg::Encoder::new(92).encode(&pixels, 32, 16, 32, &mut plain);
    let decoded = |bytes: &[u8]| { let mut rows = Vec::new(); let size = jpegdec::decode(bytes, 4096, &mut |_, row| rows.extend_from_slice(row)).unwrap(); (size, rows) };
    let taken = Some(((2026, 2, 3), 4 * 3600 + 5 * 60 + 6));
    for (camera, taken) in [("test pattern", taken), ("USB2.0 HD UVC WebCam", taken), ("ab", taken), ("abc", None), ("abcd", taken), ("", taken), ("camera", None)] {
        let mut photo = plain.clone();
        shots::insert(&mut photo, &shots::exif(camera, taken));
        assert_eq!(&photo[..20], &plain[..20], "the JFIF segment stays the first");
        assert_eq!(&photo[photo.len() - (plain.len() - 20)..], &plain[20..], "and nothing else changes");
        let said = exif::read(&photo);
        assert_eq!((said.camera.as_str(), said.taken, said.turn), (camera, taken.map(|(day, _)| (day, (4, 5, 6))), turn::Turn::of(1)));
        assert_eq!(decoded(&photo), decoded(&plain));
    }
}

#[test]
fn the_screen_of_the_application() {
    assert_eq!(shots::state(Kind::Photo, false, true, 0), "Photo · JPEG");
    assert_eq!(shots::state(Kind::Photo, true, true, 3), "Photo · BMP · timer 3 s");
    assert_eq!((shots::state(Kind::Video, true, true, 0), shots::state(Kind::Video, false, false, 10)), ("Video · with sound".into(), "Video · no sound · timer 10 s".into()));
    // Its window: the picture at its own size when the screen has the room, else as large as leaves an eighth of it free.
    let bars = |width: usize| if width < 400 { 112 } else { 80 };
    assert_eq!(shots::window((320, 240), (1280, 800), bars), (320, 352));
    assert_eq!(shots::window((640, 480), (1280, 800), bars), (640, 560));
    assert_eq!(shots::window((1920, 1080), (1280, 800), bars), (1102, 699), "as high as is left over the bars");
    let phone = shots::window((1920, 1080), (720, 1600), bars);
    assert_eq!(phone, (630, 354 + 80), "as wide as a phone's screen lets it");
    assert_eq!(shots::window((0, 0), (0, 0), bars).0, 1, "no size of nothing");
}
