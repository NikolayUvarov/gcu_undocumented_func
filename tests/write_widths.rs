//! The widths of a table's columns and where it stands (258-APP-0359), for tests/write_screen_host.rs: its dialog and key, what
//! the changes of a table make of them, what the pages show, and what each kind of file keeps.
use super::*;
use super::restyled::paged;
use crate::doc::Spread;
use crate::editing::Editor;
use crate::pages::flow::What;
use crate::pages::POINT;

const TABLE: &str = "one\n\n| a | b | c |\n|---|---|---|\n| d | e | f |\n\ntwo\n";

/// Opens the dialog and answers some of its fields; a step of the second one is typed as `>` or `<`.
fn asked(s: &mut Screen, answers: &[(usize, &str)]) -> Outcome {
    s.key(letter('t', MOD_ALT));
    assert!(s.status().contains(" DIALOG=FORM"), "{}", s.status());
    let mut at = 0;
    for &(field, answer) in answers {
        while at < field { press(s, KEY_DOWN); at += 1; }
        if field == 1 { for step in answer.chars() { press(s, if step == '<' { KEY_LEFT } else { KEY_RIGHT }); } continue; }
        for _ in 0..60 { press(s, KEY_BACKSPACE); }
        typed(s, answer);
    }
    press(s, KEY_ENTER)
}
fn go(s: &mut Screen, paragraph: usize) { s.editor.go(Place { paragraph, at: 0 }, false); }
fn spread(s: &Screen, paragraph: usize) -> Spread { s.editor.spread(paragraph).unwrap().0 }
fn mm(columns: &[u16]) -> Spread { Spread { columns: columns.to_vec(), ..Spread::default() } }

#[test]
fn a_dialog_spreads_a_table_out() {
    let mut s = open(TABLE);
    s.key(letter('t', MOD_ALT));
    assert!(s.dialog.is_none() && s.status().contains("WRONG=The cursor is in no table"), "{}", s.status());
    go(&mut s, 2);
    s.key(letter('t', MOD_ALT));
    let rows = draw(&mut s, 80, 25).0.join("\n");
    for words in ["The table's columns, and where it stands", "3 columns; the table is as wide as its words need", "Their widths, as 30 50.5 mm or 25 75 %", "It stands", "In from the left, in mm", " OK "] { assert!(rows.contains(words), "{words}: {rows}"); }
    // An answer that changes nothing is nothing done.
    press(&mut s, KEY_ENTER);
    assert!(!s.editor.modified() && s.dialog.is_none(), "{}", s.status());
    asked(&mut s, &[(0, "30 50.5 20"), (2, "5")]);
    assert_eq!(spread(&s, 1), Spread { indent: 50, ..mm(&[300, 505, 200]) });
    assert_eq!((1..7).map(|nth| spread(&s, nth) == spread(&s, 1)).collect::<Vec<_>>(), [true; 6]);
    assert!(s.status().contains("KIND=Text, cell B1 of 3 by 2, 50.5 mm wide, the table 5 mm in UNDO=1/0 CHANGED"), "{}", s.status());
    s.key(letter('t', MOD_ALT));
    let rows = draw(&mut s, 80, 25).0.join("\n");
    assert!(rows.contains("the table is 100.5 mm wide") && rows.contains("30 50.5 20 mm"), "{rows}");
    press(&mut s, KEY_ESC);
    // Parts of the text's width; a table in the middle is not in from the left.
    asked(&mut s, &[(0, "25% 25% 50%"), (1, ">")]);
    assert_eq!(spread(&s, 1), Spread { columns: vec![250, 250, 500], part: true, align: Align::Centre, indent: 0 });
    assert!(s.status().contains(", cell B1 of 3 by 2, 25 % wide, the table in the middle UNDO=2/0"), "{}", s.status());
    // One number is that of each; nothing is as wide as the words need, and stays where it stands.
    asked(&mut s, &[(0, "33,3 %"), (1, ">")]);
    assert_eq!(spread(&s, 1), Spread { columns: vec![333; 3], part: true, align: Align::Right, indent: 0 });
    asked(&mut s, &[(0, "")]);
    assert_eq!(spread(&s, 1), Spread { align: Align::Right, ..Spread::default() });
    asked(&mut s, &[(1, "<<"), (2, "-2 mm")]);
    assert_eq!(spread(&s, 1), Spread { indent: -20, ..Spread::default() });
    // What cannot be is said, and nothing is changed.
    for (field, words, why) in [(0, "30 50", "3 numbers are needed, or one for all"), (0, "wide", "3 numbers are needed"), (0, "0.5", "1 to 1000 mm wide, or 1 to 100 %"), (0, "1001", "1 to 1000 mm"), (0, "101 %", "1 to 100 %"), (2, "far", "a number of millimetres"), (2, "201", "at most 200 mm")] {
        asked(&mut s, &[(field, words)]);
        let rows = draw(&mut s, 100, 40).0.join("\n");
        assert!(s.status().contains("DIALOG=FORM") && rows.contains(why), "{words}\n{rows}");
        press(&mut s, KEY_ESC);
        assert_eq!(spread(&s, 1), Spread { indent: -20, ..Spread::default() });
    }
    for _ in 0..5 { assert!(s.editor.undo(false)); }
    assert!(!s.editor.undo(false) && !s.editor.modified() && spread(&s, 1) == Spread::default());
}

#[test]
fn columns_come_and_go_with_their_widths() {
    let mut s = open(TABLE);
    go(&mut s, 2);
    asked(&mut s, &[(0, "20 30 40"), (2, "1")]);
    let columns = |s: &Screen| spread(s, 1).columns;
    menu(&mut s, "Table", "Column after");
    assert_eq!((columns(&s), spread(&s, 1).indent), (vec![200, 300, 300, 400], 10));
    menu(&mut s, "Table", "Take columns out");
    assert_eq!(columns(&s), [200, 300, 400]);
    go(&mut s, 1);
    menu(&mut s, "Table", "Column before");
    assert_eq!(columns(&s), [200, 200, 300, 400]);
    for _ in 0..3 { s.editor.undo(false); }
    menu(&mut s, "Table", "Row below");
    assert_eq!(columns(&s), [200, 300, 400]);
    // A table does not get wider than the text by a column that comes: all give of theirs.
    go(&mut s, 1);
    asked(&mut s, &[(0, "50 % 25 % 25 %")]);
    menu(&mut s, "Table", "Column before");
    assert_eq!(columns(&s), [333, 333, 166, 166]);
    s.editor.undo(false);
    asked(&mut s, &[(0, "60 60 40")]);
    menu(&mut s, "Table", "Column before");
    let all = columns(&s);
    assert!((1580..=1700).contains(&all.iter().sum::<u16>()) && all[0] == all[1] && all[1] == all[2], "{all:?}");
    // One without widths keeps where it stands.
    asked(&mut s, &[(0, ""), (1, ">")]);
    menu(&mut s, "Table", "Column before");
    assert_eq!(spread(&s, 1), Spread { align: Align::Centre, ..Spread::default() });
    // A copy is as the table is.
    asked(&mut s, &[(0, "10")]);
    s.key(letter('a', MOD_CTRL));
    s.key(letter('c', MOD_CTRL));
    s.editor.go(s.editor.end(), false);
    typed(&mut s, "\n");
    s.key(letter('v', MOD_CTRL));
    let last = s.editor.document.paragraphs.iter().rposition(|p| !p.within.is_empty()).unwrap();
    assert!(last > 20 && spread(&s, last) == Spread { columns: vec![100; 5], align: Align::Centre, ..Spread::default() }, "{last}: {:?}", spread(&s, last));
}

#[test]
fn it_is_no_change_that_is_recorded() {
    let mut s = open(TABLE);
    s.settings.name = "Eve".into();
    menu(&mut s, "Review", "Changes: recorded");
    go(&mut s, 2);
    asked(&mut s, &[(0, "20")]);
    assert!(s.status().contains(", 20 mm wide") && s.status().contains("SAID=Not recorded as a change"), "{}", s.status());
}

/// The left edges and the widths of a table's cells in its first row.
fn cells(document: &Document) -> Vec<(i32, i32)> {
    paged(document).iter().flatten().filter_map(|(_, piece)| if let What::Rows(band) = &piece.what { Some(band.cells.iter().map(|cell| (cell.x, cell.wide)).collect()) } else { None }).next().unwrap()
}

#[test]
fn pages_show_it() {
    let tenths = |n: i64| (n * 72 * i64::from(POINT) / 254) as i32;
    let near = |a: i32, b: i32| (a - b).abs() <= POINT / 4;
    let mut s = open(TABLE);
    let text = (s.editor.document.paper.text() * 72.0 * POINT as f32) as i32;
    go(&mut s, 1);
    let bare = cells(&s.editor.document);
    asked(&mut s, &[(0, "20 60 30")]);
    assert_eq!(cells(&s.editor.document), [(0, tenths(200)), (tenths(200), tenths(600)), (tenths(200) + tenths(600), tenths(300))]);
    asked(&mut s, &[(2, "-2")]);
    assert_eq!(cells(&s.editor.document)[0], (tenths(-20), tenths(200)));
    asked(&mut s, &[(1, ">")]);
    let all = cells(&s.editor.document);
    assert!(near(all[0].0, text - all[2].0 - all[2].1), "{all:?} of {text}");
    asked(&mut s, &[(1, ">")]);
    let all = cells(&s.editor.document);
    assert!(near(all[2].0 + all[2].1, text), "{all:?} of {text}");
    // Parts are of the text's width, whatever the paper is.
    asked(&mut s, &[(0, "25 25 50 %"), (1, "<")]);
    let all = cells(&s.editor.document);
    assert!(near(all[0].1, text / 4) && near(all[2].1, text / 2) && all[0].0 >= 0, "{all:?} of {text}");
    s.editor.document.paper.margins = [250, 500, 250, 500];
    let less = (s.editor.document.paper.text() * 72.0 * POINT as f32) as i32;
    let all = cells(&s.editor.document);
    assert!(less < text && near(all[2].1, less / 2), "{all:?} of {less}");
    s.editor.document.paper = crate::paper::Paper::default();
    // Without widths it is as wide as before; what is wider than the paper is made less wide.
    asked(&mut s, &[(0, ""), (1, "")]);
    assert_eq!(cells(&s.editor.document).iter().map(|cell| cell.1).collect::<Vec<_>>(), bare.iter().map(|cell| cell.1).collect::<Vec<_>>());
    asked(&mut s, &[(0, "300 100 100")]);
    let (all, paper) = (cells(&s.editor.document), tenths(i64::from(s.editor.document.paper.wide)));
    let whole = all[2].0 + all[2].1 - all[0].0;
    assert!(whole < paper && whole > text && near(all[0].1, all[1].1 * 3), "{all:?} of {paper}");
}

/// What a paragraph says of its indents may be more than its column has room for: it stays within the cell.
#[test]
fn indents_stay_within_a_cell() {
    let s = open("---\nwrite: 2\n---\none\n\n::: table columns=20,60mm\n::: row\n::: cell\n{left=25mm first=-25mm}\nDatum of it\n\n{left=5mm first=-5mm}\na b c d e f g h i j k l m\n\n{left=60mm right=60mm}\nab\n::: cell\nb\n:::\n");
    let mut count = 0;
    for (_, piece) in paged(&s.editor.document).iter().flatten() {
        let What::Rows(band) = &piece.what else { continue };
        for cell in &band.cells {
            for piece in &cell.pieces { if let What::Line { x, .. } = piece.what { count += 1; assert!((cell.x..cell.x + cell.wide).contains(&x), "a line at {x} in a cell from {} on, {} wide", cell.x, cell.wide); } }
        }
    }
    assert!(count > 5, "{count}");
}

/// What was set stays in a file of each kind, and a Markdown text says it in the braces before the table.
#[test]
fn files_keep_it() {
    let texts = |s: &mut Screen, says: &str, page: &str| {
        let want: Vec<Spread> = (1..7).map(|nth| spread(s, nth)).collect();
        let text = writing::write(&s.editor.document).text;
        assert!(text.contains(&format!("one\n\n{{{says}}}\n| a ")), "{text}");
        for path in ["ram:b.md", "ram:b.docx", "ram:b.odt"] {
            named(s, path);
            assert!(!s.status().contains("DIALOG=LEFT"), "{path}: {}", s.status());
            let again = files::read(s.bytes()).unwrap().0;
            let editor = Editor::new(again);
            for (nth, want) in want.iter().enumerate() { let own = editor.spread(nth + 1).unwrap().0; assert!(own.near(want), "{path}: {own:?} of {want:?}"); }
            s.saved(Ok(1));
        }
        let html = hypertext::page(&s.editor.document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text;
        assert!(html.contains(page), "{html}");
        let again = Editor::new(web::read(&html).unwrap());
        assert_eq!((1..7).map(|nth| again.spread(nth).unwrap().0).collect::<Vec<_>>(), want);
    };
    let mut s = open(TABLE);
    go(&mut s, 2);
    asked(&mut s, &[(0, "30 50.5 20"), (2, "-1.9")]);
    texts(&mut s, "columns=30,50.5,20mm indent=-1.9mm", "<col style=\"width:50.5mm\" />");
    asked(&mut s, &[(0, "30 45.5 20 %"), (1, ">")]);
    texts(&mut s, "align=center columns=30,45.5,20%", "margin-left:auto;margin-right:auto");
    asked(&mut s, &[(0, ""), (1, ">")]);
    texts(&mut s, "align=right", "<table data-write=\"align=right\"");
}

/// MIND_FILES: a list of files by other programs. The tables of each are spread out otherwise, by its place in the list; MIND_TO:
/// where those are written.
#[test]
#[ignore]
fn files_take_other_widths() {
    use crate::doc::Format;
    let (mut all, mut good, mut tables) = (0, 0, 0);
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let format = if path.ends_with(".docx") { Format::Docx } else { Format::Odt };
        let Ok(bytes) = std::fs::read(path) else { continue };
        let read = |bytes: &[u8]| if format == Format::Odt { crate::odt::read(bytes) } else { crate::docx::read(bytes) };
        let Ok(Ok(mut document)) = std::panic::catch_unwind(|| read(&bytes)) else { continue };
        document.source.package = bytes.clone();
        let done = std::panic::catch_unwind(|| {
            let write = |document: &Document| if format == Format::Odt { crate::odt::write(document, None, &|_, _| None, NOWHERE) } else { crate::docx::write(document, None, &|_, _| None, NOWHERE) };
            let left = write(&document).map_err(String::from)?;
            let (mut editor, mut dice, mut count) = (Editor::new(document.clone()), random::Dice(nth as u64 * 2 + 1), 0);
            let mut nth_paragraph = 0;
            let mut last = 0;
            while nth_paragraph < editor.document.paragraphs.len() {
                if let Some(Frame::Cell(cell)) = editor.document.paragraphs[nth_paragraph].within.iter().rev().find(|frame| matches!(frame, Frame::Cell(_))).copied() {
                    if cell.table != last {
                        last = cell.table;
                        editor.go(Place { paragraph: nth_paragraph, at: 0 }, false);
                        let (was, columns) = editor.spread(nth_paragraph).unwrap();
                        let spread = random::spread(&mut dice, columns);
                        if spread != was { editor.spread_out(spread).map_err(String::from)?; count += 1; }
                    }
                }
                nth_paragraph += 1;
            }
            if count == 0 { return Ok(0); }
            let written = write(&editor.document).map_err(String::from)?;
            if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{nth:04}.{}", if format == Format::Odt { "odt" } else { "docx" }), &written.bytes).unwrap(); }
            if written.lost.is_some() && left.lost.is_none() { return Err(format!("paragraph {:?} of it is not as it was", written.lost)); }
            let again = read(&written.bytes)?;
            // Of each table one; a paragraph may have to stand behind a table.
            let of = |document: &Document| {
                let mut seen = std::collections::BTreeSet::new();
                document.paragraphs.iter().flat_map(|p| &p.within).filter_map(|frame| if let Frame::Cell(cell) = frame { seen.insert(cell.table).then(|| document.spread(cell.spread).cloned().unwrap_or_default()) } else { None }).collect::<Vec<_>>()
            };
            let (is, was) = (of(&again), of(&editor.document));
            if is.len() != was.len() { return Err(format!("{} tables of {}", is.len(), was.len())); }
            if let Some((a, b)) = is.iter().zip(&was).find(|(a, b)| !a.near(b)) { return Err(format!("{a:?}, not {b:?}")); }
            Ok(count)
        }).unwrap_or(Err("PANIC".into()));
        match done { Ok(0) => {} Ok(count) => { all += 1; good += 1; tables += count; } Err(why) => { all += 1; println!("{path}: {why}"); } }
    }
    println!("{good} of {all} files have {tables} tables spread out otherwise");
}
