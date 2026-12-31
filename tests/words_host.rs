//! common/words.rs: the loader keeps each program's request word by name and size, reads one a turn, and forgets a
//! program that changed size or went (000-KRN-0433).
#[path = "../common/words.rs"] mod words;
use words::{Pace, Window, Word, Words};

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

#[test]
fn a_window_reads_the_file_once_for_what_it_holds() {
    let file: Vec<u8> = (0..2000u32).map(|i| (i % 251) as u8).collect();
    let (mut window, mut reads) = (Window::new(), Vec::new());
    let mut get = |at: usize, len: usize| {
        let mut out = vec![0xEE; len];
        let got = window.read(at, &mut out, |at, bytes| {
            reads.push((at, bytes.len()));
            let n = bytes.len().min(file.len().saturating_sub(at));
            if n > 0 { bytes[..n].copy_from_slice(&file[at..at + n]); }
            n
        });
        assert_eq!(out[..got], file[at.min(2000)..(at + got).min(2000)]);
        got
    };
    // A header, eight program headers, then a note far off in three reads of its fields.
    assert_eq!(get(0, 64), 64);
    for i in 0..8 { assert_eq!(get(64 + 56 * i, 56), 56); }
    assert_eq!((get(1200, 12), get(1212, 5), get(1220, 24)), (12, 5, 24));
    // Back before the window, past its end by one byte, at the end of the file and past it, and more than it holds.
    assert_eq!((get(1199, 4), get(1199 + 510, 3), get(1990, 24), get(3000, 8), get(100, 600)), (4, 3, 10, 0, 600));
    assert_eq!(get(usize::MAX - 3, 12), 0, "an offset an ELF makes up");
    assert_eq!(reads, [(0, 512), (1200, 512), (1199, 512), (1709, 512), (1990, 512), (3000, 512), (100, 600), (usize::MAX - 3, 512)]);
}

#[test]
fn a_window_keeps_nothing_of_a_read_that_failed() {
    let mut window = Window::new();
    let mut out = [0u8; 4];
    assert_eq!(window.read(0, &mut out, |_, _| 0), 0);
    assert_eq!(window.read(0, &mut out, |_, bytes| { bytes[..4].copy_from_slice(b"\x7fELF"); 4 }), 4);
    assert_eq!(&out, b"\x7fELF");
}

/// The loader's loop for `until` ms: a turn takes `turn` ms, a request 2; the client asks `pause(n)` ms after its n-th answer.
/// The turns' starts, the requests' times, and the longest one waited.
fn paced(until: usize, turn: impl Fn(usize) -> usize, pause: impl Fn(usize) -> usize) -> (Vec<usize>, Vec<usize>, usize) {
    let (mut now, mut pace, mut turns, mut asked) = (100, Pace::new(100), Vec::new(), Vec::new());
    let (mut n, mut next, mut longest) = (0, 100 + pause(0), 0);
    while now < until {
        let wait = pace.wait(now) as usize;
        if wait > 0 && next <= now + wait {
            now = now.max(next);
            longest = longest.max(now - next);
            asked.push(next);
            now += 2;
            (n, next) = (n + 1, now + pause(n + 1));
            pace.asked(now);
            continue;
        }
        now += wait;
        turns.push(now);
        let began = now;
        now += turn(turns.len());
        pace.turn(began, now);
    }
    (turns, asked, longest)
}

#[test]
fn a_client_that_asks_again_and_again_holds_no_reading_off() {
    // 000-KRN-0481: one turn of 300 ms, as a host's stall makes it, then a client that asks every 100 ms: the reading goes on.
    let (turns, _, longest) = paced(60_000, |n| if n == 3 { 300 } else { 20 }, |_| 100);
    assert!(turns.len() > 500 && longest <= 300, "{} turns, {longest} ms", turns.len());
    // One that leaves no pause at all: a turn a second, and no request waits for more than one.
    let (turns, _, longest) = paced(60_000, |_| 40, |_| 0);
    assert!((50..=60).contains(&turns.len()) && longest <= 40, "{} turns, {longest} ms", turns.len());
}

#[test]
fn a_launch_waits_for_one_turn_at_most() {
    // Twelve requests 5 ms apart, then ten seconds of nothing: no turn begins between two of them.
    let (turns, asked, _) = paced(100_000, |_| 30, |n| if n % 12 == 0 { 10_000 } else { 5 });
    let launches: Vec<&[usize]> = asked.chunks_exact(12).collect();
    assert!(launches.len() == 9 && turns.len() > 1000);
    for launch in launches { assert!(!turns.iter().any(|t| (launch[0]..launch[11]).contains(t)), "{launch:?}"); }
    // With no request the disk rests as long as it works.
    let (turns, ..) = paced(6_100, |_| 30, |_| usize::MAX / 2);
    assert!((100..=101).contains(&turns.len()), "{}", turns.len());
}
