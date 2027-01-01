//! Host tests of the kernel's queue of input events (kernel/src/input.rs): what a full one drops, and the room it tells
//! (000-KRN-0489), by which a sender of many events loses none.
#![allow(dead_code)]
#[path = "../kernel/src/input.rs"]
mod input;
use input::Events;

#[test]
fn a_full_queue_drops_the_oldest_and_says_that_it_would() {
    let mut queue = Events::<4>::new();
    assert_eq!(queue.room(), 4);
    for n in 1..=4 { queue.push(n); assert_eq!(queue.room(), 4 - n); }
    queue.push(5);
    assert_eq!((queue.room(), queue.pop(), queue.room()), (0, Some(2), 1));
}

#[test]
fn an_empty_event_takes_no_room() {
    let mut queue = Events::<4>::new();
    queue.push(0);
    assert_eq!((queue.room(), queue.is_empty()), (4, true));
}

#[test]
fn a_sender_that_waits_at_no_room_loses_nothing() {
    let (mut queue, mut read, mut next) = (Events::<4>::new(), Vec::new(), 1usize);
    while read.len() < 300 {
        while next <= 300 && queue.room() > 0 { queue.push(next); next += 1; }
        for _ in 0..1 + next % 3 { read.extend(queue.pop()); }
    }
    assert!(read.iter().copied().eq(1..=300));
}
