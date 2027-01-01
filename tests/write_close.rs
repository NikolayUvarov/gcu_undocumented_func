//! Paragraphs of one kind without room between them (000-APP-0385), for tests/write_screen_host.rs: what the pages make of it, the two
//! dialogs, and the texts, web pages and files it is kept in. Files of other programs are in tests/write_{docx,odt}_close.rs.
use super::*;
use super::restyled::paged;
use crate::pages::flow::What;
use crate::pages::POINT;

/// The room between the lines of a text's paragraphs, in points.
fn rooms(document: &Document) -> Vec<i32> {
    let mut lines: Vec<(i32, i32, usize)> = Vec::new();
    for (y, piece) in paged(document).iter().flatten() { if let What::Line { text, .. } = &piece.what { lines.push((*y, piece.high, text.paragraph)); } }
    lines.windows(2).filter(|two| two[0].2 != two[1].2).map(|two| (two[1].0 - two[0].0 - two[0].1) / POINT).collect()
}
fn of(text: &str) -> Document { files::read(format!("---\nwrite: 2\n---\n\n{text}\n").as_bytes()).unwrap().0 }
fn own(s: &Screen, nth: usize) -> Option<bool> { s.editor.document.paragraphs[nth].own.close }

/// Each side is its own paragraph's: one that is close beside one that is not has the other's room.
#[test]
fn pages_leave_it_out() {
    let close = "{room-between=no}\n";
    for (text, wanted) in [
        (String::from("one\n\ntwo\n\nthree"), vec![8, 8]),
        (format!("{close}one\n\n{close}two\n\n{close}three"), vec![0, 0]),
        // The text's room is below its paragraphs, so what is above one is nothing to begin with.
        (format!("{close}one\n\ntwo\n\n{close}three"), vec![0, 8]),
        (format!("one\n\n{{above=20pt}}\ntwo\n\n{{above=20pt room-between=no}}\nthree"), vec![20, 8]),
        // Not beside another kind, nor beside a list, a quote or a table.
        (format!("{close}one\n\n# two\n\n{close}three"), vec![18, 6]),
        (format!("{close}one\n\n- two\n- three\n\n{close}four"), vec![8, 0, 8]),
        (format!("{close}one\n\n> two\n>\n> three\n\n{close}four"), vec![8, 8, 8]),
        (format!("{close}one\n\n> {close}> two\n>\n> three\n\n{close}four"), vec![8, 0, 8]),
        // The larger of the two rooms is between them: that below the first is left.
        (format!("# one\n\n{close}# two\n\n{close}# three\n\n# four"), vec![6, 0, 18]),
    ] { assert_eq!(rooms(&of(&text)), wanted, "{text}"); }
    // By their kind, with one that is not; what is no neighbour says nothing.
    let mut document = files::read(b"---\nwrite: 2\nwrite-body: room-between=no\n---\n\none\n\ntwo\n\n{room-between=yes}\nthree\n\nfour\n").unwrap().0;
    assert_eq!(rooms(&document), [0, 0, 8]);
    document.styles = Default::default();
    assert_eq!(rooms(&document), [8, 8, 8]);
}

#[test]
fn the_words_of_a_text() {
    let text = "---\nwrite: 2\nwrite-heading-2: room-between=no\n---\n\n{room-between=no}\none\n\n{room-between=yes}\n## two\n";
    let document = files::read(text.as_bytes()).unwrap().0;
    assert_eq!(document.paragraphs.iter().map(|p| p.own.close).collect::<Vec<_>>(), [Some(true), Some(false)]);
    assert_eq!((document.styles.all[crate::styles::HEADING + 1].close, document.styles.of(crate::styles::HEADING + 1).close, document.styles.of(0).close), (Some(true), true, false));
    assert_eq!(writing::write(&document).text, text);
    // What it cannot be, and where it cannot be said.
    for odd in ["{room-between=0}\none\n", "{room-between=body}\none\n", "{room-between}\none\n"] { assert_eq!(of(odd).paragraphs[0].own.close, None, "{odd}"); }
    let mut document = of("- one\n- two\n\n```\nthree\n```");
    for paragraph in &mut document.paragraphs { paragraph.own.close = Some(true); }
    assert!(!writing::write(&document).text.contains("room-between"));
}

#[test]
fn it_is_set_in_the_dialogs() {
    let mut s = open("one\n\ntwo\n\n# three\n\n- four\n");
    let rows = |s: &mut Screen| draw(s, 80, 25).0.join("\n");
    s.key(key(f(6), MOD_SHIFT));
    assert!(rows(&mut s).contains("[ ] No room between it and others of the kind"), "{}", rows(&mut s));
    for _ in 0..6 { press(&mut s, KEY_DOWN); }
    typed(&mut s, " ");
    press(&mut s, KEY_ENTER);
    assert_eq!((own(&s, 0), own(&s, 1)), (Some(true), None));
    assert!(s.status().contains("KIND=Text, none between it and its like UNDO=1/0"), "{}", s.status());
    // It is ticked where it is so, and taken away as it was given.
    s.key(key(f(6), MOD_SHIFT));
    assert!(rows(&mut s).contains("[x] No room between it"), "{}", rows(&mut s));
    for _ in 0..6 { press(&mut s, KEY_DOWN); }
    typed(&mut s, " ");
    press(&mut s, KEY_ENTER);
    assert_eq!(own(&s, 0), None);
    // Several at once, and all of it as the kind has it.
    s.key(letter('a', MOD_CTRL));
    s.key(key(f(6), MOD_SHIFT));
    for _ in 0..6 { press(&mut s, KEY_DOWN); }
    typed(&mut s, " ");
    press(&mut s, KEY_ENTER);
    assert_eq!((0..4).map(|nth| own(&s, nth)).collect::<Vec<_>>(), [Some(true), Some(true), Some(true), None]);
    s.key(key(f(6), MOD_SHIFT));
    for _ in 0..7 { press(&mut s, KEY_DOWN); }
    typed(&mut s, " ");
    press(&mut s, KEY_ENTER);
    assert!((0..4).all(|nth| own(&s, nth).is_none()), "{}", s.status());
    // An item's room is its list's.
    s.editor.go(Place { paragraph: 3, at: 0 }, false);
    s.key(key(f(6), MOD_SHIFT));
    assert!(rows(&mut s).contains("Room below") && !rows(&mut s).contains("No room between"), "{}", rows(&mut s));
    press(&mut s, KEY_ESC);
}

/// The kinds' dialog has it last, after what only the other kinds have. What the body has the others have too, as long as they do not say
/// it themselves.
#[test]
fn it_is_set_for_a_kind() {
    for (sort, last) in [(0, 12), (crate::styles::HEADING, 13)] {
        let mut s = open("one\n\ntwo\n\n# three\n\n# four\n");
        s.key(key(f(2), MOD_SHIFT));
        press(&mut s, KEY_HOME);
        for _ in 0..sort { press(&mut s, KEY_DOWN); }
        press(&mut s, KEY_ENTER);
        let shown = draw(&mut s, 80, 40).0.join("\n");
        assert!(shown.contains("[ ] No room between two of them"), "{shown}");
        for _ in 0..last { press(&mut s, KEY_DOWN); }
        typed(&mut s, " ");
        press(&mut s, KEY_ENTER);
        assert_eq!(s.editor.document.styles.all[sort].close, Some(true));
        assert_eq!(rooms(&s.editor.document), if sort == 0 { [0, 18, 0] } else { [8, 18, 0] });
        press_undo(&mut s);
        assert_eq!(rooms(&s.editor.document), [8, 18, 18]);
    }
}
fn press_undo(s: &mut Screen) { s.key(letter('u', MOD_CTRL)); }

/// A browser is told which rooms are left out; the page itself has it as it is.
#[test]
fn web_pages_have_it() {
    let document = of("{room-between=no}\none\n\n{room-between=no}\ntwo\n\nthree\n\n{room-between=no}\nfour\n\n# five");
    let page = hypertext::page(&document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text;
    let said = |words: &str| page.split("<p").find(|one| one.contains(&format!(">{words}</p>"))).unwrap().split('>').next().unwrap().to_string();
    assert_eq!([said("one"), said("two"), said("three"), said("four")].map(|one| (one.contains("margin-top:0pt"), one.contains("margin-bottom:0pt"), one.contains("data-write=\"room-between=no\""))), [(false, true, true), (true, true, true), (false, false, false), (true, false, true)], "{page}");
    let again = web::read(&page).unwrap();
    assert_eq!(again.paragraphs.iter().map(|p| (p.own.close, p.own.above, p.own.below)).collect::<Vec<_>>(), document.paragraphs.iter().map(|p| (p.own.close, None, None)).collect::<Vec<_>>());
    // A kind's word is in the page as the text has it.
    let document = files::read(b"---\nwrite: 2\nwrite-body: room-between=no\n---\n\none\n\ntwo\n").unwrap().0;
    let page = hypertext::page(&document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text;
    assert!(page.contains("room-between=no") && page.contains("margin-top:0pt"), "{page}");
    assert_eq!(web::read(&page).unwrap().styles, document.styles);
}

/// Saved as each kind of file and opened again: as it was, of the kinds and of single paragraphs.
#[test]
fn files_keep_it() {
    let text = "---\nwrite: 2\nwrite-heading-2: room-between=no\n---\n\n{room-between=no}\none\n\n{room-between=no}\ntwo\n\n## three\n\n## four\n\n{room-between=yes}\n## five\n\n- six\n- seven\n\n{room-between=no}\neight\n\n{room-between=no}\nnine\n";
    let document = files::read(text.as_bytes()).unwrap().0;
    let was = rooms(&document);
    for path in ["ram:b.md", "ram:b.docx", "ram:b.odt"] {
        let mut s = open(text);
        named(&mut s, path);
        assert!(!s.status().contains("DIALOG=LEFT"), "{path}: {}", s.status());
        let again = files::read(s.bytes()).unwrap().0;
        assert_eq!(rooms(&again), was, "{path}");
        let close = |document: &Document| document.paragraphs.iter().map(|p| crate::usual::close(&document.styles, p)).collect::<Vec<_>>();
        assert_eq!(close(&again), close(&document), "{path}");
        assert_eq!(again.styles.of(crate::styles::HEADING + 1).close, true, "{path}");
    }
}
