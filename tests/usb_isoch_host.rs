//! Host tests of usb_host/src/isoch.rs (205-DRV-0167): an isochronous TRB's packets, a stream's TDs and its spill.
#[path = "../usb_host/src/isoch.rs"]
mod isoch;
use isoch::{last_burst, spill, tds, COVER};

const PAGE: usize = 4096;
// As usb_host asks: four pages as a rule, 32 TDs at most.
fn ring(size: usize, step: usize, room: usize) -> usize { tds(size, step, PAGE, 4, room, 32) }

#[test]
fn a_trb_names_the_packets_of_its_last_burst_less_one() {
    assert_eq!(last_burst(0x110, 1024, 3072), 2);
    assert_eq!(last_burst(0x100, 800, 2400), 2);
    assert_eq!(last_burst(0x100, 1024, 2048), 1);
    assert_eq!(last_burst(0x100, 1024, 1025), 1);
    assert_eq!(last_burst(0x100, 1024, 1024), 0);
    assert_eq!(last_burst(0x100, 512, 512), 0);
    assert_eq!(last_burst(0x120, 192, 0), 0); // an empty packet is a packet
    assert_eq!(last_burst(0x96, 1024, 3072), 0); // reserved before 1.0
    assert_eq!(last_burst(0x100, 0, 3072), 0);
}

#[test]
fn a_wide_streams_ring_lasts_twice_the_time_between_two_looks() {
    // A camera's three packets every microframe: four pages held four TDs, half a millisecond.
    assert_eq!(ring(4096, 1, 40), 32);
    assert_eq!(ring(4096, 1, 40), COVER);
    assert_eq!(ring(2048, 1, 40), 32);
    // Every other microframe: sixteen TDs last as long.
    assert_eq!(ring(4096, 2, 40), 16);
    // What the pool leaves, and never less than before.
    assert_eq!(ring(4096, 1, 20), 20);
    assert_eq!(ring(4096, 1, 0), 4);
}

#[test]
fn a_narrow_streams_ring_and_spill_are_as_they_were() {
    assert_eq!(ring(512, 1, 40), 32);
    assert_eq!(ring(256, 8, 40), 32);  // a speakerphone's packet a frame
    assert_eq!(ring(1024, 8, 40), 16); // the largest full-speed packet: 16 ms
    assert_eq!(spill(192, 8, 65536), 65536);
    assert_eq!(spill(1023, 8, 65536), 65536);
}

#[test]
fn a_wide_streams_spill_holds_twenty_milliseconds_of_full_packets() {
    assert_eq!(spill(3072, 1, 65536), 3074 * 160);
    assert_eq!(spill(3072, 2, 65536), 3074 * 80);
    assert_eq!(spill(3072, 8, 65536), 65536);
}
