//! Host tests of what the station tells the network stack of its link (000-NET-0134).
#[path = "../wlan/src/seen.rs"]
mod seen;
use seen::Seen;

fn look(seen: &mut Seen, joined: bool) -> bool {
    let mut told = false;
    seen.look(joined, |up| { told = up; Ok::<(), ()>(()) }).unwrap();
    told
}

#[test]
fn a_link_that_stays_is_told_up_at_each_look() {
    let mut seen = Seen::default();
    assert!(!look(&mut seen, false));
    for _ in 0..3 { seen.turn(true); assert!(look(&mut seen, true)); }
    seen.turn(false);
    assert!(!look(&mut seen, false));
    assert!(!look(&mut seen, false));
}

#[test]
fn a_link_that_fell_and_came_back_between_two_looks_is_told_down_once() {
    let mut seen = Seen::default();
    assert!(look(&mut seen, true));
    for joined in [true, false, false, true, true] { seen.turn(joined); }
    assert!(!look(&mut seen, true), "the fall is told though the station is joined again");
    assert!(look(&mut seen, true), "and then the new link");
    // Twice between two looks is one fall.
    for joined in [false, true, false, true] { seen.turn(joined); }
    assert_eq!([look(&mut seen, true), look(&mut seen, true)], [false, true]);
}

#[test]
fn a_fall_before_the_stack_heard_of_the_link_is_no_news() {
    let mut seen = Seen::default();
    for joined in [true, false, true] { seen.turn(joined); }
    assert!(look(&mut seen, true));
}

#[test]
fn an_answer_that_did_not_arrive_is_given_again() {
    let mut seen = Seen::default();
    assert!(look(&mut seen, true));
    for joined in [false, true] { seen.turn(joined); }
    assert_eq!(seen.look(true, |up| if up { Ok(()) } else { Err("the stack's call had ended") }), Err("the stack's call had ended"));
    assert_eq!([look(&mut seen, true), look(&mut seen, true)], [false, true]);
}
