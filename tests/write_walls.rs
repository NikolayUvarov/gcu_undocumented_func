//! How the cells of a table look (000-APP-0378), for tests/write_screen_host.rs: the words of Markdown for it, its dialog, what
//! the changes of a table make of it, what the pages show, and what a web page keeps.
use super::*;
use super::restyled::paged;
use crate::pages::flow::What;
use crate::pages::table::Band;
use crate::pages::{long, POINT};
use crate::walls::{Drawn, Ground, High, Stand, Stroke, Walls, ABOVE, BELOW, NONE, USUAL};

const TABLE: &str = "one\n\n| a | b | c |\n|---|---|---|\n| d | e | f |\n| g | h | i |\n\ntwo\n";
const BLACK: Stroke = Stroke { thick: 8, drawn: Drawn::Solid, ink: [0; 3] };

fn own(table: &str) -> String { format!("---\nwrite: 2\n---\n{table}") }
fn walls(document: &Document, nth: usize) -> Walls { match document.paragraphs[nth].within.last() { Some(Frame::Cell(cell)) => document.walls(cell.walls), other => panic!("{other:?}") } }
fn all(s: &Screen) -> Vec<Walls> { (0..s.editor.document.paragraphs.len()).filter(|&nth| matches!(s.editor.document.paragraphs[nth].within.last(), Some(Frame::Cell(_)))).map(|nth| walls(&s.editor.document, nth)).collect() }
fn said(s: &Screen) -> String { writing::write(&s.editor.document).text }
fn go(s: &mut Screen, paragraph: usize) { s.editor.go(Place { paragraph, at: 0 }, false); }
/// Opens the dialog and answers some of its fields: a choice by its name, a text as it is typed.
fn asked(s: &mut Screen, answers: &[(usize, &str)]) -> Outcome {
    menu(s, "Table", "Lines and grounds");
    assert!(s.status().contains(" DIALOG=FORM"), "{}", s.status());
    let mut at = 0;
    for &(field, answer) in answers {
        while at < field { press(s, KEY_DOWN); at += 1; }
        if field < 6 {
            press(s, KEY_HOME);
            for _ in 0..40 { if draw(s, 100, 40).0.iter().any(|row| row.contains(["Of", "Lines", "Kind", "Colour", "Ground", "Words stand"][field]) && row.contains(&format!("{answer} "))) { break; } press(s, KEY_RIGHT); }
            continue;
        }
        for _ in 0..60 { press(s, KEY_BACKSPACE); }
        typed(s, answer);
    }
    press(s, KEY_ENTER)
}

#[test]
fn markdown_has_words_for_it() {
    let text = "::: table lines=none background=#fff2cc stands=middle room=0,1.9,0,1.9mm\n::: row\n::: cell line-below=1pt,#000000 background=head height=10mm\na\n::: cell line-below=1pt,#000000\nb\n::: row\n::: cell stands=bottom height=exactly-6mm\nc\n::: cell line-right=1.5pt,double,#c00000 room=1,2,3,4mm\nd\n:::\n";
    let s = open(&own(text));
    let (a, b, c, d) = (walls(&s.editor.document, 0), walls(&s.editor.document, 1), walls(&s.editor.document, 2), walls(&s.editor.document, 3));
    let bare = Walls { lines: [NONE; 4], ground: Ground::Ink([0xFF, 0xF2, 0xCC]), stand: Stand::Middle, high: High::Own, room: [0, 19, 0, 19] };
    assert_eq!(a, Walls { lines: [NONE, NONE, BLACK, NONE], ground: Ground::Own, high: High::Least(100), ..bare });
    // The row is as high as its first cell says, and the line between two cells is said by both of them.
    assert_eq!(b, Walls { lines: [NONE, NONE, BLACK, NONE], high: High::Least(100), ..bare });
    assert_eq!(c, Walls { lines: [BLACK, NONE, NONE, NONE], stand: Stand::Bottom, high: High::Exact(60), ..bare });
    assert_eq!(d, Walls { lines: [BLACK, Stroke { thick: 12, drawn: Drawn::Double, ink: [0xC0, 0, 0] }, NONE, NONE], high: High::Exact(60), room: [10, 20, 30, 40], ..bare });
    // What was read is written so that it is read again.
    let again = open(&said(&s));
    assert_eq!((0..4).map(|nth| walls(&again.editor.document, nth)).collect::<Vec<_>>(), [a, b, c, d]);
    // A table whose cells all look alike is one of pipes, with one line of words.
    let mut s = open(&own("{lines=none}\n| a | b |\n|---|---|\n| c | d |\n"));
    assert_eq!(all(&s), [Walls { lines: [NONE; 4], ..Walls::default() }; 4]);
    go(&mut s, 0);
    typed(&mut s, "x");
    assert!(said(&s).contains("{lines=none}\n| xa | b |\n| --- | --- |\n| c | d |\n"), "{}", said(&s));
    // Words that say nothing that can be leave the line what it is: words.
    for wrong in ["lines=thin", "lines=0pt", "line-above=1pt,wavy", "height=0mm", "height=561mm", "height=exactly10mm", "room=1,2mm", "room=1,2,3,51mm", "stands=up", "background=green"] {
        let s = open(&own(&format!("{{{wrong}}}\n| a | b |\n|---|---|\n")));
        assert!(s.editor.document.paragraphs.iter().any(|p| p.text().contains(wrong)), "{wrong}: {}", said(&s));
    }
}

#[test]
fn a_dialog_says_it_of_some_cells_or_of_all() {
    let mut s = open(TABLE);
    menu(&mut s, "Table", "Lines and grounds");
    assert!(s.dialog.is_none() && s.status().contains("WRONG=The cursor is in no table"), "{}", s.status());
    go(&mut s, 5);
    menu(&mut s, "Table", "Lines and grounds");
    let rows = draw(&mut s, 80, 25).0.join("\n");
    for words in ["Lines and grounds", "The whole table", "As they are", "0.5 pt", "Grey", "None", "Above", "The rows are high, in mm", "Room around the words, in mm", "1.1 1.9", " OK "] { assert!(rows.contains(words), "{words}: {rows}"); }
    press(&mut s, KEY_ENTER);
    assert!(!s.editor.modified() && s.dialog.is_none(), "{}", s.status());
    // No line anywhere; then one below the head.
    asked(&mut s, &[(1, "All"), (2, "No line")]);
    assert_eq!(all(&s), [Walls { lines: [NONE; 4], ..Walls::default() }; 9]);
    assert!(s.status().contains(", cell B2 of 3 by 3, lines=none UNDO=1/0 CHANGED"), "{}", s.status());
    go(&mut s, 2);
    asked(&mut s, &[(0, "Its row"), (1, "Below"), (2, "1 pt"), (3, "Black"), (4, "Pale blue"), (5, "In the middle"), (6, "exactly 12 mm")]);
    let head = Walls { lines: [NONE, NONE, BLACK, NONE], ground: Ground::Ink([0xDE, 0xEB, 0xF7]), stand: Stand::Middle, high: High::Exact(120), ..Walls::default() };
    assert_eq!(all(&s)[..3], [head; 3]);
    assert_eq!(all(&s)[3..6], [Walls { lines: [BLACK, NONE, NONE, NONE], ..Walls::default() }; 3]);
    assert_eq!(all(&s)[6..], [Walls { lines: [NONE; 4], ..Walls::default() }; 3]);
    // What is not touched stays as each cell has it.
    asked(&mut s, &[(0, "The whole table"), (7, "0 1.9")]);
    assert_eq!((all(&s)[0], all(&s)[8]), (Walls { room: [0, 19, 0, 19], ..head }, Walls { lines: [NONE; 4], room: [0, 19, 0, 19], ..Walls::default() }));
    // Around some cells, and between them.
    go(&mut s, 4);
    s.editor.go(Place { paragraph: 8, at: 0 }, true);
    asked(&mut s, &[(1, "Around"), (2, "Dashed"), (3, "Red")]);
    let red = Stroke { thick: 4, drawn: Drawn::Dashed, ink: [0xC0, 0, 0] };
    let lines: Vec<[Stroke; 4]> = all(&s).iter().map(|walls| walls.lines).collect();
    assert_eq!(lines, [[NONE, NONE, red, NONE], [NONE, NONE, red, NONE], [NONE, NONE, BLACK, NONE], [red, NONE, NONE, red], [red, red, NONE, NONE], [BLACK, NONE, NONE, red], [NONE, NONE, red, red], [NONE, red, red, NONE], [NONE, NONE, NONE, red]]);
    asked(&mut s, &[(1, "Between the cells")]);
    let lines: Vec<[Stroke; 4]> = all(&s).iter().map(|walls| walls.lines).collect();
    assert_eq!((lines[3], lines[7], lines[5]), ([red; 4], [red; 4], [BLACK, NONE, NONE, red]));
    // The shade of a head is none that has to be said.
    go(&mut s, 2);
    asked(&mut s, &[(4, "Pale grey")]);
    assert_eq!((all(&s)[1].ground, all(&s)[4].ground), (Ground::Own, Ground::Ink([0xF2; 3])));
    asked(&mut s, &[(4, "None")]);
    assert_eq!((all(&s)[1].ground, all(&s)[4].ground), (Ground::Bare, Ground::Own));
    // What cannot be is said, and nothing is changed.
    let was = all(&s);
    for (field, words, why) in [(6, "high", "a row is 0.1 to 560 mm high"), (6, "0", "a row is 0.1 to 560"), (6, "561", "a row is"), (6, "exactly", "a row is"), (7, "1 2 3", "room is one, two or four numbers"), (7, "51", "0 to 50 mm"), (3, "Green", "Choose it under Lines")] {
        asked(&mut s, &[(field, words)]);
        let rows = draw(&mut s, 100, 40).0.join("\n");
        assert!(s.status().contains("DIALOG=FORM") && rows.contains(why), "{words}\n{rows}");
        press(&mut s, KEY_ESC);
        assert_eq!(all(&s), was);
    }
    while s.editor.undo(false) {}
    assert!(!s.editor.modified() && all(&s) == [Walls::default(); 9]);
}

#[test]
fn rows_and_columns_come_and_go_with_it() {
    // Three lines as books have them: above, below the head, below.
    let text = own("::: table lines=none\n::: row head\n::: cell line-above=1pt,#000000 line-below=0.5pt,#000000\na\n::: cell line-above=1pt,#000000 line-below=0.5pt,#000000\nb\n::: row\n::: cell\nc\n::: cell\nd\n::: row\n::: cell line-below=1pt,#000000 background=#fff2cc\ne\n::: cell line-below=1pt,#000000\nf\n:::\n");
    let thin = Stroke { thick: 4, ..BLACK };
    let flat = |s: &Screen| all(s).chunks(2).map(|row| (row[0].lines[ABOVE], row[0].lines[BELOW], row[1].lines[ABOVE], row[1].lines[BELOW])).collect::<Vec<_>>();
    let mut s = open(&text);
    let whole = [(BLACK, thin, BLACK, thin), (thin, NONE, thin, NONE), (NONE, BLACK, NONE, BLACK)];
    assert_eq!(flat(&s), whole);
    // A row after the last one is the last one now; the ground is taken over.
    go(&mut s, 4);
    menu(&mut s, "Table", "Row below");
    assert_eq!(flat(&s), [whole[0], whole[1], (NONE, NONE, NONE, NONE), whole[2]]);
    assert_eq!((all(&s)[4].ground, all(&s)[6].ground, all(&s)[7].ground), (Ground::Ink([0xFF, 0xF2, 0xCC]), Ground::Ink([0xFF, 0xF2, 0xCC]), Ground::Own));
    // Without the last two the table still ends with its line.
    go(&mut s, 4);
    s.editor.go(Place { paragraph: 6, at: 0 }, true);
    menu(&mut s, "Table", "Take rows out");
    assert_eq!(flat(&s), [whole[0], (thin, BLACK, thin, BLACK)]);
    s.editor.undo(false);
    s.editor.undo(false);
    assert_eq!(flat(&s), whole);
    // One after the head is like the next, and one before the first keeps the line above.
    go(&mut s, 0);
    menu(&mut s, "Table", "Row below");
    assert_eq!(flat(&s)[..3], [whole[0], (thin, NONE, thin, NONE), (NONE, NONE, NONE, NONE)]);
    s.editor.undo(false);
    go(&mut s, 0);
    menu(&mut s, "Table", "Row above");
    assert_eq!((flat(&s)[0].0, flat(&s)[1].1), (BLACK, thin));
    s.editor.undo(false);
    go(&mut s, 0);
    menu(&mut s, "Table", "Take rows out");
    assert_eq!(flat(&s), [(BLACK, NONE, BLACK, NONE), whole[2]]);
    s.editor.undo(false);
    // Columns take the looks of the one beside; cells joined have the lines around them all, and are parted with them.
    go(&mut s, 5);
    menu(&mut s, "Table", "Column after");
    assert_eq!(all(&s).iter().map(|walls| walls.lines[BELOW]).collect::<Vec<_>>(), [thin, thin, thin, NONE, NONE, NONE, BLACK, BLACK, BLACK]);
    s.editor.undo(false);
    go(&mut s, 2);
    s.editor.go(Place { paragraph: 5, at: 0 }, true);
    menu(&mut s, "Table", "Join the cells selected");
    assert_eq!(all(&s)[2].lines, [thin, NONE, BLACK, NONE]);
    menu(&mut s, "Table", "Part the cell again");
    assert_eq!(all(&s)[2..].iter().map(|walls| (walls.lines[ABOVE], walls.lines[BELOW])).filter(|(above, below)| *above != NONE && *above != thin && *above != BLACK || *below != NONE && *below != BLACK).count(), 0);
    // A copy looks as the table does.
    let mut s = open(&text);
    let was = all(&s);
    s.key(letter('a', MOD_CTRL));
    s.key(letter('c', MOD_CTRL));
    s.editor.go(s.editor.end(), false);
    s.key(letter('v', MOD_CTRL));
    assert!(all(&s).ends_with(&was[..5]) || all(&s).windows(6).filter(|six| *six == &was[..]).count() == 2, "{:?}", said(&s));
}

/// The rows of tables on each page.
fn bands(document: &Document) -> Vec<Vec<Band>> { paged(document).into_iter().map(|page| page.into_iter().filter_map(|(_, piece)| if let What::Rows(band) = piece.what { Some(*band) } else { None }).collect()).collect() }
fn near(a: i32, b: i32) -> bool { (a - b).abs() <= POINT / 8 }

#[test]
fn pages_show_it() {
    let s = open(TABLE);
    assert!(bands(&s.editor.document)[0].iter().all(|band| band.lines.is_none() && band.ruled().count() == 0), "a table without a word has the usual lines");
    let s = open(&own("::: table lines=none\n::: row head\n::: cell line-below=1pt,#000000 height=20mm\na\n::: cell line-below=1pt,#000000 stands=middle background=#102030\nb\n::: row\n::: cell stands=bottom height=exactly-15mm\nc\n::: cell room=5,5,5,5mm\nd\n::: row\n::: cell height=exactly-1mm\nwords that need more than a millimetre\n::: cell\n\n:::\n"));
    let rows = &bands(&s.editor.document)[0];
    let high: Vec<i32> = rows.iter().map(|band| band.high()).collect();
    assert!(near(high[0], long(200)) && near(high[1], long(150)), "{high:?}");
    // A row that is too low for its words is as high as these are, without room.
    assert!(high[2] > long(30) && high[2] < long(70), "{high:?}");
    let top = |row: usize, cell: usize| rows[row].cells[cell].placed().next().unwrap().0;
    let own = |row: usize, cell: usize| rows[row].cells[cell].pieces.iter().map(|piece| piece.high).sum::<i32>();
    assert!(near(top(0, 0), 3 * POINT) && near(top(0, 1) * 2, high[0] - own(0, 1)) && near(top(1, 0), high[1] - own(1, 0) - 3 * POINT), "{} {} {}", top(0, 0), top(0, 1), top(1, 0));
    // The room at the left moves the words.
    let from = |row: usize, cell: usize| { let cell = &rows[row].cells[cell]; let What::Line { x, .. } = cell.pieces[0].what else { panic!() }; x - cell.x };
    assert!(near(from(1, 1), long(50)) && near(from(1, 0), long(19)) && near(top(1, 1), long(50)), "{} {} {}", from(1, 1), from(1, 0), top(1, 1));
    assert_eq!(rows[0].cells.iter().map(|cell| cell.behind).collect::<Vec<_>>(), [Some(0xF2_F2F2), Some(0x10_2030)]);
    let seen = |band: &Band| band.ruled().filter(|(_, line)| line.thick > 0).collect::<Vec<_>>();
    let wide = rows[0].cells[1].x + rows[0].cells[1].wide;
    assert_eq!(seen(&rows[0]), [([0, high[0], wide, high[0]], BLACK)]);
    assert_eq!(seen(&rows[1]), [([0, 0, wide, 0], BLACK)]);
}

#[test]
fn rows_go_over_pages_with_their_lines() {
    let many = (0..150).map(|nth| format!("line {nth}")).collect::<Vec<_>>().join("\n\n");
    let s = open(&own(&format!("::: table\n::: row\n::: cell lines=2pt,#c00000\n{many}\n::: cell lines=2pt,#c00000\nb\n::: row\n::: cell\nc\n::: cell\nd\n:::\n")));
    let pages = bands(&s.editor.document);
    assert!(pages.len() > 2, "{}", pages.len());
    let red = Stroke { thick: 16, drawn: Drawn::Solid, ink: [0xC0, 0, 0] };
    for (nth, page) in pages.iter().enumerate() {
        let band = &page[0];
        let (high, wide) = (band.high(), band.cells.iter().map(|cell| cell.x + cell.wide).max().unwrap());
        let lines: Vec<([i32; 4], Stroke)> = band.ruled().collect();
        // Each part has a line above and below, and those at its sides go all along it.
        for line in [[0, 0, wide, 0], [0, high, wide, high], [0, 0, 0, high], [wide, 0, wide, high]] { assert!(lines.contains(&(line, red)), "page {nth}: {line:?} of {lines:?}"); }
    }
    assert!(pages.last().unwrap().iter().any(|band| band.ruled().any(|(_, line)| line == USUAL)));
    // A row that is to be high goes over whole; one higher than a page is as high as there is room below its words.
    let s = open(&own("::: table\n::: row\n::: cell height=150mm\na\n::: row\n::: cell height=150mm\nb\n::: row\n::: cell height=400mm\nc\n:::\n"));
    let high: Vec<Vec<i32>> = bands(&s.editor.document).iter().map(|page| page.iter().map(Band::high).collect()).collect();
    assert!(high.len() == 2 && high[0].len() == 1 && high[1].len() == 2 && near(high[0][0], long(1500)) && near(high[1][0], long(1500)) && high[1][1] > long(1000), "{high:?}");
}

#[test]
fn a_web_page_of_ours_keeps_it() {
    let text = own("::: table lines=none\n::: row head\n::: cell line-below=1.5pt,double,#c00000 height=10mm background=#102030\na\n::: cell background=none stands=middle\nb\n::: row\n::: cell stands=bottom height=exactly-6mm room=1,2,3,4mm\nc\n::: cell line-right=0.5pt,dotted,#000000\nd\n:::\n");
    let s = open(&text);
    let page = hypertext::page(&s.editor.document, "t", &|from| from.into()).text;
    for words in ["border-bottom:4.5pt double #c00000", "background:#102030;color:#fff", "vertical-align:middle", "height:10mm", "padding:1mm 2mm 3mm 4mm", "border-right:0.5pt dotted #000000", "data-write=\"lines=none"] { assert!(page.contains(words), "{words}: {page}"); }
    let again = web::read(&page).unwrap();
    let looks = |document: &Document| (0..document.paragraphs.len()).filter(|&nth| matches!(document.paragraphs[nth].within.last(), Some(Frame::Cell(_)))).map(|nth| (walls(document, nth), document.paragraphs[nth].rich.runs.iter().map(|run| run.look.colour).collect::<Vec<_>>())).collect::<Vec<_>>();
    assert_eq!(looks(&again), looks(&s.editor.document));
}
