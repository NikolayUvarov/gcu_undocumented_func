//! The room, the lines and the indents of single paragraphs (258-APP-0358), for tests/write_screen_host.rs: their dialog and keys,
//! what the pages make of them, and what each kind of file keeps.
use super::*;
use super::restyled::paged;
use crate::pages::flow::What;
use crate::pages::POINT;
use crate::styles::{Line, Says};

const PLAIN: Says = Says { font: None, size: None, apart: None, bold: None, italic: None, underlined: None, capitals: None, small: None, colour: None, align: None, above: None, below: None, line: None, left: None, right: None, first: None, close: None, page: None, number: None };

/// Opens the dialog and types into some of its fields; a space ticks the last one.
fn stood(s: &mut Screen, answers: &[(usize, &str)]) -> Outcome {
    s.key(key(f(6), MOD_SHIFT));
    assert!(s.status().contains(" DIALOG=FORM"), "{}", s.status());
    let mut at = 0;
    for &(field, answer) in answers {
        while at < field { press(s, KEY_DOWN); at += 1; }
        if answer != " " { for _ in 0..40 { press(s, KEY_BACKSPACE); } }
        typed(s, answer);
    }
    press(s, KEY_ENTER)
}
fn go(s: &mut Screen, paragraph: usize) { s.editor.go(Place { paragraph, at: 0 }, false); }
fn own(s: &Screen, paragraph: usize) -> Says { s.editor.document.paragraphs[paragraph].own }

#[test]
fn a_dialog_changes_single_paragraphs() {
    let mut s = open("one\n\n# two\n\nthree\n\n- four\n- five\n\n```\nsix\n```\n");
    s.key(key(f(6), MOD_SHIFT));
    let rows = draw(&mut s, 80, 25).0.join("\n");
    for words in ["Room, lines and indents here", "all of the kind have it: Body", "Room above, in points:", "120 %", "The first line farther in", "[ ] All of it as the kind has it", " OK "] { assert!(rows.contains(words), "{words}: {rows}"); }
    // An answer that changes nothing is nothing done.
    press(&mut s, KEY_ENTER);
    assert!(!s.editor.modified() && s.dialog.is_none(), "{}", s.status());
    stood(&mut s, &[(0, "12"), (2, "150 %"), (3, "12,5 mm"), (5, "-10")]);
    assert_eq!(own(&s, 0), Says { above: Some(240), line: Some(Line::Part(150)), left: Some(125), first: Some(-100), ..PLAIN });
    assert!(s.status().contains("KIND=Text, room 12 and 8, line 150 %, in 12.5, 0, -10 UNDO=1/0 CHANGED"), "{}", s.status());
    // What is emptied, or typed as the kind has it, is as the kind has it.
    stood(&mut s, &[(0, ""), (2, "120%"), (5, "0")]);
    assert_eq!(own(&s, 0), Says { left: Some(125), ..PLAIN });
    stood(&mut s, &[(1, "0 pt"), (7, " ")]);
    assert_eq!(own(&s, 0), PLAIN);
    assert!(s.status().contains("KIND=Text UNDO=3/0"), "{}", s.status());
    // Several at once: only what was typed is changed, and in each only what it can have.
    go(&mut s, 0);
    stood(&mut s, &[(0, "3")]);
    s.key(letter('a', MOD_CTRL));
    stood(&mut s, &[(1, "10"), (3, "20")]);
    let all = |s: &Screen| (0..6).map(|nth| { let own = own(s, nth); (own.above, own.below, own.left) }).collect::<Vec<_>>();
    assert_eq!(all(&s), [(Some(60), Some(200), Some(200)), (None, Some(200), Some(200)), (None, Some(200), Some(200)), (None, Some(200), None), (None, Some(200), None), (None, None, None)]);
    // In a list there is the room and the line; code has neither.
    go(&mut s, 3);
    s.key(key(f(6), MOD_SHIFT));
    let rows = draw(&mut s, 80, 25).0.join("\n");
    assert!(rows.contains("Room below") && !rows.contains("In from the left"), "{rows}");
    press(&mut s, KEY_ESC);
    stood(&mut s, &[(3, " ")]);
    assert_eq!(own(&s, 3), PLAIN);
    go(&mut s, 5);
    s.key(key(f(6), MOD_SHIFT));
    assert!(s.dialog.is_none() && s.status().contains("WRONG=Code and what is kept"), "{}", s.status());
    // What cannot be is said, and nothing is changed.
    go(&mut s, 2);
    let was = own(&s, 2);
    for (field, words, why) in [(0, "much", "a number of points"), (1, "501", "500 pt of room"), (2, "1.5", "a line is as 120 %"), (2, "40 %", "50 to 500 %"), (3, "one", "a number of millimetres"), (4, "-1", "300 mm"), (5, "101", "first line 100")] {
        stood(&mut s, &[(field, words)]);
        let rows = draw(&mut s, 100, 40).0.join("\n");
        assert!(s.status().contains("DIALOG=FORM") && rows.contains(why), "{words}\n{rows}");
        press(&mut s, KEY_ESC);
        assert_eq!(own(&s, 2), was);
    }
    for _ in 0..6 { assert!(s.editor.undo(false)); }
    assert!(!s.editor.undo(false) && !s.editor.modified() && s.editor.document.paragraphs.iter().all(|p| p.own == PLAIN));
}

#[test]
fn keys_set_paragraphs_in_and_out() {
    let mut s = open("one\n\ntwo\n\n- three\n- four\n\n| a | b |\n|---|---|\n| c | d |\n");
    let left = |s: &Screen, nth: usize| own(s, nth).left;
    let keys = |s: &mut Screen, c: char| { s.key(letter(c, MOD_ALT)); };
    keys(&mut s, 'o');
    assert!(s.status().contains("WRONG=It begins at the edge already") && !s.editor.modified(), "{}", s.status());
    keys(&mut s, 'i');
    keys(&mut s, 'i');
    assert_eq!(left(&s, 0), Some(250));
    // From between two stops it goes to the next one.
    stood(&mut s, &[(3, "20")]);
    keys(&mut s, 'o');
    assert_eq!(left(&s, 0), Some(125));
    keys(&mut s, 'o');
    assert_eq!(own(&s, 0), PLAIN);
    // Enter goes on with what the paragraph has; a heading made of it is as headings are.
    keys(&mut s, 'i');
    s.editor.go(Place { paragraph: 0, at: 3 }, false);
    typed(&mut s, "\nmore");
    assert_eq!((left(&s, 0), left(&s, 1), s.editor.document.paragraphs.len()), (Some(125), Some(125), 9));
    s.key(letter('1', MOD_CTRL));
    assert_eq!(own(&s, 1), PLAIN);
    s.key(letter('u', MOD_CTRL));
    assert_eq!(left(&s, 1), Some(125));
    // An item goes under the one before, as by Tab; a cell's paragraph is set in in its cell.
    go(&mut s, 4);
    keys(&mut s, 'i');
    assert_eq!((s.editor.here().within.len(), own(&s, 4)), (2, PLAIN));
    keys(&mut s, 'o');
    assert_eq!(s.editor.here().within.len(), 1);
    go(&mut s, 5);
    keys(&mut s, 'i');
    assert_eq!(left(&s, 5), Some(125));
    // Several at once, with what is no text among them.
    s.key(letter('a', MOD_CTRL));
    menu(&mut s, "Paragraph", "Farther in");
    assert_eq!((0..9).map(|nth| left(&s, nth)).collect::<Vec<_>>(), [Some(250), Some(250), Some(125), None, None, Some(250), Some(125), Some(125), Some(125)]);
    menu(&mut s, "Paragraph", "Less far in");
    assert_eq!((0..9).map(|nth| left(&s, nth)).collect::<Vec<_>>(), [Some(125), Some(125), None, None, None, Some(125), None, None, None]);
}

#[test]
fn it_is_no_change_that_is_recorded() {
    let mut s = open("one\n");
    s.settings.name = "Eve".into();
    menu(&mut s, "Review", "Changes: recorded");
    s.key(letter('i', MOD_ALT));
    assert!(s.status().contains("in 12.5, 0, 0") && s.status().contains("SAID=Not recorded as a change"), "{}", s.status());
}

/// Where each line of a document stands: its page, its top, its height, its left edge, and its paragraph.
fn lines(document: &Document) -> Vec<(usize, i32, i32, i32, usize)> {
    paged(document).iter().enumerate().flat_map(|(page, pieces)| pieces.iter().filter_map(move |(y, piece)| match &piece.what { What::Line { text, nth, x } => Some((page, *y, piece.high, x + text.lines[*nth].x, text.paragraph)), _ => None })).collect()
}

/// In the middle and at the right a first line has less room, or more, by how far it is set in, as in other programs.
#[test]
fn a_first_line_is_set_in_wherever_its_words_stand() {
    // Words at the right end where they did; those in the middle go half as far.
    for (align, half) in [(Align::Centre, true), (Align::Right, false)] {
        let at = |own: Says| { let mut document = blocks::read("one two").unwrap(); document.paragraphs[0].align = align; document.paragraphs[0].own = own; lines(&document)[0].3 };
        let was = at(PLAIN);
        for (left, first) in [(0, 100), (200, 0), (200, -100)] {
            let moved = if half { ((left + first) * 72 * POINT / 254) / 2 } else { 0 };
            let now = at(Says { left: Some(left as i16), first: Some(first as i16), ..PLAIN }) - was;
            assert!((now - moved).abs() <= 1, "{align:?} {left} {first}: {now}, not {moved}");
        }
    }
}

#[test]
fn pages_show_it() {
    let long = "words of a paragraph that goes on for more than one line of the page, as most of them do in a text that is read; ".repeat(2);
    let mut document = files::read(format!("one\n\n{long}\n\nthree\n\n- four\n- five\n\n| several words |\n|---|\n| more of them |\n").as_bytes()).unwrap().0;
    let (pt, mm) = (|n: i32| n * POINT, |n: i64| (n * 72 * i64::from(POINT) / 254) as i32);
    let was = lines(&document);
    let line = |all: &[(usize, i32, i32, i32, usize)], paragraph: usize, nth: usize| *all.iter().filter(|line| line.4 == paragraph).nth(nth).unwrap();
    let room = |all: &[(usize, i32, i32, i32, usize)], paragraph: usize| { let (above, here) = (all.iter().rfind(|line| line.4 == paragraph - 1).unwrap(), line(all, paragraph, 0)); here.1 - above.1 - above.2 };
    assert_eq!((room(&was, 1), room(&was, 2), room(&was, 4)), (pt(8), pt(8), 0));
    document.paragraphs[1].own = Says { above: Some(400), below: Some(0), line: Some(Line::Exact(400)), left: Some(100), right: Some(500), first: Some(50), ..PLAIN };
    let now = lines(&document);
    assert_eq!((room(&now, 1), room(&now, 2)), (pt(20), 0));
    // Each of the two is rounded by itself.
    assert_eq!((line(&now, 1, 0).2, line(&now, 1, 0).3, line(&now, 1, 1).3), (pt(20), mm(100) + mm(50), mm(100)));
    assert!(now.iter().filter(|line| line.4 == 1).count() > was.iter().filter(|line| line.4 == 1).count(), "narrower");
    assert_eq!((line(&now, 0, 0), line(&now, 2, 0).3), (line(&was, 0, 0), 0));
    // Items that stand close have the room that one of them says; an indent is not theirs.
    document.paragraphs[3].own = Says { below: Some(200), left: Some(100), ..PLAIN };
    let now = lines(&document);
    assert_eq!((room(&now, 4), line(&now, 3, 0).3), (pt(10), line(&was, 3, 0).3));
    // A cell is as high as the room in it asks for.
    let cells = |document: &Document| {
        let (mut high, mut left) = (0, Vec::new());
        for (_, piece) in paged(document).iter().flatten() {
            let What::Rows(band) = &piece.what else { continue };
            high += piece.high;
            left.extend(band.cells.iter().flat_map(|cell| &cell.pieces).filter_map(|piece| if let What::Line { text, nth, x } = &piece.what { Some(x + text.lines[*nth].x) } else { None }));
        }
        (high, left)
    };
    let before = cells(&document);
    document.paragraphs[5].own = Says { below: Some(300), left: Some(100), ..PLAIN };
    let now = cells(&document);
    assert_eq!((now.0 - before.0, now.1), (pt(15), vec![before.1[0] + mm(100), before.1[1]]));
}

/// What was set stays in a file of each kind.
#[test]
fn files_keep_it() {
    let mut s = open("one\n\n# two\n\nthree\n\n- four\n- five\n\n| a | b |\n|---|---|\n| c | d |\n");
    stood(&mut s, &[(0, "12"), (2, "18 pt+"), (3, "12.5"), (4, "5"), (5, "-12.5")]);
    go(&mut s, 1);
    stood(&mut s, &[(1, "0")]);
    go(&mut s, 3);
    stood(&mut s, &[(1, "4.5")]);
    go(&mut s, 7);
    stood(&mut s, &[(0, "1"), (3, "2")]);
    let want: Vec<Says> = s.editor.document.paragraphs.iter().map(|p| p.own).collect();
    assert_eq!((want[0].line, want[1].below, want[3].below, want[7].above, want[7].left), (Some(Line::Least(360)), Some(0), Some(90), Some(20), Some(20)));
    let text = writing::write(&s.editor.document).text;
    assert!(text.starts_with("---\nwrite: 2\n---\n\n{above=12pt line=18pt+ left=12.5mm right=5mm first=-12.5mm}\none\n\n{below=0pt}\n# two\n"), "{text}");
    for path in ["ram:b.md", "ram:b.docx", "ram:b.odt"] {
        named(&mut s, path);
        assert!(!s.status().contains("DIALOG=LEFT"), "{path}: {}", s.status());
        let again = files::read(s.bytes()).unwrap().0;
        assert_eq!(again.paragraphs.iter().map(|p| crate::usual::said(&again.styles, p)).collect::<Vec<_>>(), want, "{path}");
        s.saved(Ok(1));
    }
    let page = hypertext::page(&s.editor.document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text;
    assert!(page.contains(" data-write=\"above=12pt line=18pt+ left=12.5mm right=5mm first=-12.5mm\""), "{page}");
    assert_eq!(web::read(&page).unwrap().paragraphs.iter().map(|p| p.own).collect::<Vec<_>>(), want);
}

/// A paragraph begins no page though its kind does, by the menu and in a file of each kind.
#[test]
fn a_paragraph_begins_no_page_though_its_kind_does() {
    let mut s = open("---\nwrite: 2\nwrite-heading-1: new-page=yes\n---\n\none\n\n# two\n\nthree\n\n# four\n");
    let pages = |s: &Screen| lines(&s.editor.document).iter().map(|line| line.0).collect::<Vec<_>>();
    assert_eq!(pages(&s), [0, 1, 1, 2]);
    go(&mut s, 1);
    menu(&mut s, "Paragraph", "Begins a page");
    assert_eq!((pages(&s), own(&s, 1), s.editor.document.paragraphs[1].page.on()), (vec![0, 0, 0, 1], Says { page: Some(false), ..PLAIN }, false));
    assert!(s.status().contains(", begins no page"), "{}", s.status());
    let text = writing::write(&s.editor.document).text;
    assert!(text.contains("\n\n{new-page=no}\n# two\n"), "{text}");
    for path in ["ram:b.md", "ram:b.docx", "ram:b.odt"] {
        named(&mut s, path);
        assert!(!s.status().contains("DIALOG=LEFT"), "{path}: {}", s.status());
        let again = files::read(s.bytes()).unwrap().0;
        assert_eq!(again.paragraphs.iter().map(|p| crate::usual::begins(&again.styles, p)).collect::<Vec<_>>(), [false, false, false, true], "{path}");
        s.saved(Ok(1));
    }
    let page = hypertext::page(&s.editor.document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text;
    assert!(page.contains("<h1 style=\"break-before:auto\" data-write=\"new-page=no\">two</h1>"), "{page}");
    assert_eq!(web::read(&page).unwrap().paragraphs.iter().map(|p| p.own).collect::<Vec<_>>(), [PLAIN, Says { page: Some(false), ..PLAIN }, PLAIN, PLAIN]);
    menu(&mut s, "Paragraph", "Begins a page");
    assert_eq!((pages(&s), own(&s, 1), s.editor.document.paragraphs[1].page.on()), (vec![0, 1, 1, 2], PLAIN, false));
    // One whose kind begins none says it itself.
    go(&mut s, 2);
    menu(&mut s, "Paragraph", "Begins a page");
    assert_eq!((pages(&s), own(&s, 2), s.editor.document.paragraphs[2].page.on()), (vec![0, 1, 2, 3], PLAIN, true));
}
