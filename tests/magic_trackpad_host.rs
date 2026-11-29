//! Host tests of the Magic Trackpads' touch reports (libmind/src/hid.rs, 700-BLT-0013): reports built from the format
//! hid-magicmouse (Linux v6.12) reads, for the first trackpad (report 0x28, and 0xF7 with two in one) and the second
//! (0x31), decoded into fingers and through the MacBook's gestures: one finger moving, a press with one and two fingers,
//! a two-finger tap, three fingers scrolling. Evidence for this decoding only, not for a trackpad (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/hid.rs"]
mod hid;
#[path = "../libmind/src/keys.rs"]
mod keys;

use abi::{pointer_across, pointer_fields, POINTER_LEFT, POINTER_RIGHT};
use hid::*;

#[derive(Clone, Copy, PartialEq)]
enum Model { First, Second }

/// A finger: tracking ID, X and Y in the device's units (Y upwards), touching.
type Touch = (u8, i16, i16, bool);

/// One touch's 9 bytes as the model sends them.
fn touch(model: Model, (id, x, y, on): Touch) -> [u8; 9] {
    let (x, y) = (x as u16 & 0x1FFF, y as u16 & 0x1FFF);
    let mut t = [0u8; 9];
    t[0] = x as u8;
    t[1] = (x >> 8) as u8 & 0x1F | (y as u8 & 0x07) << 5;
    t[2] = (y >> 3) as u8;
    t[3] = (y >> 11) as u8 & 0x03;
    t[4] = 0x30; t[5] = 0x28; // touch major and minor
    match model {
        // Size 0x25 in bits 0-5 of byte 6 and the ID's two low bits above it; the ID's high bits and the orientation
        // (32: none) in byte 7; the state in byte 8 (0x40: in contact, 0x00: lifted).
        Model::First => { t[6] = 0x25 | (id & 3) << 6; t[7] = (id >> 2) & 3 | 32 << 2; t[8] = if on { 0x40 } else { 0x00 }; }
        // Size in byte 6, pressure in byte 7, the ID and the orientation in byte 8, the state in the top of byte 3
        // (0x80: in contact, 0x40 lifting).
        Model::Second => { t[3] |= if on { 0x80 } else { 0x40 }; t[6] = 0x25; t[7] = 0x40; t[8] = id & 0x0F | 4 << 5; }
    }
    t
}

fn report(model: Model, button: bool, touches: &[Touch]) -> Vec<u8> {
    let mut r = vec![if model == Model::First { MAGIC_TRACKPAD } else { MAGIC_TRACKPAD_2 }, button as u8 | 0x40, 0x12, 0x34];
    for &t in touches { r.extend_from_slice(&touch(model, t)); }
    r
}

type Event = (u8, i32, i32, i32, i32);

fn feed(pad: &mut MagicTrackpad, r: &[u8], now: u64) -> Vec<Event> {
    let mut out = Vec::new();
    assert!(pad.feed(r, now, &mut |e| { let (b, dx, dy, w) = pointer_fields(e); out.push((b, dx, dy, w, pointer_across(e))); }), "a touch report");
    out
}

fn fingers(r: &[u8]) -> Option<(Vec<Finger>, bool)> {
    let mut out = [Finger::default(); FINGERS];
    magic_trackpad_fingers(r, &mut out).map(|(n, b)| (out[..n].to_vec(), b))
}

const MODELS: [Model; 2] = [Model::First, Model::Second];

#[test]
fn touches_decode_with_their_signs_ids_and_contact() {
    for model in MODELS {
        let (f, button) = fingers(&report(model, true, &[(3, -2909, 2565, true), (14, 3167, -2456, false), (0, 1, -1, true)])).expect("fingers");
        assert!(button);
        // Doubled: about the Wellspring's units a millimetre.
        assert_eq!(f, vec![Finger { id: 3, x: -5818, y: 5130, touching: true }, Finger { id: 14, x: 6334, y: -4912, touching: false }, Finger { id: 0, x: 2, y: -2, touching: true }]);
        // The extremes of 13 bits.
        let (f, button) = fingers(&report(model, false, &[(15, -4096, 4095, true)])).unwrap();
        assert_eq!((f[0].id, f[0].x, f[0].y, button), (15, -8192, 8190, false));
        // No touches: the fingers all lifted.
        assert_eq!(fingers(&report(model, false, &[])), Some((vec![], false)));
    }
}

#[test]
fn other_reports_are_no_touches() {
    let mut pad = MagicTrackpad::new();
    let mut out = Vec::new();
    // A boot mouse's report, the first report seen on the Ryzen ([60, 01]), a torn touch, sixteen touches, a double cut short.
    let mut torn = report(Model::First, false, &[(1, 0, 0, true)]);
    torn.pop();
    let sixteen = report(Model::Second, false, &[(1, 0, 0, true); 16]);
    for r in [&[0x02, 0x00, 0x0B, 0x00][..], &[0x60, 0x01], &[0x28, 0, 0], &torn, &sixteen, &[0xF7, 40, 0x28, 0, 0, 0], &[0xF7], &[]] {
        assert!(!pad.feed(r, 0, &mut |e| out.push(e)), "{:02X?}", r);
    }
    assert!(out.is_empty());
    assert!(fingers(&report(Model::Second, false, &[(1, 0, 0, true); 15])).is_some());
}

#[test]
fn one_finger_moves_the_pointer_down_as_y_falls() {
    for model in MODELS {
        let mut pad = MagicTrackpad::new();
        assert!(feed(&mut pad, &report(model, false, &[(1, 0, 500, true)]), 0).is_empty()); // the first report places it
        // 12 and -12 units: 24 doubled, 8 a pixel.
        assert_eq!(feed(&mut pad, &report(model, false, &[(1, 12, 488, true)]), 11), vec![(0, 3, 3, 0, 0)]);
        // 100 units (200 doubled) at once: three times as far.
        assert_eq!(feed(&mut pad, &report(model, false, &[(1, 112, 488, true)]), 22), vec![(0, 75, 0, 0, 0)]);
        // Another finger in its place: no jump.
        assert!(feed(&mut pad, &report(model, false, &[(2, 900, -900, true)]), 33).is_empty());
        assert_eq!(feed(&mut pad, &report(model, false, &[(2, 904, -900, true)]), 44), vec![(0, 1, 0, 0, 0)]);
        assert!(feed(&mut pad, &report(model, false, &[(2, 904, -900, false)]), 55).is_empty());
    }
}

#[test]
fn a_press_with_one_finger_is_left_and_with_two_right() {
    for model in MODELS {
        let mut pad = MagicTrackpad::new();
        feed(&mut pad, &report(model, false, &[(1, 0, 0, true)]), 0);
        assert_eq!(feed(&mut pad, &report(model, true, &[(1, 0, 0, true)]), 11), vec![(POINTER_LEFT, 0, 0, 0, 0)]);
        assert_eq!(feed(&mut pad, &report(model, false, &[(1, 0, 0, true)]), 22), vec![(0, 0, 0, 0, 0)]);
        feed(&mut pad, &report(model, false, &[(1, 0, 0, false)]), 33);
        let two = [(4, -600, 0, true), (5, 600, 0, true)];
        feed(&mut pad, &report(model, false, &two), 400);
        assert_eq!(feed(&mut pad, &report(model, true, &two), 411), vec![(POINTER_RIGHT, 0, 0, 0, 0)]);
        // One lifted while the pad is held: the right button stays until the pad is up.
        assert!(feed(&mut pad, &report(model, true, &[(4, -600, 0, true), (5, 600, 0, false)]), 422).iter().all(|e| e.0 == POINTER_RIGHT));
        assert_eq!(feed(&mut pad, &report(model, false, &[(4, -600, 0, true)]), 433), vec![(0, 0, 0, 0, 0)]);
        assert!(feed(&mut pad, &report(model, false, &[(4, -600, 0, false)]), 444).is_empty()); // pressed: no tap
    }
}

#[test]
fn a_quick_two_finger_tap_is_a_right_click() {
    for model in MODELS {
        let mut pad = MagicTrackpad::new();
        feed(&mut pad, &report(model, false, &[(1, -400, 0, true), (2, 400, 0, true)]), 0);
        feed(&mut pad, &report(model, false, &[(1, -395, 3, true), (2, 405, 3, true)]), 80);
        assert_eq!(feed(&mut pad, &report(model, false, &[(1, -395, 3, false), (2, 405, 3, false)]), 160), vec![(POINTER_RIGHT, 0, 0, 0, 0), (0, 0, 0, 0, 0)]);
        // Held too long, or moved far: no click.
        feed(&mut pad, &report(model, false, &[(3, -400, 0, true), (4, 400, 0, true)]), 1000);
        assert!(feed(&mut pad, &report(model, false, &[]), 1400).is_empty());
        feed(&mut pad, &report(model, false, &[(3, -400, 0, true), (4, 400, 0, true)]), 2000);
        feed(&mut pad, &report(model, false, &[(3, -250, 0, true), (4, 550, 0, true)]), 2050);
        assert!(feed(&mut pad, &report(model, false, &[]), 2100).is_empty());
    }
}

#[test]
fn three_fingers_scroll_one_way_at_a_time() {
    for model in MODELS {
        let mut pad = MagicTrackpad::new();
        let three = |x: i16, y: i16| [(1, x - 400, y, true), (2, x, y, true), (3, x + 400, y, true)];
        feed(&mut pad, &report(model, false, &three(0, 0)), 0);
        // Up the pad (Y grows): the wheel towards the user, as the content follows the fingers; 160 doubled units a step.
        let mut steps = 0;
        for k in 1..=8 { for e in feed(&mut pad, &report(model, false, &three(0, 20 * k)), 11 * k as u64) { assert_eq!((e.0, e.1, e.2, e.4), (0, 0, 0, 0)); steps += e.3; } }
        assert_eq!(steps, 2);
        feed(&mut pad, &report(model, false, &[]), 100);
        // Leftwards: across, positive.
        feed(&mut pad, &report(model, false, &three(0, 0)), 200);
        let mut across = 0;
        for k in 1..=4 { for e in feed(&mut pad, &report(model, false, &three(-40 * k, 0)), 200 + 11 * k as u64) { assert_eq!(e.3, 0); across += e.4; } }
        assert_eq!(across, 2);
    }
}

#[test]
fn two_reports_in_one_are_both_taken() {
    let mut pad = MagicTrackpad::new();
    feed(&mut pad, &report(Model::First, false, &[(1, 0, 0, true)]), 0);
    let (a, b) = (report(Model::First, false, &[(1, 8, 0, true)]), report(Model::First, false, &[(1, 16, 0, true)]));
    let mut double = vec![MAGIC_TRACKPAD_DOUBLE, a.len() as u8];
    double.extend_from_slice(&a);
    double.extend_from_slice(&b);
    assert_eq!(feed(&mut pad, &double, 11), vec![(0, 2, 0, 0, 0), (0, 2, 0, 0, 0)]);
}

#[test]
fn the_trackpad_gone_lets_its_button_go() {
    let mut pad = MagicTrackpad::new();
    feed(&mut pad, &report(Model::Second, true, &[(1, 0, 0, true)]), 0);
    let mut out = Vec::new();
    pad.reset(&mut |e| out.push(pointer_fields(e)));
    assert_eq!(out, vec![(0, 0, 0, 0)]);
    out.clear();
    pad.reset(&mut |e| out.push(pointer_fields(e)));
    assert!(out.is_empty());
    // Forgotten: the next touch starts afresh, no movement from the old place.
    assert!(feed(&mut pad, &report(Model::Second, false, &[(1, 500, 500, true)]), 10).is_empty());
}

// The maintainer (2026-11-29, the Ryzen): a quick tap of one finger is a left click, as on macOS with "tap to click".
#[test]
fn a_quick_one_finger_tap_is_a_left_click() {
    for model in MODELS {
        let mut pad = MagicTrackpad::new();
        feed(&mut pad, &report(model, false, &[(1, 0, 0, true)]), 0);
        feed(&mut pad, &report(model, false, &[(1, 2, 1, true)]), 60);
        assert!(feed(&mut pad, &report(model, false, &[(1, 2, 1, false)]), 120).is_empty(), "the click waits for a touch that would make it a drag");
        let mut out = Vec::new();
        pad.tick(400, &mut |e| out.push(e));
        assert!(out.is_empty());
        pad.tick(430, &mut |e| { let (b, dx, dy, w) = pointer_fields(e); out.push(((b as usize) << 0) | ((dx == 0 && dy == 0 && w == 0) as usize) << 8); });
        assert_eq!(out, vec![POINTER_LEFT as usize | 1 << 8, 1 << 8]);
        // Held too long, or moved far: no click; a stroke only moves the pointer.
        feed(&mut pad, &report(model, false, &[(2, 0, 0, true)]), 1000);
        assert!(feed(&mut pad, &report(model, false, &[]), 1400).is_empty());
        feed(&mut pad, &report(model, false, &[(3, 0, 0, true)]), 2000);
        feed(&mut pad, &report(model, false, &[(3, 300, 0, true)]), 2050);
        assert!(feed(&mut pad, &report(model, false, &[]), 2100).iter().all(|e| e.0 == 0));
    }
}

// The maintainer (2026-11-29): a tap, then at once a touch that moves, drags with the left button held; no click comes
// before it, so a program does not take a double click.
#[test]
fn a_tap_then_a_moving_touch_drags_with_no_click_before_it() {
    for model in MODELS {
        let mut pad = MagicTrackpad::new();
        feed(&mut pad, &report(model, false, &[(1, 0, 0, true)]), 0);
        assert!(feed(&mut pad, &report(model, false, &[(1, 0, 0, false)]), 80).is_empty());
        // 150 ms later, a touch: the left button down at once, and it moves with it.
        assert_eq!(feed(&mut pad, &report(model, false, &[(2, 0, 0, true)]), 230), vec![(POINTER_LEFT, 0, 0, 0, 0)]);
        let moved = feed(&mut pad, &report(model, false, &[(2, 200, 0, true)]), 241);
        assert!(!moved.is_empty() && moved.iter().all(|e| e.0 == POINTER_LEFT && e.1 > 0), "{moved:?}");
        // The tap's click never comes, however long the time runs.
        let mut late = Vec::new();
        pad.tick(2000, &mut |e| late.push(e));
        assert!(late.iter().all(|&e| pointer_fields(e).0 == POINTER_LEFT), "no click: the button stays as the drag holds it");
    }
}
