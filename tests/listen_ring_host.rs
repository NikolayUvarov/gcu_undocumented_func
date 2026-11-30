//! Host tests of `listen`'s words and its recording's arithmetic (listen/src/ring.rs, 551-APP-0161): a time as it is
//! written, the room a recording asks for, and a ring that keeps the last of what was written, in order.
extern crate alloc;
#[path = "../listen/src/ring.rs"]
mod ring;
use ring::{said, time, wanted, Ring, KEEP_MAX_S, KEEP_UNTIL_KEY_S, TIME_MAX_S};

#[test]
fn a_time_as_listen_takes_it() {
    assert_eq!((time("12"), time("90s"), time("5m"), time("1")), (Some(12), Some(90), Some(300), Some(1)));
    assert_eq!(time(&format!("{}", TIME_MAX_S)), Some(TIME_MAX_S), "a day");
    for bad in ["0", "0m", "", "s", "m", "-5", "5h", "1.5m", "1441m", "9999999", "5 m", "x"] { assert_eq!(time(bad), None, "{bad:?}"); }
    assert_eq!((said(12), said(300), said(330), said(3600)), ("12 S".into(), "5 MIN".into(), "5 MIN 30 S".into(), "60 MIN".into()));
}

#[test]
fn the_room_a_recording_asks_for() {
    let per_second = 48_000 * 2; // 48 kHz stereo
    assert_eq!(wanted(Some(3), per_second), 3 * per_second, "a short one whole");
    assert_eq!(wanted(Some(300), per_second), 300 * per_second, "five minutes whole: 57.6 MB");
    assert_eq!(wanted(Some(3600), per_second), KEEP_MAX_S * per_second, "an hour: its last ten minutes");
    assert_eq!(wanted(None, per_second), KEEP_UNTIL_KEY_S * per_second, "until a key: its last minute");
}

#[test]
fn a_ring_keeps_the_last_in_order() {
    // Room for 10 samples; 4 written, then 4 more, then 5: the last 10 of the 13 kept, oldest first.
    let mut buffer = vec![0i16; 10];
    let mut ring = Ring::new(10);
    ring.write(&mut buffer, &[1, 2, 3, 4]);
    assert_eq!((ring.kept(), ring.lost()), (4, false));
    assert_eq!(ring.in_order(&mut buffer.clone()), &[1, 2, 3, 4]);
    ring.write(&mut buffer, &[5, 6, 7, 8]);
    ring.write(&mut buffer, &[9, 10, 11, 12, 13]);
    assert_eq!((ring.kept(), ring.lost(), ring.written), (10, true, 13));
    assert_eq!(ring.in_order(&mut buffer), &[4, 5, 6, 7, 8, 9, 10, 11, 12, 13]);
    // A chunk longer than the ring: its end alone.
    let (mut buffer, mut ring) = (vec![0i16; 4], Ring::new(4));
    ring.write(&mut buffer, &[1, 2, 3, 4, 5, 6, 7]);
    assert_eq!((ring.in_order(&mut buffer), ring.written), (&[4i16, 5, 6, 7][..], 7));
    // Exactly full: nothing lost, in order as written.
    let (mut buffer, mut ring) = (vec![0i16; 4], Ring::new(4));
    ring.write(&mut buffer, &[1, 2]);
    ring.write(&mut buffer, &[3, 4]);
    assert_eq!((ring.lost(), ring.in_order(&mut buffer)), (false, &[1i16, 2, 3, 4][..]));
}
