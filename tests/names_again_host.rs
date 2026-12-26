//! A host name without an answer is asked for again (000-NET-0139): the stack's query each second, the policy broker's
//! lookup after pauses that double.
#[path = "../netpolicy/src/again.rs"]
#[allow(dead_code)]
mod again;
#[path = "../netstack/src/dns.rs"]
#[allow(dead_code)]
mod dns;
use again::{Again, LONGEST_MS, PENDING_MS};

#[test]
fn a_query_goes_again_each_second() {
    assert!(!dns::again(5000, 5000) && !dns::again(5000, 5999));
    assert!(dns::again(5000, 6000) && dns::again(5000, 60_000));
    assert!(!dns::again(5000, 4000), "a clock read behind the last send");
}

#[test]
fn a_name_that_waits_for_the_network_keeps_one_pace() {
    let mut now = 300;
    for _ in 0..10 {
        let again = Again::network(now);
        assert!(!again.due(now + PENDING_MS - 1) && again.due(now + PENDING_MS));
        now += PENDING_MS;
    }
}

#[test]
fn a_silent_name_server_is_asked_ever_more_seldom() {
    let (mut again, mut now, mut pauses) = (None, 0, Vec::new());
    for _ in 0..9 {
        let next = Again::silent(again, now);
        assert!(!next.due(now));
        pauses.push(next.seconds());
        now += next.seconds() * 1000;
        assert!(next.due(now) && !next.due(now - 1));
        again = Some(next);
    }
    assert_eq!(pauses, [2, 4, 8, 16, 32, 64, 128, 256, 256]);
    assert_eq!(LONGEST_MS, 256_000);
}

#[test]
fn a_wait_for_the_network_starts_the_pauses_anew() {
    let long = (0..6).fold(None, |last, _| Some(Again::silent(last, 0)));
    assert_eq!(long.unwrap().seconds(), 64);
    // The network went and came back: its name server is asked at the first pace again.
    assert_eq!(Again::silent(Some(Again::network(0)), 0).seconds(), 2);
}
