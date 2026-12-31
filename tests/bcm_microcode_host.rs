// Host tests of the microcode's counters as bcm_wifi takes them (550-DRV-0182): the production logic on readings of the
// MacBook Pro's BCM4331.
#[path = "../bcm_wifi/src/microcode.rs"]
mod microcode;

use microcode::{Counters, Growth, PLACES, TAKE_MS};

// What the counters grew by in 10 s on that machine on 2026-12-31, in shared memory from 0xE0 on, as the bench driver
// logged it; the driver itself counted 89 beacons, 30 acknowledgements to it and 156 frames with a bad FCS meanwhile.
const TEN_SECONDS: [u16; 64] = [
    72, 0, 0, 30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 122, 9, 0, 156, 282, 6563, 1477, 30, 0, 30, 0, 0, 30, 85,
    33, 379, 96, 115, 117, 407, 0, 89, 0, 314, 12, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2907, 0, 0, 13,
];
fn read(memory: &[u16; 64]) -> [u16; PLACES.len()] { PLACES.map(|at| memory[(at as usize - 0xE0) / 2]) }

#[test]
fn each_counter_is_read_from_its_place() {
    let mut growth = Growth::from([0; PLACES.len()]);
    growth.take(read(&TEN_SECONDS));
    assert_eq!(growth.counters(), Counters { begun: 1477, false_ofdm: 6563, false_cck: 2907, bad_plcp_ofdm: 282, bad_plcp_cck: 13,
                                             beacons: 89, others_beacons: 314, no_answer: 12, acks: 30, overflows: 0 });
}

#[test]
fn what_was_counted_before_is_not_growth() {
    let start = [60_000u16; PLACES.len()];
    assert_eq!(Growth::from(start).counters(), Counters::default());
    let mut growth = Growth::from(start);
    growth.take(start);
    assert_eq!(growth.counters(), Counters::default());
}

// A counter that wraps between two readings, and one that wraps several times in a period.
#[test]
fn a_counter_that_wraps_goes_on() {
    let mut growth = Growth::from([65_530; PLACES.len()]);
    growth.take([4; PLACES.len()]);
    assert_eq!(growth.counters().false_ofdm, 10);
    let mut now = 4u16;
    for _ in 0..10 { now = now.wrapping_add(30_000); growth.take([now; PLACES.len()]); }
    assert_eq!(growth.counters().false_ofdm, 300_010);
}

// Taken every TAKE_MS, a counter does not wrap unseen even at ten times the false starts of that quiet channel.
#[test]
fn the_counters_are_taken_often_enough() { assert!(10 * 6563 * TAKE_MS / 10_000 < 65_536); }

// The places are within the counters' block, even, and no two the same.
#[test]
fn the_places_are_sound() {
    for (i, at) in PLACES.iter().enumerate() {
        assert!((0xE0..0x160).contains(at) && at % 2 == 0, "{at:#x}");
        assert!(!PLACES[..i].contains(at), "{at:#x} twice");
    }
}
