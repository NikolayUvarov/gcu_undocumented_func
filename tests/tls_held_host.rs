//! Host tests of what a TLS session holds until TCP takes it (000-NET-0142).
extern crate alloc;
#[path = "../tls/src/held.rs"]
mod held;
use held::{Held, ROOM};

#[test]
fn what_tcp_does_not_take_stays_in_order() {
    let (mut held, mut out) = (Held::new(), Vec::new());
    let sent: Vec<u8> = (0..10_000u32).map(|n| (n * 7 >> 3) as u8).collect();
    let mut at = 0;
    // TCP takes 0 to 700 bytes a time, one piece an attempt; a record goes in whenever there is room.
    for turn in 0.. {
        if at < sent.len() && held.room() { let end = sent.len().min(at + 4118); held.put(&sent[at..end]); at = end; }
        let mut takes = [turn * 131 % 701, 0].into_iter();
        let empty = held.give(4096, |piece| { let n = takes.next().unwrap().min(piece.len()); out.extend_from_slice(&piece[..n]); Ok::<_, ()>(n) }).unwrap();
        assert_eq!(held.len(), at - out.len());
        assert_eq!(empty, held.len() == 0);
        if empty && at == sent.len() { break; }
    }
    assert_eq!(out, sent);
}

#[test]
fn room_ends_after_one_record_above_the_bound() {
    let mut held = Held::new();
    let (mut taken, record) = (0, [0u8; 4096 + 22]);
    while held.room() { held.put(&record); taken += 1; assert!(taken < 10); }
    assert_eq!(taken, 1);
    held = Held::new();
    held.put(&[0; ROOM]);
    assert!(held.room());
    held.put(&record);
    assert!(!held.room() && !held.crowded());
    while !held.crowded() { held.put(&record); }
    assert!(held.len() <= 4 * ROOM + record.len());
}

#[test]
fn pieces_are_bounded_and_an_error_loses_nothing() {
    let mut held = Held::new();
    held.put(&[1; 9000]);
    assert_eq!(held.give(4096, |piece| { assert!(piece.len() <= 4096); if piece.len() == 4096 { Ok(piece.len()) } else { Err("closed") } }), Err("closed"));
    assert_eq!(held.len(), 9000 - 8192);
    // More than it was given is not believed.
    assert_eq!(held.give(4096, |_| Ok::<_, ()>(usize::MAX)), Ok(true));
    assert_eq!(held.len(), 0);
    assert_eq!(held.give(4096, |_| -> Result<usize, ()> { panic!("nothing is held") }), Ok(true));
}
