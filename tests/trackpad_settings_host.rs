//! Host tests of the trackpad's settings (libmind/src/hid.rs, 700-BLT-0014): data/input/trackpad.conf's parser (every
//! key, its limits, bad lines, another version), the text a writer puts in the file, what a driver logs as the file
//! changes, and the gestures with settings other than the defaults. Evidence for this code only, not for a trackpad
//! (MC-12.1, MC-12.2).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/hid.rs"]
mod hid;
#[path = "../libmind/src/keys.rs"]
mod keys;

use abi::{pointer_across, pointer_fields, POINTER_LEFT, POINTER_RIGHT};
use hid::*;

type Skipped = Vec<(usize, String, Refusal)>;

fn parse(text: impl AsRef<[u8]>) -> (Result<GestureSettings, Refused>, Skipped) {
    let mut skipped = Vec::new();
    let result = GestureSettings::parse(text.as_ref(), |n, line, why| skipped.push((n, String::from_utf8_lossy(line).into_owned(), why)));
    (result, skipped)
}

fn with(pairs: &[(&str, &str)]) -> GestureSettings {
    let mut s = GestureSettings::DEFAULTS;
    for (key, value) in pairs { s.set(key, value).unwrap_or_else(|why| panic!("{} {}: {}", key, value, why)); }
    s
}

#[test]
fn the_keys_and_defaults_are_the_issues_table() {
    let table: Vec<(&str, (u16, u16), u16)> = KEYS.iter().map(|k| (k.name, k.range(), k.default)).collect();
    assert_eq!(table, vec![("tap-ms", (50, 1000), 250), ("tap-travel-mm", (5, 100), 20), ("double-tap-ms", (100, 1000), 300), ("tap-to-click", (0, 1), 1),
                           ("tap-drag", (0, 1), 1), ("scroll-fingers", (2, 3), 3), ("natural-scroll", (0, 1), 1), ("speed", (25, 400), 100)]);
    assert!(matches!(KEYS[1].kind, Kind::Tenths { .. }) && matches!(KEYS[3].kind, Kind::Switch) && matches!(KEYS[7].kind, Kind::Number { .. }));
    for (i, setting) in SETTINGS.iter().enumerate() { assert_eq!(*setting as usize, i); assert_eq!(Setting::named(KEYS[i].name.as_bytes()), Some(*setting)); }
    // A menu's steps land on the defaults from the least value.
    for key in KEYS { let (min, _) = key.range(); assert_eq!((key.default - min) % key.step, 0, "{}", key.name); }
    // The defaults are the gestures' limits of 700-BLT-0013's bench.
    let d = GestureSettings::default();
    assert_eq!((d.tap_ms(), d.tap_travel(), d.double_tap_ms(), d.tap_to_click(), d.tap_drag(), d.scroll_fingers(), d.natural_scroll(), d.speed()),
               (250, 200, 300, true, true, 3, true, 100));
    assert_eq!(d.text().as_str(), "trackpad-config 1\ntap-ms 250\ntap-travel-mm 2.0\ndouble-tap-ms 300\ntap-to-click on\ntap-drag on\nscroll-fingers 3\nnatural-scroll on\nspeed 100\n");
    assert_eq!(d.to_string(), "tap-ms 250, tap-travel-mm 2.0, double-tap-ms 300, tap-to-click on, tap-drag on, scroll-fingers 3, natural-scroll on, speed 100");
}

#[test]
fn every_key_takes_its_limits_and_refuses_past_them() {
    for (i, key) in KEYS.iter().enumerate() {
        let setting = SETTINGS[i];
        let (min, max) = key.range();
        for value in [min, max, key.default] {
            let line = format!("{} {}", key.name, key.shown(value));
            let (result, skipped) = parse(&format!("trackpad-config 1\n{}\n", line));
            assert!(skipped.is_empty(), "{}: {:?}", line, skipped);
            assert_eq!(result.unwrap().get(setting), value, "{}", line);
        }
        let below = match key.kind { Kind::Switch => "maybe".to_string(), _ => key.shown(min - 1).to_string() };
        let above = match key.kind { Kind::Switch => "2".to_string(), _ => key.shown(max + 1).to_string() };
        for value in [below, above] {
            let (result, skipped) = parse(&format!("trackpad-config 1\n{} {}\n", key.name, value));
            assert_eq!(result.unwrap(), GestureSettings::DEFAULTS);
            assert_eq!(skipped, vec![(2, format!("{} {}", key.name, value), Refusal::Value(setting))]);
        }
    }
}

#[test]
fn a_refusal_names_the_range() {
    let mut s = GestureSettings::DEFAULTS;
    let said = |r: Result<(), Refusal>| r.unwrap_err().to_string();
    assert_eq!(said(s.set("tap-ms", "20")), "tap-ms takes 50 to 1000");
    assert_eq!(said(s.set("tap-travel-mm", "11")), "tap-travel-mm takes 0.5 to 10.0, one decimal");
    assert_eq!(said(s.set("double-tap-ms", "x")), "double-tap-ms takes 100 to 1000");
    assert_eq!(said(s.set("tap-to-click", "yes")), "tap-to-click takes on or off");
    assert_eq!(said(s.set("scroll-fingers", "4")), "scroll-fingers takes 2 to 3");
    assert_eq!(said(s.set("speed", "401")), "speed takes 25 to 400");
    assert_eq!(said(s.set("tap-size", "1")), "no such key");
    assert_eq!(said(s.set_value(Setting::Speed, 24)), "speed takes 25 to 400");
    assert_eq!(s, GestureSettings::DEFAULTS, "a refused value changes nothing");
    assert_eq!(s.set("TAP-MS", "300"), Ok(()));
    assert_eq!(s.set("natural-scroll", "OFF"), Ok(()));
    assert_eq!((s.get(Setting::TapMs), s.natural_scroll()), (300, false));
    assert_eq!(Refusal::NotKeyAndValue.to_string(), "a setting is a key and its value");
}

#[test]
fn tenths_take_one_decimal_or_none() {
    let key = Setting::TapTravelMm.key();
    for (text, value) in [("2", 20), ("2.0", 20), ("0.5", 5), ("10", 100), ("10.0", 100), ("9.9", 99), ("002.5", 25)] { assert_eq!(key.read(text.as_bytes()), Some(value), "{}", text); }
    for text in [".5", "2.", "2.05", "-1", "+1", "1e1", "0.4", "10.1", "0", "", "2,0", "1.2.3", "２", " 2"] { assert_eq!(key.read(text.as_bytes()), None, "{:?}", text); }
    // Nine digits times ten wrap a u32: 429496731 would be 1.4 mm unchecked.
    for text in ["429496731", "429496731.0", "999999999.9", "4294967296"] { assert_eq!(key.read(text.as_bytes()), None, "{:?}", text); }
    let ms = Setting::TapMs.key();
    for text in ["300.0", "3e2", "-300", "99999999999", "0x12C"] { assert_eq!(ms.read(text.as_bytes()), None, "{}", text); }
    assert_eq!(ms.read(b"0300"), Some(300));
}

#[test]
fn bad_lines_are_passed_over_with_their_numbers() {
    let file = b"# the trackpad\n\ntrackpad-config 1\r\ntap-ms 300 # mine\r\ntap-size 4\ndouble-tap-ms\nspeed 150 fast\n\xff\xfe\n\
                 scroll-fingers 2\n   # nothing\ntap-travel-mm 0.1\ntap-drag off\n";
    let (result, skipped) = parse(file);
    let settings = result.unwrap();
    assert_eq!(settings, with(&[("tap-ms", "300"), ("scroll-fingers", "2"), ("tap-drag", "off")]));
    let lines: Vec<(usize, Refusal)> = skipped.iter().map(|(n, _, why)| (*n, *why)).collect();
    assert_eq!(lines, vec![(5, Refusal::NoSuchKey), (6, Refusal::NotKeyAndValue), (7, Refusal::NotKeyAndValue), (8, Refusal::NotKeyAndValue),
                           (11, Refusal::Value(Setting::TapTravelMm))]);
    assert_eq!(skipped[0].1, "tap-size 4");
    // A later line of a key wins.
    assert_eq!(parse("trackpad-config 1\nspeed 50\nspeed 200\n").0.unwrap().speed(), 200);
}

#[test]
fn another_version_or_no_format_line_is_refused() {
    assert_eq!(parse("trackpad-config 2\ntap-ms 300\n").0, Err(Refused::Version(2)));
    assert_eq!(parse("trackpad-config 0\n").0, Err(Refused::Version(0)));
    assert_eq!(parse("trackpad-config\n").0, Err(Refused::NotTheFormat));
    assert_eq!(parse("trackpad-config one\n").0, Err(Refused::NotTheFormat));
    assert_eq!(parse("trackpad-config 1 2\n").0, Err(Refused::NotTheFormat));
    assert_eq!(parse("tap-ms 300\ntrackpad-config 1\n").0, Err(Refused::NotTheFormat));
    assert_eq!(parse("").0, Err(Refused::Empty));
    assert_eq!(parse("# only a comment\n\n  \r\n").0, Err(Refused::Empty));
    assert_eq!(parse("# comments first\n\n Trackpad-Config 1 # the format\n").0, Ok(GestureSettings::DEFAULTS));
    assert_eq!(parse("trackpad-config 1").0, Ok(GestureSettings::DEFAULTS)); // no line end
    assert_eq!(Refused::Version(2).to_string(), "it is version 2, and only version 1 is read");
    assert_eq!(Refused::NotTheFormat.to_string(), "its first line is not \"trackpad-config 1\"");
}

#[test]
fn the_text_reads_back_as_it_was() {
    let all = [GestureSettings::DEFAULTS,
               with(&[("tap-ms", "50"), ("tap-travel-mm", "0.5"), ("double-tap-ms", "1000"), ("tap-to-click", "off"), ("tap-drag", "off"),
                      ("scroll-fingers", "2"), ("natural-scroll", "off"), ("speed", "25")]),
               with(&[("tap-ms", "1000"), ("tap-travel-mm", "10.0"), ("double-tap-ms", "100"), ("speed", "400")]),
               with(&[("tap-travel-mm", "3.7"), ("speed", "125")])];
    for s in all {
        let text = s.text();
        let (back, skipped) = parse(text.as_str());
        assert_eq!((back, skipped.len()), (Ok(s), 0), "{}", text.as_str());
        assert_eq!(text.as_str().lines().count(), 1 + KEYS.len());
        let mut written = String::new();
        s.write_text(&mut written).unwrap();
        assert_eq!(written, text.as_str());
    }
}

// What a driver's SettingsFile says for a look, as its log's lines, and what it gives the gestures.
fn look(file: &mut SettingsFile, look: Look) -> (Vec<String>, Option<GestureSettings>) {
    let mut said = Vec::new();
    let changed = file.seen(look, &mut |s| said.push(s.to_string()));
    (said, changed)
}
fn text(text: &str) -> Look<'_> { Look::Text { text: text.as_bytes(), cut: false } }

#[test]
fn a_driver_says_each_change_once() {
    let mut file = SettingsFile::new();
    let defaults = "TRACKPAD SETTINGS: tap-ms 250, tap-travel-mm 2.0, double-tap-ms 300, tap-to-click on, tap-drag on, scroll-fingers 3, natural-scroll on, speed 100";
    // No file at start: the defaults, said once.
    assert_eq!(look(&mut file, Look::Missing), (vec!["NO data/input/trackpad.conf: THE DEFAULTS".to_string(), defaults.to_string()], Some(GestureSettings::DEFAULTS)));
    assert_eq!(look(&mut file, Look::Missing), (vec![], None));
    // The shell writes it: read, its bad line named, the settings in force.
    let v1 = "trackpad-config 1\ntap-ms 300\nspeed 9000\n";
    let s1 = with(&[("tap-ms", "300")]);
    assert_eq!(look(&mut file, text(v1)), (vec!["data/input/trackpad.conf READ, 1 LINE NOT READ".to_string(),
                                               "data/input/trackpad.conf LINE 3 NOT READ: speed takes 25 to 400: \"speed 9000\"".to_string(),
                                               format!("TRACKPAD SETTINGS: {}", s1)], Some(s1)));
    assert_eq!(file.settings(), s1);
    // Looked at again unchanged: nothing; nor when only its last line end came later (the shell's write is two).
    assert_eq!(look(&mut file, text(v1)), (vec![], None));
    assert_eq!(look(&mut file, text(v1.trim_end())), (vec![], None));
    assert_eq!(look(&mut file, text(v1)), (vec![], None));
    // A read that fails keeps what is in force, said once; the same text after it says nothing.
    assert_eq!(look(&mut file, Look::Failed), (vec!["data/input/trackpad.conf NOT READ: THE FILE SERVICE DID NOT ANSWER; THE SETTINGS IN FORCE KEPT".to_string()], None));
    assert_eq!(look(&mut file, Look::Failed), (vec![], None));
    assert_eq!(look(&mut file, text(v1)), (vec![], None));
    assert_eq!(file.settings(), s1);
    // Rewritten with the same settings: read, nothing new in force.
    assert_eq!(look(&mut file, text("trackpad-config 1\n# mine\ntap-ms 300\n")), (vec!["data/input/trackpad.conf READ".to_string()], None));
    // Another version: refused, the defaults.
    assert_eq!(look(&mut file, text("trackpad-config 2\ntap-ms 300\n")),
               (vec!["data/input/trackpad.conf REFUSED: it is version 2, and only version 1 is read; THE DEFAULTS".to_string(), defaults.to_string()], Some(GestureSettings::DEFAULTS)));
    // A change applies at once, again and again.
    let s2 = with(&[("double-tap-ms", "500"), ("tap-to-click", "off")]);
    assert_eq!(look(&mut file, text("trackpad-config 1\ndouble-tap-ms 500\ntap-to-click off\n")).1, Some(s2));
    // Removed: the defaults; no scope: said once, the defaults kept.
    assert_eq!(look(&mut file, Look::Missing), (vec!["NO data/input/trackpad.conf: THE DEFAULTS".to_string(), defaults.to_string()], Some(GestureSettings::DEFAULTS)));
    assert_eq!(look(&mut file, Look::NoScope), (vec!["data/input/trackpad.conf NOT READ: NO SCOPE OF data/input/; THE DEFAULTS".to_string()], None));
    assert_eq!(look(&mut file, Look::NoScope), (vec![], None));
    // The same text as before the removal is read again: the file came back.
    assert_eq!(look(&mut file, text(v1)).1, Some(s1));
}

#[test]
fn the_first_look_says_the_settings_in_force_whatever_it_finds() {
    for first in [Look::NoScope, Look::Failed, text("trackpad-config 1\n")] {
        let (said, changed) = look(&mut SettingsFile::new(), first);
        assert_eq!(changed, Some(GestureSettings::DEFAULTS));
        assert!(said.last().unwrap().starts_with("TRACKPAD SETTINGS: tap-ms 250,"), "{:?}", said);
    }
}

#[test]
fn a_cut_file_passes_over_its_last_line_and_many_bad_lines_are_counted() {
    let mut file = SettingsFile::new();
    let (said, changed) = look(&mut file, Look::Text { text: b"trackpad-config 1\ntap-ms 300\nspeed 2", cut: true });
    assert_eq!(changed, Some(with(&[("tap-ms", "300")])));
    assert_eq!(said[..2], ["data/input/trackpad.conf READ".to_string(), "data/input/trackpad.conf: ONLY ITS FIRST 36 BYTES READ, A LINE CUT THERE PASSED OVER".to_string()]);
    let mut many = String::from("trackpad-config 1\n");
    for i in 0..12 { many += &format!("bad {}\x07 {}\n", i, "x".repeat(60)); }
    let (said, _) = look(&mut SettingsFile::new(), text(&many));
    assert_eq!(said[0], "data/input/trackpad.conf READ, 12 LINES NOT READ");
    assert_eq!(said.iter().filter(|s| s.contains(" NOT READ: ")).count(), LINES_NAMED);
    assert_eq!(said[1], format!("data/input/trackpad.conf LINE 2 NOT READ: a setting is a key and its value: \"bad 0? {}...\"", "x".repeat(41)));
    assert_eq!(said[1 + LINES_NAMED], "data/input/trackpad.conf: 4 MORE LINES NOT READ");
}

// The gestures fed fingers (ID, X, Y) at `now`, their pointer events as (buttons, dx, dy, wheel, across).
type Event = (u8, i32, i32, i32, i32);
fn frame(g: &mut Gestures, fingers: &[(u8, i32, i32)], pressed: bool, now: u64) -> Vec<Event> {
    let fingers: Vec<Finger> = fingers.iter().map(|&(id, x, y)| Finger { id, x, y, touching: true }).collect();
    let mut out = Vec::new();
    g.feed(&fingers, pressed, now, &mut |e| { let (b, dx, dy, w) = pointer_fields(e); out.push((b, dx, dy, w, pointer_across(e))); });
    out
}
fn tick(g: &mut Gestures, now: u64) -> Vec<Event> {
    let mut out = Vec::new();
    g.tick(now, &mut |e| { let (b, dx, dy, w) = pointer_fields(e); out.push((b, dx, dy, w, pointer_across(e))); });
    out
}
fn gestures(settings: GestureSettings) -> Gestures { let mut g = Gestures::new(); g.configure(settings); g }
// A tap of `n` fingers at `at`, lifted 60 ms later.
fn tap(g: &mut Gestures, n: u8, at: u64) -> Vec<Event> {
    let fingers: Vec<(u8, i32, i32)> = (0..n).map(|i| (i, 900 * i as i32, 0)).collect();
    let mut out = frame(g, &fingers, false, at);
    out.extend(frame(g, &[], false, at + 60));
    out
}
const CLICK: [Event; 2] = [(POINTER_LEFT, 0, 0, 0, 0), (0, 0, 0, 0, 0)];
const RIGHT_CLICK: [Event; 2] = [(POINTER_RIGHT, 0, 0, 0, 0), (0, 0, 0, 0, 0)];

#[test]
fn a_longer_double_tap_makes_a_later_touch_a_drag() {
    // By default a touch 400 ms after a tap is no drag: the click went out at 360 + 1.
    let mut g = Gestures::new();
    assert!(tap(&mut g, 1, 0).is_empty());
    assert_eq!(tick(&mut g, 361), CLICK);
    frame(&mut g, &[(0, 0, 0)], false, 460);
    assert!(frame(&mut g, &[(0, 80, 0)], false, 468).iter().all(|e| e.0 == 0));
    // With double-tap-ms 500 the click waits, and the same touch drags with the left button and no click before it.
    let mut g = gestures(with(&[("double-tap-ms", "500")]));
    assert!(tap(&mut g, 1, 0).is_empty());
    assert!(tick(&mut g, 361).is_empty());
    assert_eq!(frame(&mut g, &[(0, 0, 0)], false, 460), vec![(POINTER_LEFT, 0, 0, 0, 0)]);
    assert!(frame(&mut g, &[(0, 80, 0)], false, 468).iter().all(|e| e.0 == POINTER_LEFT && e.1 > 0));
    assert!(tick(&mut g, 2000).is_empty(), "no click after the drag");
    // And alone, the click goes out once 500 ms passed.
    let mut g = gestures(with(&[("double-tap-ms", "500")]));
    tap(&mut g, 1, 0);
    assert!(tick(&mut g, 560).is_empty());
    assert_eq!(tick(&mut g, 561), CLICK);
}

#[test]
fn tap_to_click_off_clicks_nothing() {
    let mut g = gestures(with(&[("tap-to-click", "off")]));
    assert!(tap(&mut g, 1, 0).is_empty());
    assert!(tick(&mut g, 2000).is_empty());
    assert!(tap(&mut g, 2, 3000).is_empty());
    assert!(tick(&mut g, 5000).is_empty());
    // No drag lock either: a touch soon after a tap moves with no button.
    tap(&mut g, 1, 6000);
    frame(&mut g, &[(0, 0, 0)], false, 6100);
    assert!(frame(&mut g, &[(0, 80, 0)], false, 6108).iter().all(|e| e.0 == 0));
    frame(&mut g, &[], false, 6200);
    // Pressing the pad still clicks, left with one finger and right with two.
    frame(&mut g, &[(0, 0, 0)], false, 7000);
    assert_eq!(frame(&mut g, &[(0, 0, 0)], true, 7008), vec![(POINTER_LEFT, 0, 0, 0, 0)]);
    assert_eq!(frame(&mut g, &[(0, 0, 0)], false, 7016), vec![(0, 0, 0, 0, 0)]);
    frame(&mut g, &[], false, 7024);
    frame(&mut g, &[(0, 0, 0), (1, 900, 0)], false, 8000);
    assert_eq!(frame(&mut g, &[(0, 0, 0), (1, 900, 0)], true, 8008), vec![(POINTER_RIGHT, 0, 0, 0, 0)]);
}

#[test]
fn tap_drag_off_clicks_at_once_and_never_locks() {
    let mut g = gestures(with(&[("tap-drag", "off")]));
    assert_eq!(tap(&mut g, 1, 0), CLICK);
    // A touch soon after it moves the pointer with no button, and is no tap.
    frame(&mut g, &[(0, 0, 0)], false, 100);
    assert!(frame(&mut g, &[(0, 300, 0)], false, 108).iter().all(|e| e.0 == 0 && e.1 > 0));
    assert!(frame(&mut g, &[], false, 200).is_empty());
    assert!(tick(&mut g, 2000).is_empty());
    assert_eq!(tap(&mut g, 2, 3000), RIGHT_CLICK);
}

#[test]
fn two_fingers_scroll_where_the_settings_say() {
    let two = |y: i32, x: i32| [(0, x, y), (1, x + 900, y)];
    // By default two fingers moving neither scroll nor move the pointer.
    let mut g = Gestures::new();
    frame(&mut g, &two(0, 0), false, 0);
    for k in 1..=8 { assert!(frame(&mut g, &two(40 * k, 0), false, 8 * k as u64).is_empty()); }
    // With scroll-fingers 2 they scroll, as three do.
    let mut g = gestures(with(&[("scroll-fingers", "2")]));
    frame(&mut g, &two(0, 0), false, 0);
    let mut wheel = 0;
    for k in 1..=8 { for e in frame(&mut g, &two(40 * k, 0), false, 8 * k as u64) { assert_eq!((e.0, e.1, e.2, e.4), (0, 0, 0, 0)); wheel += e.3; } }
    assert_eq!(wheel, 2);
    frame(&mut g, &[], false, 100);
    // A quick two-finger tap is still the right click.
    assert_eq!(tap(&mut g, 2, 1000), RIGHT_CLICK);
    // One finger presses the pad, another drags: the pointer moves with the left button, no scroll.
    frame(&mut g, &[(0, 0, 0)], false, 2000);
    assert_eq!(frame(&mut g, &[(0, 0, 0)], true, 2008), vec![(POINTER_LEFT, 0, 0, 0, 0)]);
    frame(&mut g, &[(0, 0, 0), (1, 900, 900)], true, 2016);
    let dragged = frame(&mut g, &[(0, 0, 0), (1, 1060, 900)], true, 2024);
    assert!(!dragged.is_empty() && dragged.iter().all(|e| e.0 == POINTER_LEFT && e.1 > 0 && e.3 == 0), "{:?}", dragged);
}

#[test]
fn natural_scroll_off_turns_the_wheel_around() {
    let three = |y: i32, x: i32| [(0, x, y), (1, x + 800, y), (2, x + 1600, y)];
    for (natural, sign) in [("on", 1), ("off", -1)] {
        let mut g = gestures(with(&[("natural-scroll", natural)]));
        frame(&mut g, &three(1000, 0), false, 0);
        let mut wheel = 0;
        for k in 1..=8 { for e in frame(&mut g, &three(1000 + 40 * k, 0), false, 8 * k as u64) { wheel += e.3; } }
        assert_eq!(wheel, 2 * sign, "natural-scroll {}", natural);
        frame(&mut g, &[], false, 100);
        frame(&mut g, &three(0, 0), false, 200);
        let mut across = 0;
        for k in 1..=4 { for e in frame(&mut g, &three(0, -80 * k), false, 200 + 8 * k as u64) { across += e.4; } }
        assert_eq!(across, 2 * sign, "natural-scroll {}", natural);
    }
}

#[test]
fn speed_scales_the_pointer() {
    for (speed, expected) in [("25", 25), ("50", 50), ("100", 100), ("125", 125), ("200", 200), ("400", 400)] {
        let mut g = gestures(with(&[("speed", speed)]));
        frame(&mut g, &[(0, 0, 0)], false, 0);
        // 40 steps of 20 units (slow: gain 1), 800 units: 100 pixels at 100 %.
        let (mut dx, mut dy) = (0, 0);
        for k in 1..=40 { for e in frame(&mut g, &[(0, 20 * k, -10 * k)], false, 8 * k as u64) { dx += e.1; dy += e.2; } }
        assert_eq!((dx, dy), (expected, expected / 2), "speed {}", speed);
    }
}

#[test]
fn a_taps_limits_follow_the_settings() {
    // A 200 ms touch is a tap by default, not with tap-ms 150.
    let touch = |g: &mut Gestures, ms: u64, travel: i32| { frame(g, &[(0, 0, 0)], false, 0); frame(g, &[(0, travel, 0)], false, ms / 2); frame(g, &[], false, ms); tick(g, ms + 2000) };
    assert_eq!(touch(&mut Gestures::new(), 200, 0), CLICK);
    assert!(touch(&mut gestures(with(&[("tap-ms", "150")])), 200, 0).is_empty());
    assert_eq!(touch(&mut gestures(with(&[("tap-ms", "600")])), 500, 0), CLICK);
    // A tap that moves 250 units (2.5 mm): no tap within 2.0 mm, a tap within 3.0.
    assert!(touch(&mut Gestures::new(), 100, 250).is_empty());
    assert_eq!(touch(&mut gestures(with(&[("tap-travel-mm", "3.0")])), 100, 250), CLICK);
    assert!(touch(&mut gestures(with(&[("tap-travel-mm", "0.5")])), 100, 60).is_empty());
}

#[test]
fn a_change_applies_to_the_next_touch_with_no_new_engine() {
    let mut g = Gestures::new();
    assert!(tap(&mut g, 1, 0).is_empty());
    assert_eq!(tick(&mut g, 400), CLICK);
    g.configure(with(&[("tap-drag", "off")]));
    assert_eq!(tap(&mut g, 1, 1000), CLICK);
    g.configure(with(&[("tap-to-click", "off")]));
    assert!(tap(&mut g, 1, 2000).is_empty() && tick(&mut g, 4000).is_empty());
    g.configure(GestureSettings::DEFAULTS);
    assert!(tap(&mut g, 1, 5000).is_empty());
    assert_eq!(tick(&mut g, 5400), CLICK);
    assert_eq!(g.settings(), GestureSettings::DEFAULTS);
    // The drag lock turned off between a tap and the touch after it: no lock, and the tap's click still goes out.
    assert!(tap(&mut g, 1, 6000).is_empty());
    g.configure(with(&[("tap-drag", "off")]));
    frame(&mut g, &[(0, 0, 0)], false, 6100);
    assert!(frame(&mut g, &[(0, 300, 0)], false, 6108).iter().all(|e| e.0 == 0));
    assert!(frame(&mut g, &[], false, 6200).is_empty());
    assert_eq!(tick(&mut g, 6400), CLICK);
}

#[test]
fn the_trackpads_take_the_settings_and_keep_them() {
    let s = with(&[("speed", "200"), ("tap-to-click", "off")]);
    let mut mac = Trackpad::new();
    mac.configure(s);
    assert_eq!(mac.settings(), s);
    let mut magic = MagicTrackpad::new();
    magic.configure(s);
    magic.reset(&mut |_| {});
    assert_eq!(magic.settings(), s, "a Magic Trackpad that went and came back keeps the user's settings");
}
