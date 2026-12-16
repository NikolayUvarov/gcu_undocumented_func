// panelgrid's command line (100005-APP-0213): ranges, sessions, repeated deliveries and bad lines.
extern crate alloc;
#[path = "../panelgrid/src/commands.rs"]
mod commands;

use commands::*;

fn bench() -> Bench {
    Bench::new(vec![Screen { name: String::from("DSI-1"), width: 720, height: 1650 }, Screen { name: String::from("HDMI-1"), width: 1279, height: 799 }])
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
        ("show", "show what: frames, grid or checks"),
        ("show stripes", "no pattern stripes: frames, grid or checks"),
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
    assert_eq!(b.answer("play --interval-ms 8000 --passes 2 --session 1 --seq 3"), "OK SESSION 1 FRAME 2 checks pitch 12 phase B PLAY 8000 ms x 2");
    assert_eq!(b.answer("hold"), "OK SESSION 1 FRAME 2 checks pitch 12 phase B");
    assert_eq!(b.answer("prev"), "OK SESSION 1 FRAME 1 checks pitch 12 phase B");
    assert_eq!(b.answer("stop --session 1"), "OK SESSION 1 STOPPED");
    // The old session's commands are stale; a new session starts its own deliveries.
    assert_eq!(b.answer("status --session 1"), "REFUSED: session 1 is not the one running (0)");
    assert_eq!(b.answer("start --screen HDMI-1"), "OK SESSION 2 SCREEN HDMI-1");
    assert_eq!(b.answer("next --session 1 --seq 4"), "REFUSED: session 1 is not the one running (2)");
    assert_eq!(b.answer("show grid --step 8 --offset 4 --session 2 --seq 1"), "OK SESSION 2 FRAME 1 grid step 8 offset 4");
    assert_eq!(b.answer("show grid --step 9 --offset 9 --session 2 --seq 2"), "REFUSED: --offset 9 is out of 0..8");
    assert_eq!(b.answer("status --session 2"), "OK SESSION 2 FRAME 1 grid step 8 offset 4");
}
