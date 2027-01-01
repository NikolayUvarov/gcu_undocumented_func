//! Host tests of usb_host/src/isoch.rs (205-DRV-0167, 000-DRV-0190): an isochronous TRB's packets, a stream's TDs and its
//! spill; and of pool.rs, the pages they come from.
#[path = "../usb_host/src/isoch.rs"]
mod isoch;
#[path = "../usb_host/src/pool.rs"]
mod pool;
use isoch::{last_burst, spill, tds, COVER};
use pool::Pool;

const PAGE: usize = 4096;
// As usb_host asks for an IN stream: four pages and 32 TDs as a rule.
fn ring(size: usize, step: usize, room: usize) -> usize { tds(size, step, PAGE, 4, room, true) }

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
fn an_in_streams_ring_outlasts_a_time_slice() {
    // 16 ms where another service may hold the CPU for 10 and usb_host waits 2 between two looks (000-DRV-0190).
    assert_eq!(COVER / 8, 16);
    // A camera's three packets every microframe, one packet, and every other microframe.
    assert_eq!(ring(4096, 1, 170), COVER);
    assert_eq!(ring(2048, 1, 170), COVER);
    assert_eq!(ring(512, 1, 170), COVER);
    assert_eq!(ring(4096, 2, 170), 64);
    // What the pool leaves, and never less than four pages of them.
    assert_eq!(ring(4096, 1, 20), 20);
    assert_eq!(ring(4096, 1, 0), 4);
    assert_eq!(ring(512, 1, 0), 32);
}

#[test]
fn a_ring_a_frame_and_an_out_streams_are_as_they_were() {
    assert_eq!(ring(256, 8, 170), 32);  // a speakerphone's packet a frame: 32 ms
    assert_eq!(ring(1024, 8, 170), 16); // the largest full-speed packet: 16 ms
    // What waits on an OUT stream's ring is a player's delay.
    assert_eq!(tds(256, 8, PAGE, 4, 170, false), 32);
    assert_eq!(tds(1024, 8, PAGE, 4, 170, false), 16);
    assert_eq!(tds(1024, 1, PAGE, 4, 170, false), 32);
    assert_eq!(tds(4096, 1, PAGE, 4, 170, false), 32);
    assert_eq!(spill(192, 8, 65536), 65536);
    assert_eq!(spill(1023, 8, 65536), 65536);
}

#[test]
fn the_pool_gives_every_page_once_and_takes_it_back() {
    let mut pool = Pool::new(3, pool::MOST);
    assert_eq!(pool.count(), pool::MOST - 3);
    let mut seen = Vec::new();
    while let Some(page) = pool.take() { assert!(!seen.contains(&page)); seen.push(page); }
    assert_eq!((seen.first(), seen.last(), seen.len()), (Some(&3), Some(&(pool::MOST - 1)), pool::MOST - 3));
    assert_eq!(pool.count(), 0);
    for page in [64, 191, 5] { pool.give(page); }
    assert_eq!((pool.count(), pool.take(), pool.take(), pool.take(), pool.take()), (3, Some(5), Some(64), Some(191), None));
    pool.give(pool::MOST); // no such page
    assert_eq!(pool.count(), 0);
}

#[test]
fn a_wide_streams_spill_holds_twenty_milliseconds_of_full_packets() {
    assert_eq!(spill(3072, 1, 65536), 3074 * 160);
    assert_eq!(spill(3072, 2, 65536), 3074 * 80);
    assert_eq!(spill(3072, 8, 65536), 65536);
}
