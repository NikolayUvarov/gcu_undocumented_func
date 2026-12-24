//! Host tests of the stack's count of what became of the frames it handed to a card (100005-NET-0132).
#[path = "../netstack/src/sends.rs"]
mod sends;
use sends::{Counts, Fate, Tally};

#[test]
fn each_way_to_lose_a_frame_is_counted_apart() {
    assert_eq!(Fate::of(Some(true), true), Fate::Taken);
    assert_eq!(Fate::of(Some(true), false), Fate::Taken, "a frame the driver took was taken, whatever the link read last");
    assert_eq!(Fate::of(Some(false), true), Fate::Refused);
    assert_eq!(Fate::of(None, true), Fate::Unanswered);
    assert_eq!(Fate::of(Some(false), false), Fate::LinkDown);
    assert_eq!(Fate::of(None, false), Fate::LinkDown);
}

#[test]
fn a_tally_between_two_moments() {
    let counts = Counts::NEW;
    counts.add(Fate::Taken);
    let earlier = counts.read();
    assert!(!earlier.since(earlier).any());
    for fate in [Fate::Taken, Fate::Taken, Fate::Refused, Fate::Unanswered, Fate::Unanswered, Fate::Unanswered, Fate::LinkDown] { counts.add(fate); }
    let since = counts.read().since(earlier);
    assert_eq!(since, Tally([2, 1, 3, 1]));
    assert_eq!(counts.taken(), 3);
    assert_eq!(since.to_string(), "2 FRAMES TAKEN, 1 REFUSED, 3 UNANSWERED, 1 WITH THE LINK DOWN");
    assert!(Tally([0, 0, 0, 1]).any());
}
