// skeleton's parts that need no system (205-APP-0195): its argument, its lines and its ticks' times.
extern crate alloc;
#[path = "../skeleton/src/report.rs"]
mod report;

use report::*;

#[test]
fn the_seconds_and_their_bounds() {
    assert!(USAGE.starts_with("skeleton — ") && USAGE.contains("Usage: skeleton [--pass] [SECONDS]"), "{}", USAGE);
    assert_eq!(seconds(""), Ok(DEFAULT_SECONDS));
    assert_eq!(seconds("  "), Ok(DEFAULT_SECONDS));
    assert_eq!(seconds("1"), Ok(1));
    assert_eq!(seconds(" 3600 "), Ok(3600));
    for wrong in ["0", "3601", "-1", "x", "1 2", "1.5"] { assert!(seconds(wrong).is_err(), "{}", wrong); }
}

#[test]
fn passing_its_grants_on() {
    assert_eq!(mode(""), Ok((Mode::Alone, DEFAULT_SECONDS)));
    assert_eq!(mode(" 7 "), Ok((Mode::Alone, 7)));
    assert_eq!(mode("--pass"), Ok((Mode::Pass, DEFAULT_SECONDS)));
    assert_eq!(mode("--pass  30"), Ok((Mode::Pass, 30)));
    assert_eq!(mode("--passed 30"), Ok((Mode::Passed, 30)));
    assert_eq!(mode(&format!("{} 2", PASSED)), Ok((Mode::Passed, 2)));
    assert_eq!(mode("--passx"), Err("skeleton: the arguments are [--pass] [SECONDS]"));
    assert_eq!(mode("-1"), Err("skeleton: the arguments are [--pass] [SECONDS]"));
    for wrong in ["--pass 0", "--pass x", "--passed 3601", "3 --pass", "x"] { assert!(mode(wrong).is_err(), "{}", wrong); }
    assert_eq!(passed(&["SYSINFO", "CAMERA"], 23), "SKELETON: PASSED SYSINFO, CAMERA TO A SECOND PROGRAM, PID 23");
    assert_eq!(passed(&[], 9), "SKELETON: PASSED NOTHING (NONE LENT) TO A SECOND PROGRAM, PID 9");
    assert_eq!(camera(0), "SKELETON: CAMERA ANSWERED: 0 CAMERAS");
    assert_eq!(camera(1), "SKELETON: CAMERA ANSWERED: 1 CAMERA");
}

#[test]
fn the_clocks_lines() {
    assert_eq!(monotonic(1_234_567_890, 1, 2_000_000_000), "SKELETON: MONOTONIC CLOCK 1234 MS SINCE BOOT, RESOLUTION 1 NS, FROM THE TSC AT 2000000000 HZ");
    assert_eq!(monotonic(5_000_000, 10_000_000, 0), "SKELETON: MONOTONIC CLOCK 5 MS SINCE BOOT, RESOLUTION 10000000 NS, FROM THE TICK");
    assert_eq!(wall(Some(((2026, 12, 16), 4 * 3600 + 5 * 60 + 6)), 0), "SKELETON: WALL CLOCK 2026-12-16 04:05:06, ZONE UTC+00:00");
    assert_eq!(wall(Some(((2026, 1, 2), 86_399)), 180), "SKELETON: WALL CLOCK 2026-01-02 23:59:59, ZONE UTC+03:00");
    assert_eq!(wall(Some(((2026, 1, 2), 0)), -570), "SKELETON: WALL CLOCK 2026-01-02 00:00:00, ZONE UTC-09:30");
    assert_eq!(wall(None, 0), "SKELETON: NO WALL CLOCK (THE RTC SERVICE DID NOT ANSWER)");
}

#[test]
fn the_grants_lines() {
    assert_eq!(grant("NETWORK", true), "SKELETON: NETWORK LENT");
    assert_eq!(grant("CAMERA", false), "SKELETON: CAMERA NOT LENT (REFUSED, OR NO SUCH SERVICE)");
    assert_eq!(sysinfo(61_999, 7), "SKELETON: SYSINFO ANSWERED: UP 61 S, LOAD 0.07");
    assert_eq!(sysinfo(0, 250), "SKELETON: SYSINFO ANSWERED: UP 0 S, LOAD 2.50");
}

#[test]
fn the_ticks_keep_to_the_start() {
    let start = 7_000_000_123;
    assert_eq!(due(start, 1), 8_000_000_123);
    assert_eq!(due(start, 3600), start + 3_600_000_000_000);
    // A late tick does not move the next one: each is due a whole second after the start.
    assert_eq!(wait_ms(due(start, 1) - 1, due(start, 1)), Some(1));
    assert_eq!(wait_ms(due(start, 1) - 1_000_001, due(start, 1)), Some(2));
    assert_eq!(wait_ms(due(start, 1) - 1_000_000_000, due(start, 1)), Some(1000));
    assert_eq!(wait_ms(due(start, 1), due(start, 1)), None);
    assert_eq!(wait_ms(due(start, 2) + 5, due(start, 2)), None);
}
