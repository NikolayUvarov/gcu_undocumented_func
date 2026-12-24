//! common/words.rs: the loader keeps each program's request word by name and size, reads one a turn, and forgets a
//! program that changed size or went (000-KRN-0433).
#[path = "../common/words.rs"] mod words;
use words::{Word, Words};

/// One pass over a directory: what the list gives for each program.
fn pass<const N: usize>(words: &mut Words<N>, disk: &[(&str, u64)], whole: bool) -> Vec<Word> {
    words.begin();
    let got = disk.iter().map(|(name, size)| words.meet(name.as_bytes(), *size, Word::Unread)).collect();
    words.end(whole);
    got
}

/// The turns between requests: each reads one note, as `note` answers; returns the names in their order.
fn turns<const N: usize>(words: &mut Words<N>, note: impl Fn(&str) -> Word) -> Vec<String> {
    let mut read = Vec::new();
    while let Some((name, len, size)) = words.next() {
        let name = std::str::from_utf8(&name[..len]).unwrap().to_string();
        words.put(name.as_bytes(), size, note(&name));
        read.push(name);
        assert!(read.len() <= N, "a turn reads each program once");
    }
    read
}

#[test]
fn every_word_after_one_turn_each() {
    let mut words: Words<8> = Words::new();
    let disk = [("clock", 10), ("fm", 20), ("wm", 30)];
    assert!(!words.listed() && words.next().is_none());
    assert_eq!(pass(&mut words, &disk, true), [Word::Unread; 3]);
    assert!(words.listed());
    assert_eq!(turns(&mut words, |n| Word::Read(n.len() as u32)), ["clock", "fm", "wm"]);
    assert_eq!(pass(&mut words, &disk, true), [Word::Read(5), Word::Read(2), Word::Read(2)]);
    assert_eq!((words.next(), words.counts()), (None, (3, 0)));
}

#[test]
fn a_word_is_forgotten_when_its_program_changes_size_or_goes() {
    let mut words: Words<8> = Words::new();
    pass(&mut words, &[("clock", 10), ("fm", 20)], true);
    turns(&mut words, |_| Word::Read(1));
    // fm replaced by one of another size, clock gone.
    assert_eq!(pass(&mut words, &[("fm", 21)], true), [Word::Unread]);
    assert_eq!(turns(&mut words, |_| Word::Read(2)), ["fm"]);
    assert_eq!(pass(&mut words, &[("fm", 21), ("clock", 10)], true), [Word::Read(2), Word::Unread], "clock came back: read again");
}

#[test]
fn a_refused_note_is_known_and_read_once() {
    let mut words: Words<4> = Words::new();
    pass(&mut words, &[("old", 5)], true);
    assert_eq!(turns(&mut words, |_| Word::None), ["old"]);
    for _ in 0..3 {
        assert_eq!(pass(&mut words, &[("old", 5)], true), [Word::None]);
        assert!(words.next().is_none(), "the loader names the reason in its log once");
    }
    assert_eq!(words.counts(), (0, 1));
}

#[test]
fn what_the_pass_knows_needs_no_turn() {
    let mut words: Words<4> = Words::new();
    words.begin();
    assert_eq!(words.meet(b"vfs_server", 9, Word::None), Word::None);
    words.end(true);
    assert!(words.next().is_none());
}

#[test]
fn a_disk_that_does_not_answer_is_tried_once_a_pass() {
    let mut words: Words<4> = Words::new();
    let disk = [("clock", 10), ("fm", 20)];
    pass(&mut words, &disk, true);
    assert_eq!(turns(&mut words, |_| Word::Unread), ["clock", "fm"]);
    assert!(words.next().is_none());
    // A pass the disk cut short forgets nothing, and gives both another turn.
    assert_eq!(pass(&mut words, &disk[..1], false), [Word::Unread]);
    assert_eq!(turns(&mut words, |_| Word::Read(7)), ["clock", "fm"]);
}

#[test]
fn a_program_past_the_room_stays_unread() {
    let mut words: Words<2> = Words::new();
    let disk = [("a", 1), ("b", 1), ("c", 1)];
    pass(&mut words, &disk, true);
    assert_eq!(turns(&mut words, |_| Word::Read(3)), ["a", "b"]);
    assert_eq!(pass(&mut words, &disk, true), [Word::Read(3), Word::Read(3), Word::Unread]);
}

#[test]
fn a_name_of_sixteen_and_one_longer() {
    let mut words: Words<4> = Words::new();
    assert_eq!(pass(&mut words, &[("fixture-kernel-l", 1), ("fixture-kernel-lo", 1)], true), [Word::Unread; 2]);
    assert_eq!(turns(&mut words, |_| Word::Read(0)), ["fixture-kernel-l"]);
}
