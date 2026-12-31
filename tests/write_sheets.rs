//! Sheets of several sizes in one document (000-APP-0384), for tests/write_screen_host.rs: what the dialog of the paper is for, and
//! what becomes of a part when its text is changed. What any such document comes to in files is tested by the dice of tests/write_random.rs.
use super::*;
use crate::paper::Paper;
use crate::random::{any, rounds};
use crate::sheets::{papers, settled, For};

const SIDE: &str = "{paper=A4-landscape margins=20,20,20,25}";
fn small() -> Paper { Paper { wide: 1480, high: 2100, ..Paper::default() } }
/// The paragraphs that bring a paper, with its size.
fn parts(s: &Screen) -> Vec<(usize, String)> { papers(&s.editor.document).into_iter().map(|(nth, paper)| (nth, paper.size("x"))).collect() }
fn at(nth: usize, at: usize) -> Place { Place { paragraph: nth, at } }
/// The dialog of the paper: how often Right is pressed at its size, whether its side is another one, and at what it is for.
fn paper(s: &mut Screen, right: usize, side: bool, what: usize) {
    menu(s, "View", "The paper");
    for _ in 0..right { press(s, KEY_RIGHT); }
    press(s, KEY_DOWN);
    if side { typed(s, " "); }
    for _ in 0..3 { press(s, KEY_DOWN); }
    for _ in 0..what { press(s, KEY_RIGHT); }
    press(s, KEY_ENTER);
    assert!(s.dialog.is_none(), "{}", s.status());
}
/// All steps are taken back and done again.
fn back(s: &mut Screen, was: &str) {
    let now = text(s);
    while s.editor.undo(false) {}
    assert_eq!(text(s), was);
    while s.editor.undo(true) {}
    assert_eq!(text(s), now);
}

#[test]
fn a_part_gets_another_paper() {
    let was = "one\n\ntwo words\n\nthree\n";
    let mut s = open(was);
    assert!(!s.status().contains("PART="));
    // From the cursor on: in the middle of a paragraph this parts it.
    s.editor.go(at(1, 4), false);
    paper(&mut s, 0, true, 1);
    assert!(text(&s).ends_with("one\n\ntwo&#32;\n\n{paper=A4-landscape margins=20,20,20,25}\nwords\n\nthree\n"), "{}", text(&s));
    assert!(s.status().contains(" PART=2/2 PAPER=297x210 MARGINS=20,20,20,25 ") && s.status().ends_with("SAID=The paper from here on: A4 on its side, 297 × 210 mm, margins 20, 20, 20, 25 mm"), "{}", s.status());
    let rows = draw(&mut s, 100, 30).0.join("\n");
    assert!(rows.contains(" new page: A4 on its side, 297 × 210 mm"), "{rows}");
    s.editor.go(at(0, 0), false);
    assert!(s.status().contains(" PART=1/2 ") && !s.status().contains("PAPER="), "{}", s.status());
    back(&mut s, was);
    // The part the cursor is in, and all of the document.
    s.editor.go(at(3, 0), false);
    paper(&mut s, 1, false, 0);
    assert!(s.status().contains("SAID=The paper of this part: A5 on its side") && parts(&s) == [(0, "210x297".into()), (2, "210x148".into())], "{}", s.status());
    s.editor.go(at(0, 0), false);
    paper(&mut s, 0, true, 0);
    assert_eq!(parts(&s), [(0, "297x210".into()), (2, "210x148".into())]);
    paper(&mut s, 0, true, 1);
    assert!(s.status().contains("SAID=The paper: A4, 210 × 297 mm") && !s.status().contains("PART=") && text(&s).contains("{page-break}\nwords"), "{}\n{}", s.status(), text(&s));
    back(&mut s, was);
}

#[test]
fn what_is_selected_gets_another_paper() {
    let was = "one\n\n| a | b |\n| --- | --- |\n| c | d |\n\nthree\n\nfour\n";
    let mut s = open(was);
    // From a cell on: its table goes whole, and what follows is on the paper it was on.
    s.editor.go(at(3, 0), false);
    s.editor.go(at(5, 2), true);
    paper(&mut s, 0, true, 1);
    assert!(s.status().contains("SAID=The paper of what is selected: A4 on its side"), "{}", s.status());
    assert_eq!(parts(&s), [(0, "210x297".into()), (1, "297x210".into()), (6, "210x297".into())]);
    let all = text(&s);
    assert!(open(&all).editor.document.same(&s.editor.document), "{all}");
    back(&mut s, was);
    // The same paper as before it is no other one: only the pages begin.
    s.editor.go(at(5, 0), false);
    s.editor.papered(Paper::default(), For::Part(1)).unwrap();
    assert_eq!((parts(&s).len(), s.editor.document.paragraphs.iter().map(|p| p.page.on()).collect::<Vec<_>>()), (1, vec![false, true, false, false, false, false, true]));
    back(&mut s, was);
    // At the beginning of the text it is the document's own.
    s.editor.go(at(0, 0), false);
    s.editor.papered(small(), For::Rest).unwrap();
    assert_eq!((parts(&s), s.editor.document.paper), (vec![(0, "148x210".into())], small()));
    // A note is on no paper of its own.
    let mut s = open("a[^1]\n\n[^1]: note\n");
    s.editor.go(at(1, 2), false);
    assert!(s.editor.papered(small(), For::Rest).is_err() && !s.editor.modified());
}

#[test]
fn a_part_that_is_put_in_keeps_its_paper() {
    let from = open(&format!("---\nwrite: 2\n---\n\none\n\n{SIDE}\ntwo\n\n{{paper=A5}}\nthree\n"));
    let taken = |a: Place, b: Place| { let mut s = open(&text(&from)); s.editor.go(a, false); s.editor.go(b, true); s.editor.taken().unwrap() };
    let was = "a\n\nb c\n\nd\n";
    let papers_of = |clip: &Document, place: Place| { let mut s = open(was); s.editor.go(place, false); s.editor.paste(clip).unwrap(); let out = (clip::plain(&s.editor.document), parts(&s)); assert!(open(&text(&s)).editor.document.same(&s.editor.document), "{}", text(&s)); back(&mut s, was); out };
    let (tall, wide, low) = (String::from("210x297"), String::from("297x210"), String::from("148x210"));
    // The first of what is copied begins no page. What comes after it stays on its own paper.
    let all = taken(at(0, 0), at(2, 5));
    assert_eq!(papers_of(&all, at(0, 1)), ("aone\n\ntwo\n\nthree\n\nb c\n\nd".replace("\n\n", "\n"), vec![(0, tall.clone()), (1, wide.clone()), (2, low.clone()), (3, tall.clone())]));
    // The rest of a paragraph goes on in the last one that is put in, and with it on its paper.
    let words = papers_of(&all, at(1, 1));
    assert_eq!(words.1, [(0, tall.clone()), (2, wide.clone()), (3, low.clone()), (4, tall.clone())], "{}", words.0);
    // At the end nothing comes after it, and one part alone brings nothing.
    assert_eq!(papers_of(&all, at(2, 1)).1, [(0, tall.clone()), (3, wide), (4, low)]);
    assert_eq!(papers_of(&taken(at(1, 0), at(1, 3)), at(1, 0)).1, [(0, tall.clone())]);
    // In a cell and in a note there is no other paper.
    for (was, nth) in [("| a | b |\n| --- | --- |\n| c | d |\n\ne\n", 3), ("a[^1]\n\n[^1]: note\n", 1)] {
        let mut s = open(was);
        s.editor.go(at(nth, 1), false);
        s.editor.paste(&all).unwrap();
        assert!(parts(&s) == [(0, tall.clone())] && s.editor.document.paragraphs.iter().all(|p| p.page.sheet().is_none()), "{}", text(&s));
    }
}

#[test]
fn a_part_goes_with_its_beginning() {
    let was = format!("---\nwrite: 2\n---\n\none\n\n{SIDE}\ntwo\n\nthree\n\n{{paper=A4 margins=20,20,20,25}}\nfour\n");
    let sizes = |s: &Screen| parts(s).into_iter().map(|(nth, size)| format!("{nth}:{size}")).collect::<Vec<_>>().join(" ");
    let done = |a: Place, b: Place, key: u16| { let mut s = open(&was); assert_eq!(text(&s), was); s.editor.go(a, false); s.editor.go(b, b != a); press(&mut s, key); let out = sizes(&s); back(&mut s, &was); out };
    assert_eq!(sizes(&open(&was)), "0:210x297 1:297x210 3:210x297");
    // Backspace before its first letter takes out the page that begins there, and with it the paper.
    assert_eq!(done(at(1, 0), at(1, 0), KEY_BACKSPACE), "0:210x297 3:210x297");
    // Emptied it is there, and its first paragraph alone gives its place to the next.
    assert_eq!(done(at(1, 0), at(2, 5), KEY_DELETE), "0:210x297 1:297x210 2:210x297");
    assert_eq!(done(at(1, 0), at(1, 3), KEY_DELETE), "0:210x297 1:297x210 3:210x297");
    assert_eq!(done(at(1, 0), at(2, 0), KEY_DELETE), "0:210x297 1:297x210 2:210x297");
    // From the end of the part before it, it goes with its words.
    assert_eq!(done(at(0, 3), at(2, 5), KEY_DELETE), "0:210x297 1:210x297");
}

#[test]
fn a_table_begins_a_part() {
    let was = "---\nwrite: 2\n---\n\none\n\n{paper=A4-landscape margins=20,20,20,25}\n| a | b |\n| --- | --- |\n| c | d |\n\ntwo\n";
    let first = open(was);
    if parts(&first) != [(0, "210x297".into()), (1, "297x210".into())] { panic!("{:?}\n{}", parts(&first), text(&first)); }
    let was = text(&first);
    // Rows and columns before the first ones and without them: the table's first cell begins the page.
    for (what, row) in [("Row above", 0), ("Row below", 0), ("Column before", 0), ("Column after", 0), ("Take rows out", 0), ("Take columns out", 0), ("Take rows out", 1)] {
        let mut s = open(&was);
        s.editor.go(at(1 + 2 * row, 0), false);
        menu(&mut s, "Table", what);
        assert!(parts(&s) == [(0, "210x297".into()), (1, "297x210".into())] && s.editor.document.paragraphs[2..].iter().all(|p| !p.page.on()), "{what}: {}", text(&s));
        assert_ne!(text(&s), was, "{what}");
        back(&mut s, &was);
    }
    // With the whole table gone what comes next begins it, by the menu and by a key.
    for key in [false, true] {
        let mut s = open(&was);
        s.editor.go(at(1, 0), false);
        if key { s.editor.go(at(5, 0), true); press(&mut s, KEY_DELETE); } else { menu(&mut s, "Table", "Take the table out"); }
        assert!(parts(&s) == [(0, "210x297".into()), (1, "297x210".into())] && s.editor.document.paragraphs[1].text() == "two", "{key}: {:?}\n{}", parts(&s), text(&s));
        back(&mut s, &was);
    }
}

/// Said one way or another a document is the same, and any change of it leaves papers where they hold only.
#[test]
fn papers_hold_where_they_can() {
    for seed in 1..=rounds(300) {
        let mut document = any(seed);
        let all = papers(&document);
        settled(&mut document, |a, b| a == b);
        let now = papers(&document);
        assert_eq!(document.paper, all[0].1, "seed {seed}");
        assert!(now.windows(2).all(|pair| pair[0].1 != pair[1].1), "seed {seed}: {now:?}");
        for nth in 0..document.paragraphs.len() { let of = |all: &[(usize, Paper)]| all[crate::sheets::part(all, nth)].1; if !crate::sheets::aside(&document.paragraphs[nth]) { assert_eq!(of(&all), of(&now), "seed {seed}, {nth}"); } }
        assert_eq!(document.paragraphs.iter().enumerate().filter(|(_, p)| p.page.sheet().is_some()).map(|(nth, _)| nth).collect::<Vec<_>>(), now[1..].iter().map(|(nth, _)| *nth).collect::<Vec<_>>(), "seed {seed}");
    }
}
