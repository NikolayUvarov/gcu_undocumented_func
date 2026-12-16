//! Host tests of `camera`'s choice of camera (camera/src/pick.rs, 158-APP-0147): `-c <n>` within what the gateway lists,
//! the next one round from the last, and the window's title. The camera's modes (camera/src/modes.rs, 158-APP-0152):
//! `-m <n>` checked, `m` and Shift+`m` round the offered ones, a mode in words. A recording's sound (camera/src/sound.rs,
//! 205-APP-0196): whole blocks, lined up with the first frame, as long as the frames, and its drift.
#![allow(dead_code)]
extern crate alloc;
#[path = "../camera/src/pick.rs"]
mod pick;
#[path = "../camera/src/modes.rs"]
mod modes;
#[path = "../camera/src/sound.rs"]
mod sound;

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
    let line = sound::Summary { written: 96_000, short: 0, lost: 0, rate: 48_000, chunks: 20, overflows: 0, capture_after_frame_us: -12_300, drift_us: -50_000 }.line();
    assert_eq!(line, "SOUND 96000 SAMPLES AT 48000 HZ (2000.0 MS) IN 20 CHUNKS, 0 OVERFLOWS, THE MICROPHONE FROM -12.3 MS (THE FIRST FRAME AT 0), DRIFT -50.0 MS");
    let line = sound::Summary { written: 95_000, short: 1_000, lost: 4_800, rate: 48_000, chunks: 20, overflows: 1, capture_after_frame_us: 4_000, drift_us: -80_000 }.line();
    assert_eq!(line, "SOUND 95000 SAMPLES AT 48000 HZ (1979.1 MS), SHORT BY 1000 SAMPLES IN 20 CHUNKS, 1 OVERFLOWS (100.0 MS LOST, SILENCE IN THEIR PLACE), THE MICROPHONE FROM 4.0 MS (THE FIRST FRAME AT 0), DRIFT -80.0 MS");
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
