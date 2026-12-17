// panelgrid's command line and pictures (100005-APP-0213): ranges, sessions, repeated deliveries, bad lines, and the
// patterns at native pixels.
extern crate alloc;
#[path = "../panelgrid/src/commands.rs"]
mod commands;
#[path = "../panelgrid/src/pattern.rs"]
mod pattern;

use commands::*;

fn bench() -> Bench {
    Bench::new(vec![Screen { name: String::from("DSI-1"), width: 720, height: 1650, fits: true }, Screen { name: String::from("HDMI-1"), width: 1279, height: 799, fits: true }])
}

#[test]
fn the_commands_and_their_ranges() {
    assert_eq!(parse("show grid --step 8 --offset 4").unwrap().command, Command::Show(Pattern::Grid { step: 8, offset: 4 }));
    assert_eq!(parse("show grid --step 8").unwrap().command, Command::Show(Pattern::Grid { step: 8, offset: 0 }));
    assert_eq!(parse("show checks --pitch 12 --phase B").unwrap().command, Command::Show(Pattern::Checks { pitch: 12, phase: Phase::B }));
    assert_eq!(parse("play --interval-ms 8000 --passes 2").unwrap().command, Command::Play { interval_ms: 8000, passes: 2 });
    assert_eq!(parse("  status   --session 3 --seq 9 ").unwrap(), Line { command: Command::Status, session: Some(3), seq: Some(9) });
    for (line, why) in [
        ("show grid --step 1", "--step 1 is out of 2..128"),
        ("show grid --step 129", "--step 129 is out of 2..128"),
        ("show grid --step 8 --offset 8", "--offset 8 is out of 0..7"),
        ("show grid --step x", "--step is not a number: x"),
        ("show grid --step -4", "--step is not a number: -4"),
        ("show checks --pitch 0", "--pitch 0 is out of 1..64"),
        ("show checks --pitch 4 --phase C", "no phase C: A or B"),
        ("play --interval-ms 100", "--interval-ms 100 is out of 500..60000"),
        ("play --interval-ms 8000 --passes 0", "--passes 0 is out of 1..100"),
        ("play", "--interval-ms is missing"),
        ("show", "show what: frames, grid, light or checks"),
        ("show stripes", "no pattern stripes: frames, grid, light or checks"),
        ("show grid --step 8 --step 9", "--step given twice"),
        ("show frames --pitch 3", "show takes no --pitch"),
        ("hold now", "hold takes 0 words after it"),
        ("start", "start needs --screen NAME"),
        ("start --screen DSI-1;reboot", "no screen is named DSI-1;reboot"),
        ("start --screen", "--screen has no value"),
        ("status --session 0", "--session 0 is out of 1..4294967295"),
        ("reboot", "no command reboot: list, start, show, phase, hold, next, prev, play, status, stop"),
        ("", "an empty line"),
        ("status\u{7}", "only printable ASCII"),
    ] {
        assert_eq!(parse(line).err().as_deref(), Some(why), "{:?}", line);
    }
    let long = format!("status {}", " ".repeat(LINE_MAX));
    assert_eq!(parse(&long).err(), Some(format!("a line of {} bytes: at most {}", long.len(), LINE_MAX)));
    assert!(parse(&format!("status{}", " ".repeat(LINE_MAX - 6))).is_ok(), "LINE_MAX bytes are taken");
}

#[test]
fn a_session_its_stale_commands_and_a_repeated_delivery() {
    let mut b = bench();
    assert_eq!(b.answer("list"), "OK DSI-1 720x1650 HDMI-1 1279x799");
    assert_eq!(b.answer("status"), "REFUSED: no session: start --screen NAME first");
    assert_eq!(b.answer("start --screen DSI-2"), "REFUSED: no screen is named DSI-2");
    assert_eq!(b.answer("start --screen DSI-1 --session 4"), "REFUSED: start makes a session; --session 4 names one");
    assert_eq!(b.answer("start --screen DSI-1"), "OK SESSION 1 SCREEN DSI-1");
    assert_eq!(b.answer("start --screen HDMI-1"), "REFUSED: session 1 is running: stop it first");
    assert_eq!(b.answer("phase B"), "REFUSED: only checks have phases");
    assert_eq!(b.answer("show checks --pitch 12 --session 1 --seq 1"), "OK SESSION 1 FRAME 1 checks pitch 12 phase A");
    // The same delivery again: the same answer, nothing done twice.
    assert_eq!(b.answer("show checks --pitch 12 --session 1 --seq 1"), "OK SESSION 1 FRAME 1 checks pitch 12 phase A");
    assert_eq!(b.frame, 1);
    assert_eq!(b.answer("phase B --session 1 --seq 2"), "OK SESSION 1 FRAME 2 checks pitch 12 phase B");
    assert_eq!(b.answer("next --session 1 --seq 1"), "REFUSED: --seq 1 is older than 2");
    assert_eq!(b.answer("play --interval-ms 8000 --passes 2 --session 1 --seq 3"), "OK SESSION 1 FRAME 2 checks pitch 12 phase B PLAY 8000 ms x 2, 20 LEFT");
    assert_eq!(b.answer("hold"), "OK SESSION 1 FRAME 2 checks pitch 12 phase B");
    // A step back is a new frame: frame numbers name what was shown, once each.
    assert_eq!(b.answer("prev"), "OK SESSION 1 FRAME 3 checks pitch 12 phase A");
    assert_eq!(b.answer("stop --session 1"), "OK SESSION 1 STOPPED");
    // The old session's commands are stale; a new session starts its own deliveries.
    assert_eq!(b.answer("status --session 1"), "REFUSED: session 1 is not the one running (0)");
    assert_eq!(b.answer("start --screen HDMI-1"), "OK SESSION 2 SCREEN HDMI-1");
    assert_eq!(b.answer("next --session 1 --seq 4"), "REFUSED: session 1 is not the one running (2)");
    assert_eq!(b.answer("show grid --step 8 --offset 4 --session 2 --seq 1"), "OK SESSION 2 FRAME 1 grid step 8 offset 4");
    assert_eq!(b.answer("show grid --step 9 --offset 9 --session 2 --seq 2"), "REFUSED: --offset 9 is out of 0..8");
    assert_eq!(b.answer("status --session 2"), "OK SESSION 2 FRAME 1 grid step 8 offset 4");
}

#[test]
fn the_sequence_a_play_and_a_session_ended_from_outside() {
    let mut b = Bench::new(vec![Screen { name: String::from("DSI-1"), width: 720, height: 1650, fits: true }, Screen { name: String::from("HDMI-1"), width: 2560, height: 1440, fits: false }]);
    assert_eq!(b.answer("list"), "OK DSI-1 720x1650 HDMI-1 2560x1440 (too large)");
    assert_eq!(b.answer("start --screen HDMI-1"), "REFUSED: HDMI-1's raster 2560x1440 is larger than a pixel window (at most 1920 x 1200 in all)");
    assert_eq!(b.answer("start --screen DSI-1"), "OK SESSION 1 SCREEN DSI-1");
    assert_eq!(b.answer("show light"), "OK SESSION 1 FRAME 1 light");
    // next and prev step through the ten pages, round at either end; from a pattern not among them, to the first.
    assert_eq!(b.answer("next"), "OK SESSION 1 FRAME 2 checks pitch 24 phase A");
    assert_eq!(b.answer("show grid --step 5"), "OK SESSION 1 FRAME 3 grid step 5 offset 0");
    assert_eq!(b.answer("next"), "OK SESSION 1 FRAME 4 frames");
    assert_eq!(b.answer("prev"), "OK SESSION 1 FRAME 5 checks pitch 6 phase B");
    assert_eq!(b.answer("next"), "OK SESSION 1 FRAME 6 frames");
    // One pass of a play: each pattern once, then it holds the last.
    assert_eq!(b.answer("play --interval-ms 500"), "OK SESSION 1 FRAME 6 frames PLAY 500 ms x 1, 10 LEFT");
    let shown: Vec<String> = core::iter::from_fn(|| b.step()).collect();
    assert_eq!(shown.len(), 10);
    assert_eq!(shown[0], "SESSION 1 FRAME 7 grid step 16 offset 0 PLAY 500 ms x 1, 9 LEFT");
    assert_eq!(shown[9], "SESSION 1 FRAME 16 frames PLAY 500 ms x 1, 0 LEFT");
    assert_eq!(b.playing, None);
    assert_eq!(b.answer("status"), "OK SESSION 1 FRAME 16 frames");
    for (i, p) in SEQUENCE.iter().enumerate() { assert!(!SEQUENCE[i + 1..].contains(p), "{:?} twice", p); }
    // The grant ended: the session is over, and its commands are stale.
    assert_eq!(b.end("the manager ended the grant: the menu key"), "ENDED SESSION 1: the manager ended the grant: the menu key");
    assert_eq!(b.answer("next --session 1"), "REFUSED: session 1 is not the one running (0)");
    assert_eq!(b.answer("start --screen DSI-1"), "OK SESSION 2 SCREEN DSI-1");
}

// The rasters of 100005-APP-0213's criteria, and a tiny one.
const RASTERS: [(usize, usize); 5] = [(720, 1650), (1650, 720), (1280, 800), (1279, 799), (3, 3)];

#[test]
fn each_pattern_has_the_white_edge_and_nothing_outside_the_raster() {
    for &(w, h) in &RASTERS {
        for &p in SEQUENCE.iter().chain(&[Pattern::Grid { step: 5, offset: 3 }]) {
            for x in 0..w { assert_eq!(pattern::colour(p, w, h, x, 0), pattern::WHITE); assert_eq!(pattern::colour(p, w, h, x, h - 1), pattern::WHITE); }
            for y in 0..h { assert_eq!(pattern::colour(p, w, h, 0, y), pattern::WHITE); assert_eq!(pattern::colour(p, w, h, w - 1, y), pattern::WHITE); }
            assert_eq!(pattern::colour(p, w, h, w, 0), pattern::BLACK);
            assert_eq!(pattern::colour(p, w, h, 0, h), pattern::BLACK);
            // A row filled is the colours one by one: nothing is scaled.
            let mut row = vec![0u32; w];
            pattern::fill_row(p, w, h, h / 2, &mut row);
            assert!(row.iter().enumerate().all(|(x, &c)| c == pattern::colour(p, w, h, x, h / 2)));
        }
    }
}

#[test]
fn the_frames_the_grid_and_the_two_phases() {
    let (w, h) = (1279, 799);
    // The frames: a line at each inset, the field between.
    for &i in &pattern::INSETS[1..] { assert_ne!(pattern::colour(Pattern::Frames, w, h, i, h / 2), pattern::DARK, "inset {}", i); }
    for i in [1, 5, 13, 81, 200] { assert_eq!(pattern::colour(Pattern::Frames, w, h, i, h / 2), pattern::DARK, "between, {}", i); }
    // The grid: lines at the offset and every step from it, white near the edge, grey inside.
    let g = Pattern::Grid { step: 8, offset: 4 };
    assert_eq!(pattern::colour(g, w, h, 4, 301), pattern::WHITE);
    assert_eq!(pattern::colour(g, w, h, 5, 301), pattern::DARK);
    assert_eq!(pattern::colour(g, w, h, 301, 301), pattern::DARK);
    assert_eq!(pattern::colour(g, w, h, 301, 300), pattern::colour(g, w, h, 300, 301));
    assert_ne!(pattern::colour(g, w, h, 301, 300), pattern::WHITE);
    assert_ne!(pattern::colour(g, w, h, 301, 300), pattern::DARK);
    assert_eq!(pattern::colour(Pattern::Light, w, h, 600, 400), pattern::LIT);
    // The phases: every square lit in exactly one of the pair, in the same colour, at the same pixels.
    for pitch in [24, 12, 6, 1] {
        let (a, b) = (Pattern::Checks { pitch, phase: Phase::A }, Pattern::Checks { pitch, phase: Phase::B });
        for y in (1..h - 1).step_by(7) {
            for x in (1..w - 1).step_by(5) {
                let (ca, cb) = (pattern::colour(a, w, h, x, y), pattern::colour(b, w, h, x, y));
                assert!((ca == pattern::BLACK) != (cb == pattern::BLACK), "pitch {} at {},{}", pitch, x, y);
                assert!(pattern::RGB_CMY.contains(&(ca | cb)));
            }
        }
        // Within a square one colour; the next square across is the other phase's.
        assert_eq!(pattern::colour(a, w, h, pitch as usize * 2, pitch as usize * 2), pattern::colour(a, w, h, pitch as usize * 3 - 1, pitch as usize * 3 - 1));
        assert_eq!(pattern::colour(a, w, h, pitch as usize * 3, pitch as usize * 2), pattern::BLACK);
    }
}

#[test]
fn the_label_is_centred_and_left_out_on_a_small_raster() {
    let lines = ["DSI-1 720x1650 GENERATION 3", "frames", "SESSION 1 FRAME 1"];
    let at: Vec<(usize, usize)> = pattern::label_at(720, 1650, &lines).collect();
    assert_eq!(at, [((720 - 27 * 8) / 2, 825 - 33), ((720 - 6 * 8) / 2, 825 - 11), ((720 - 17 * 8) / 2, 825 + 11)]);
    assert_eq!(pattern::label_at(319, 1650, &lines).count(), 0);
    assert_eq!(pattern::label_at(720, 300, &lines).count(), 0);
}
