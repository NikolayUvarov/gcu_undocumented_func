//! Host tests of what the stack says of TCP segments it handed to a card again (000-NET-0140).
#[path = "../netstack/src/repeats.rs"]
mod repeats;
use repeats::{Repeats, Segment, Sent, TIMES};

const NONE: Repeats = Repeats { again: 0, times: [0; TIMES], kept: 0 };
fn data(sequence: u32, data: u32) -> Segment { Segment { sequence, data, syn: false, fin: false } }
fn syn(sequence: u32) -> Segment { Segment { sequence, data: 0, syn: true, fin: false } }

#[test]
fn a_segment_sent_again_is_told_with_its_times_and_waits() {
    let sent = Sent::NEW;
    assert_eq!(sent.note(syn(1000), 100), None);
    assert_eq!(sent.note(data(1001, 500), 110), None);
    assert_eq!(sent.note(data(1501, 200), 111), None);
    assert_eq!(sent.read(), NONE);
    // The library starts again from the last acknowledged byte: two segments a time, after 1, 2 and 4 s.
    for (at, waited) in [(1111, 1000), (3111, 2000), (7111, 4000)] {
        assert_eq!(sent.note(data(1001, 500), at), Some(waited));
        assert_eq!(sent.note(data(1501, 200), at), Some(0));
    }
    let read = sent.read();
    assert_eq!((read.again, read.kept, read.times[..3].to_vec()), (6, 3, vec![1111, 3111, 7111]));
    assert_eq!(read.to_string(), "6 SENT AGAIN, AT UPTIME 1.111, 3.111, 7.111 S");
    sent.clear();
    assert_eq!(sent.read().to_string(), "NONE SENT AGAIN");
    assert_eq!(sent.note(data(1701, 10), 7200), None, "new bytes after the acknowledgement");
}

#[test]
fn what_is_no_repeat() {
    let sent = Sent::NEW;
    sent.note(syn(5), 0);
    assert_eq!(sent.note(data(6, 0), 1), None, "an acknowledgement alone");
    assert_eq!(sent.note(data(6, 0), 2), None);
    assert_eq!(sent.note(data(6, 100), 3), None);
    assert_eq!(sent.note(Segment { sequence: 106, data: 0, syn: false, fin: true }, 4), None, "the end of the stream");
    assert_eq!(sent.note(syn(900_000), 5), None, "another connection on the same ports");
    assert_eq!(sent.note(data(900_001, 1), 6), None);
    assert_eq!(sent.read(), NONE);
}

#[test]
fn a_syn_and_an_end_sent_again_are_repeats() {
    let sent = Sent::NEW;
    sent.note(syn(5), 0);
    assert_eq!(sent.note(syn(5), 1000), Some(1000));
    sent.note(data(6, 10), 1100);
    let end = Segment { sequence: 16, data: 0, syn: false, fin: true };
    assert_eq!(sent.note(end, 1200), None);
    assert_eq!(sent.note(end, 2200), Some(1000));
    assert_eq!(sent.read().again, 2);
}

#[test]
fn part_of_a_segment_and_the_number_that_wraps() {
    let sent = Sent::NEW;
    let start = u32::MAX - 100;
    sent.note(syn(start), 0);
    assert_eq!(sent.note(data(start.wrapping_add(1), 300), 1), None, "over the end of the numbers");
    assert_eq!(sent.note(data(start.wrapping_add(301), 300), 2), None);
    assert_eq!(sent.note(data(start.wrapping_add(1), 1000), 1002), Some(1000), "old bytes with new ones behind them");
    assert_eq!(sent.note(data(start.wrapping_add(1001), 5), 1003), None, "and the new ones count as sent");
    assert_eq!(sent.note(data(start.wrapping_add(601), 5), 1004), Some(1));
}

#[test]
fn only_the_first_repeats_keep_their_time_and_a_place_is_used_anew() {
    let sent = Sent::NEW;
    sent.note(syn(1), 0);
    sent.note(data(2, 10), 1);
    for k in 0..20u64 { assert!(sent.note(data(2, 10), 1000 * (k + 1)).is_some()); }
    let read = sent.read();
    assert_eq!((read.again, read.kept, read.times[TIMES - 1]), (20, TIMES, 6000));
    sent.reset();
    assert_eq!(sent.note(data(2, 10), 50_000), None, "another connection in this place");
    assert_eq!(sent.read(), NONE);
}
