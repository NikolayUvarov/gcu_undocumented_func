//! Host tests of `write`'s screen (258-APP-0339): what is drawn of a document and where its text is on the screen, moves along
//! the rows, menus, dialogs, searches, files, the mouse; and any keys and presses on screens of any size.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/write_screen_host.rs -o <out> && <out>
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;

#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/cff.rs"]
mod cff;
#[path = "../libmind/src/charset.rs"]
mod charset;
#[path = "../libmind/src/chooser.rs"]
mod chooser;
#[path = "../libmind/src/form.rs"]
mod form;
#[path = "../libmind/src/fs/volumes.rs"]
mod fs;
#[path = "../libmind/src/html.rs"]
mod html;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/keys.rs"]
mod keys;
#[path = "../libmind/src/opentype.rs"]
mod opentype;
#[path = "../libmind/src/path.rs"]
mod path;
#[path = "../libmind/src/regex.rs"]
mod regex;
#[path = "../libmind/src/shape.rs"]
mod shape;
#[path = "../libmind/src/tui/mod.rs"]
mod tui;
#[path = "../libmind/src/util.rs"]
mod util;
#[path = "../write/src/attributes.rs"]
mod attributes;
#[path = "../write/src/blocks.rs"]
mod blocks;
#[path = "../write/src/clip.rs"]
mod clip;
#[path = "../write/src/containers.rs"]
mod containers;
#[path = "../write/src/doc.rs"]
mod doc;
#[path = "../write/src/editing.rs"]
mod editing;
#[path = "../write/src/files.rs"]
mod files;
#[path = "../write/src/find.rs"]
mod find;
#[path = "../write/src/hypertext.rs"]
mod hypertext;
#[path = "../write/src/inline.rs"]
mod inline;
#[path = "../write/src/layers.rs"]
mod layers;
#[path = "../write/src/rows.rs"]
mod rows;
#[path = "../write/src/screen.rs"]
mod screen;
#[path = "../write/src/settled.rs"]
mod settled;
#[path = "../write/src/tables.rs"]
mod tables;
#[path = "../write/src/view.rs"]
mod view;
#[path = "../write/src/writing.rs"]
mod writing;
const CLIPBOARD: usize = 65536;

use abi::*;
use doc::*;
use editing::Place;
use keys::{event, Key};
use screen::{File, Outcome, Screen};
use tui::{Cell as Shown, Grid, CLASSIC};

fn open(text: &str) -> Screen {
    let mut screen = Screen::new(Document::default());
    screen.root = "ram:".into();
    let (document, _) = files::read(text.as_bytes()).unwrap();
    screen.opened(document, File { path: "ram:a.md".into(), read_only: false }, String::new());
    draw(&mut screen, 80, 25);
    screen
}
fn draw(screen: &mut Screen, cols: usize, rows: usize) -> (Vec<String>, Vec<Shown>, Option<(usize, usize)>) {
    let mut cells = vec![Shown::BLANK; cols * rows];
    let cursor = { let mut grid = Grid::new(&mut cells, cols, rows); screen.draw(&mut grid, &CLASSIC) };
    (cells.chunks(cols).map(|row| row.iter().map(|cell| cell.ch).collect()).collect(), cells, cursor)
}
fn show(screen: &mut Screen, cols: usize, rows: usize) { for line in draw(screen, cols, rows).0 { println!("{}|", line); } }

fn key(code: u16, mods: u8) -> Key { Key(event(code, 0, mods)) }
fn letter(c: char, mods: u8) -> Key { Key(event(0, c as u32, mods)) }
fn press(screen: &mut Screen, code: u16) -> Outcome { screen.key(key(code, 0)) }
fn f(n: u16) -> u16 { KEY_F1 + n - 1 }
/// Types a text; `\n` is Enter, `\t` Tab.
fn typed(screen: &mut Screen, text: &str) { for c in text.chars() { match c { '\n' => screen.key(key(KEY_ENTER, 0)), '\t' => screen.key(key(KEY_TAB, 0)), c => screen.key(letter(c, 0)) }; } }
fn text(screen: &Screen) -> String { writing::piece(&screen.editor.document) }
fn chosen(screen: &Screen) -> String { screen.editor.taken().map_or(String::new(), |taken| clip::plain(&taken)) }
/// An item of a menu by the beginning of its name.
fn menu(screen: &mut Screen, title: &str, item: &str) -> Outcome {
    press(screen, f(9));
    let of = screen.menu.titles.iter().position(|name| *name == title).unwrap();
    for _ in 0..of { press(screen, KEY_RIGHT); }
    for _ in 0..screen.menu.items[of].iter().position(|name| name.starts_with(item)).unwrap_or_else(|| panic!("no {item}")) { press(screen, KEY_DOWN); }
    press(screen, KEY_ENTER)
}
/// The rows of the page without what is beside it.
fn page(screen: &mut Screen, cols: usize, rows: usize) -> Vec<String> { draw(screen, cols, rows).0[1..rows - 2].iter().map(|row| row.trim_end().to_string()).collect() }

const LETTER: &str = "---\nwrite: 1\n---\n{.title}\nA letter\n\n# What was done\n\nThis is a **bold** word and *a slanted one*, `some code`, ~~gone~~ and [a link](https://example.org). A paragraph long enough to go on for a while.\n\n- first\n  - nested\n    1. one\n    2. two\n- [ ] to do\n- [x] done\n\n> A quote of a few words,\n> on two lines.\n>\n> - with a list\n\n```rust\nfn main() {\n\n    println!();\n}\n```\n\n| Name | Price |\n|---|---:|\n| Tea | 2.50 |\n| Milk from far away | 1.20 |\n\n::: table\n::: row head\n::: cell across=2 align=center\nBoth\n::: row\n::: cell down=2\n- a list\n- in a cell\n::: cell\nA paragraph.\n\nAnd another.\n::: row\n::: cell\nBelow.\n:::\n\n---\n\n![a cat](cat.png) and a note[^1].\n\n{align=right page-break}\nTo the right.\n\n[^1]: The words of the note.\n";

#[test]
fn a_document_is_drawn_as_a_page() {
    let mut s = open(LETTER);
    // Opened after what the file says of itself.
    let wanted = "
 T   A letter
     ═════════════════════════════════════════════════════

 H1  What was done
     ─────────────────────────────────────────────────────

     This is a bold word and a slanted one, some code,
     gone and a link. A paragraph long enough to go on for
     a while.

     • first
       ○ nested
         1. one
         2. two
     [ ] to do
     [x] done

     │ A quote of a few words, on two lines.
     │
     │ • with a list

     fn main() {                                     rust

         println!();
     }

     ┌────────────────────┬───────┐
     │ Name               │ Price │
     ├────────────────────┼───────┤
     │ Tea                │  2.50 │
     │ Milk from far away │  1.20 │
     └────────────────────┴───────┘

     ┌────────────────────────────┐
     │            Both            │
     ├─────────────┬──────────────┤
     │ • a list    │ A paragraph. │
     │ • in a cell │              │
     │             │ And another. │
     │             ├──────────────┤
     │             │ Below.       │
     └─────────────┴──────────────┘

     ─────────────────────────────────────────────────────

     [image: a cat] and a note[1].

     ····················· new page ······················
                                             To the right.

     [1] The words of the note.";
    let got = page(&mut s, 64, 60).join("\n");
    assert!(got.trim_end().starts_with(wanted.trim_start_matches('\n')), "{got}");
    // Looks are told by colours: a word that is bold has another one, and a chosen one its own.
    let mut s = open("---\nwrite: 1\n---\na **b** [c]{color=#c00000} [d]{background=#ffff00} e");
    let (_, cells, cursor) = draw(&mut s, 80, 25);
    let row = &cells[80..160];
    let of = |c: char| row.iter().find(|cell| cell.ch == c).unwrap().style;
    assert_eq!(cursor, Some((5, 1)));
    assert!(of('b').fg != of('a').fg && of('e') == of('a') && of('c').fg == 0xC00000 && of('d').bg == 0xFFFF00);
}

/// Every place of a text is on one row, and a press there gives the same place again.
#[test]
fn every_place_is_somewhere_on_the_page() {
    let hard = "Spaces   at the edge of a row, a-hyphen, averylongwordthatisputinrowsasitstandsbecauseitfitsnowhere, e\u{301}x and\\\na line's end\\\n\\\ntwo.\n\n```\n\n\nlong line of code that is cut where the row ends, not at a word\n\n```\n\n&nbsp;\n\n* a\n\n  b\n";
    for text in [LETTER, hard] {
        for width in [8, 11, 17, 30, 53, 80, 200] {
            let mut s = open(text);
            s.view.fit(&s.editor, width, 30);
            let document = s.editor.document.clone();
            let mut before = ((0, 0), 0);
            for (nth, paragraph) in document.paragraphs.iter().enumerate() {
                let places = (0..=paragraph.text().len()).filter(|&at| paragraph.text().is_char_boundary(at));
                for at in places {
                    // A mark over a letter stands where the letter does.
                    if paragraph.text()[at..].starts_with('\u{301}') { continue; }
                    let ((block, row), x) = s.view.row_of(&document, Place { paragraph: nth, at });
                    let laid = s.view.block(&document, block);
                    let cells = &laid.rows[row];
                    let on: Vec<usize> = laid.rows.iter().enumerate().filter(|(_, row)| row.cell_of(nth, at).is_some()).map(|(row, _)| row).collect();
                    // A picture's words can be on several.
                    assert!(on.first() == Some(&row) && (on.len() == 1 || paragraph.text()[at..].starts_with(OBJECT)), "{width}: {nth}:{at} of {:?} on {on:?}", paragraph.text());
                    let back = cells.place_of(x);
                    // Spaces past the edge are all at it.
                    let past = paragraph.text()[at..].starts_with(' ') && x >= cells.parts.iter().find(|part| part.paragraph == nth && !part.below).map_or(0, |part| part.x + part.count);
                    assert!(back == Some((nth, at)) || past, "{width}: {nth}:{at} at row {row} cell {x} gives {back:?} of {:?}", paragraph.text());
                    assert!((block, row) >= before.0 || laid.rows[row].parts.len() > 1 || document.paragraphs[nth].within.iter().any(|frame| matches!(frame, Frame::Cell(_))), "{width}: {nth}:{at}");
                    before = ((block, row), x);
                }
            }
        }
    }
}

#[test]
fn the_cursor_goes_along_the_rows() {
    let mut s = open("one two three four five six seven eight nine ten eleven twelve\n\nshort\n\n| a | b |\n|---|---|\n| c | long words of a cell that take three rows of it |\n\nend");
    draw(&mut s, 40, 25);
    // By the cells above and below, also over a shorter row.
    for _ in 0..20 { press(&mut s, KEY_RIGHT); }
    press(&mut s, KEY_DOWN);
    assert_eq!(s.editor.cursor(), Place { paragraph: 0, at: 54 });
    press(&mut s, KEY_DOWN);
    assert_eq!(s.editor.cursor(), Place { paragraph: 1, at: 5 });
    press(&mut s, KEY_UP);
    assert_eq!(s.editor.cursor().at, 54);
    // Home and End are the row's, with Ctrl the document's.
    press(&mut s, KEY_HOME);
    assert_eq!(s.editor.cursor().at, 34);
    press(&mut s, KEY_UP);
    press(&mut s, KEY_END);
    assert_eq!(s.editor.cursor().at, 33);
    s.key(key(KEY_END, MOD_CTRL));
    assert_eq!(s.editor.cursor(), s.editor.end());
    s.key(key(KEY_HOME, MOD_CTRL));
    assert_eq!(s.editor.cursor(), Place::default());
    // Through a table: rows where the cell has no words are passed.
    s.editor.go(Place { paragraph: 4, at: 0 }, false);
    press(&mut s, KEY_DOWN);
    assert_eq!(s.editor.cursor(), Place { paragraph: 6, at: 2 });
    press(&mut s, KEY_UP);
    assert_eq!(s.editor.cursor().paragraph, 4);
    // What is selected on the way.
    s.key(key(KEY_HOME, MOD_CTRL));
    s.key(key(KEY_RIGHT, MOD_SHIFT | MOD_CTRL));
    assert_eq!(chosen(&s).trim(), "one");
    press(&mut s, KEY_LEFT);
    assert_eq!((s.editor.selection(), s.editor.cursor().at), (None, 0));
    // A long text goes by pages, and the page comes back to where it was.
    let mut s = open(&(1..=200).map(|n| format!("Paragraph {n}\n\n")).collect::<String>());
    for turned in 1..=3 {
        press(&mut s, KEY_PAGE_DOWN);
        let at = draw(&mut s, 80, 25).2.unwrap().1;
        // An empty row that the page ends on is passed, so the cursor may come a row lower.
        assert!(at <= turned + 1 && s.view.top.0 >= turned * 10, "page {turned} begins at {:?}, the cursor is on row {at}", s.view.top);
    }
    let there = s.editor.cursor().paragraph;
    assert!((28..=33).contains(&there), "{there}");
    for _ in 0..3 { press(&mut s, KEY_PAGE_UP); draw(&mut s, 80, 25); }
    assert_eq!((s.editor.cursor(), s.view.top), (Place::default(), (0, 0)));
    // The wheel leaves the cursor, a key comes back to it.
    s.pointer(10, 10, 0, 10);
    assert!(draw(&mut s, 80, 25).2.is_none() && s.view.top.0 > 10);
    press(&mut s, KEY_RIGHT);
    assert!(draw(&mut s, 80, 25).2.is_some() && s.view.top == (0, 0));
}

#[test]
fn a_document_is_typed_with_keys_and_menus() {
    let mut s = Screen::new(Document::default());
    draw(&mut s, 80, 25);
    typed(&mut s, "# Garden\nWe ");
    s.key(letter('b', MOD_CTRL));
    typed(&mut s, "dug");
    s.key(letter('b', MOD_CTRL));
    typed(&mut s, " and planted.\n- roses\n\tred\n\n\nEnd");
    assert_eq!(text(&s), "# Garden\n\nWe **dug** and planted.\n\n- roses\n  - red\n\nEnd\n");
    // Kinds by keys and by the list.
    s.key(letter('2', MOD_CTRL));
    assert!(s.status().contains("KIND=Heading 2"), "{}", s.status());
    press(&mut s, f(6));
    assert!(s.status().contains("DIALOG=KINDS"));
    press(&mut s, KEY_HOME);
    press(&mut s, KEY_ENTER);
    assert!(s.status().contains("KIND=Text"), "{}", s.status());
    // A table by the menu; Tab goes from cell to cell, and makes a row after the last one.
    menu(&mut s, "Table", "New table");
    typed(&mut s, "\x08");
    s.key(key(KEY_BACKSPACE, 0));
    typed(&mut s, "2\n");
    typed(&mut s, "a\tb\tc\td\te\tf\tg");
    assert!(text(&s).contains("| a | b |\n| --- | --- |\n| c | d |\n| e | f |\n| g | |") || text(&s).contains("| g |  |"), "{}", text(&s));
    assert!(s.status().contains("cell A4 of 2 by 4"), "{}", s.status());
    // The looks' dialog: what is ticked is put on, the rest is left.
    s.editor.go(Place { paragraph: 1, at: 3 }, false);
    for _ in 0..3 { s.key(key(KEY_RIGHT, MOD_SHIFT)); }
    press(&mut s, f(2));
    assert!(draw(&mut s, 80, 25).0.iter().any(|row| row.contains("[x] Bold")));
    for _ in 0..2 { press(&mut s, KEY_DOWN); }
    typed(&mut s, " ");
    for _ in 0..5 { press(&mut s, KEY_DOWN); }
    typed(&mut s, "r\n");
    assert!(s.status().contains("LOOK=bold, underlined, red"), "{}", s.status());
    s.key(letter(' ', MOD_CTRL));
    assert!(!s.status().contains("LOOK="), "{}", s.status());
    // A link, followed; a heading in this document.
    press(&mut s, f(8));
    typed(&mut s, "#garden\n");
    assert!(s.status().contains("LOOK=link "), "{}", s.status());
    assert!(draw(&mut s, 80, 25).0[23].contains("link to #garden") && !s.status().contains("garden"));
    press(&mut s, f(11));
    assert_eq!(s.editor.cursor(), Place::default());
    // The headings.
    press(&mut s, f(5));
    assert!(s.status().contains("DIALOG=HEADINGS"));
    press(&mut s, KEY_ESC);
    // A note, and back to its mark.
    press(&mut s, KEY_END);
    s.key(letter('n', MOD_ALT));
    typed(&mut s, "said so");
    assert!(s.status().contains("in note 1"), "{}", s.status());
    press(&mut s, f(11));
    assert_eq!(s.editor.cursor().paragraph, 0);
    // All of it is taken back.
    for _ in 0..200 { s.key(letter('u', MOD_CTRL)); }
    assert!(s.status().contains("WRONG=There is nothing to undo") && !s.editor.modified() && text(&s).trim().is_empty(), "{}", s.status());
    // Words are counted.
    typed(&mut s, "It's a well-known thing");
    menu(&mut s, "Edit", "Count");
    assert!(draw(&mut s, 80, 25).0.iter().any(|row| row.contains("The document: 4 words, 23 characters, 1 paragraphs")));
}

#[test]
fn words_are_found_and_replaced() {
    let find = |s: &mut Screen, words: &str| { press(s, f(7)); for _ in 0..40 { s.key(key(KEY_BACKSPACE, 0)); } typed(s, words); press(s, KEY_ENTER) };
    let mut s = open("One tea,\ntwo **teas**.\n\n> Tea[^1] here\n\n[^1]: no tea\n");
    find(&mut s, "tea");
    assert_eq!((s.editor.cursor(), chosen(&s).as_str()), (Place { paragraph: 0, at: 7 }, "tea"));
    let mut seen = Vec::new();
    for _ in 0..4 { s.key(key(f(7), MOD_SHIFT)); seen.push((s.editor.cursor().paragraph, s.editor.cursor().at)); }
    assert_eq!(seen, [(0, 16), (1, 3), (2, 6), (0, 7)]);
    assert!(s.status().contains("SAID=Found from the beginning on"));
    s.key(key(f(7), MOD_ALT));
    assert!(s.status().contains("SAID=Found from the end on") && s.editor.cursor().paragraph == 2);
    // Over the end of a line of the file, which is a space here.
    find(&mut s, "tea, two");
    assert_eq!(chosen(&s), "tea, two");
    find(&mut s, "coffee");
    assert!(s.status().contains("WRONG=It is not in the document"), "{}", s.status());
    // One by one.
    s.editor.go(Place::default(), false);
    s.key(key(f(7), MOD_CTRL));
    for _ in 0..40 { s.key(key(KEY_BACKSPACE, 0)); }
    typed(&mut s, "tea");
    press(&mut s, KEY_DOWN);
    typed(&mut s, "coffee\n");
    assert!(s.status().contains("DIALOG=REPLACE") && draw(&mut s, 80, 25).0[23].contains("Replace this?"), "{}", s.status());
    typed(&mut s, "yny");
    assert_eq!(chosen(&s), "tea");
    press(&mut s, KEY_ESC);
    assert_eq!(text(&s), "One coffee,\ntwo **teas**.\n\n> coffee[^1] here\n\n[^1]: no tea\n");
    for _ in 0..2 { s.key(letter('u', MOD_CTRL)); }
    // All at once is one step, and a word has the look of what it replaces.
    s.key(key(f(7), MOD_CTRL));
    for _ in 0..4 { press(&mut s, KEY_DOWN); }
    typed(&mut s, " ");
    press(&mut s, KEY_DOWN);
    typed(&mut s, " ");
    press(&mut s, KEY_UP);
    press(&mut s, KEY_UP);
    press(&mut s, KEY_UP);
    press(&mut s, KEY_UP);
    for _ in 0..10 { s.key(key(KEY_BACKSPACE, 0)); }
    typed(&mut s, "<$0>\n");
    assert!(s.status().contains("SAID=Replaced 4"), "{}", s.status());
    assert_eq!(text(&s), "One \\<tea>,\ntwo **\\<tea>s**.\n\n> \\<Tea>[^1] here\n\n[^1]: no \\<tea>\n");
    s.key(letter('u', MOD_CTRL));
    assert_eq!(text(&s), "One tea,\ntwo **teas**.\n\n> Tea[^1] here\n\n[^1]: no tea\n");
}

#[test]
fn copies_go_through_the_clipboard() {
    let mut s = open("A **bold** word\n\n- one\n- two\n");
    s.system = true;
    s.editor.select_all();
    let Outcome::Copy(words) = s.key(letter('c', MOD_CTRL)) else { panic!() };
    assert_eq!(words, "A bold word\n- one\n- two");
    s.key(key(KEY_END, MOD_CTRL));
    press(&mut s, KEY_ENTER);
    press(&mut s, KEY_ENTER);
    // The clipboard still has it: with its looks.
    assert_eq!(s.key(letter('v', MOD_CTRL)), Outcome::Paste);
    s.pasted(Some(&words));
    assert_eq!(text(&s), "A **bold** word\n\n- one\n- two\n\nA **bold** word\n\n- one\n- two\n");
    // Somebody else's words.
    s.key(letter('v', MOD_CTRL));
    s.pasted(Some("**x**\ny"));
    assert!(text(&s).ends_with("two\\*\\*x\\*\\*\n- y\n") || text(&s).contains("\\*\\*x\\*\\*"), "{}", text(&s));
    for _ in 0..2 { s.key(letter('u', MOD_CTRL)); }
    // Markdown both ways.
    s.editor.select_all();
    let Outcome::Copy(marked) = menu(&mut s, "Edit", "Copy as Markdown") else { panic!() };
    assert!(marked.starts_with("A **bold** word\n\n- one"), "{marked}");
    menu(&mut s, "Edit", "Paste as Markdown");
    s.pasted(Some("# H\n\n*i*"));
    assert_eq!(text(&s), "# H\n\n*i*\n");
    // Without a clipboard the copy is kept here.
    s.system = false;
    s.editor.select_all();
    assert_eq!(s.key(letter('x', MOD_CTRL)), Outcome::Redraw);
    // The last paragraph is still a heading, with nothing in it.
    assert_eq!(text(&s).trim(), "#");
    s.key(letter('v', MOD_CTRL));
    assert_eq!(text(&s), "# H\n\n*i*\n");
}

#[test]
fn files_are_opened_saved_and_asked_about() {
    let mut s = Screen::new(Document::default());
    s.root = "ram:docs".into();
    typed(&mut s, "Hello");
    // A new document asks for a name; the end is given to it.
    press(&mut s, f(4));
    assert!(s.status().contains("DIALOG=SAVEAS"));
    for _ in 0..40 { s.key(key(KEY_BACKSPACE, 0)); }
    typed(&mut s, "letter");
    assert_eq!(press(&mut s, KEY_ENTER), Outcome::Save { path: "ram:docs/letter.md".into(), sure: false });
    assert_eq!(s.bytes(), b"Hello\n");
    s.exists("ram:docs/letter.md".into());
    assert!(s.status().contains("DIALOG=OVERWRITE"));
    press(&mut s, KEY_LEFT);
    assert_eq!(press(&mut s, KEY_ENTER), Outcome::Save { path: "ram:docs/letter.md".into(), sure: true });
    assert_eq!(s.saved(Ok(6)), Outcome::Redraw);
    assert!(s.status().ends_with("FILE=ram:docs/letter.md SAID=Saved 6 bytes"), "{}", s.status());
    // Signs of our own are told of once.
    s.editor.select_all();
    s.key(letter('u', MOD_ALT));
    assert_eq!(press(&mut s, f(4)), Outcome::Save { path: "ram:docs/letter.md".into(), sure: true });
    assert_eq!(std::str::from_utf8(s.bytes()).unwrap(), "---\nwrite: 1\n---\n\n[Hello]{.underline}\n");
    s.saved(Ok(40));
    assert!(s.status().contains("write's own signs"), "{}", s.status());
    // Leaving a changed document asks; saving goes on with it.
    s.key(key(KEY_END, MOD_CTRL));
    typed(&mut s, "!");
    press(&mut s, f(10));
    assert!(s.status().contains("DIALOG=UNSAVED"));
    assert!(matches!(press(&mut s, KEY_ENTER), Outcome::Save { .. }));
    assert_eq!(s.saved(Err("the disk is full".into())), Outcome::Redraw);
    assert!(s.status().contains("WRONG=Not saved: the disk is full") && s.editor.modified());
    assert_eq!(s.closes(), Outcome::Redraw);
    assert!(matches!(press(&mut s, KEY_ENTER), Outcome::Save { .. }));
    assert_eq!(s.saved(Ok(41)), Outcome::Quit);
    // A link to another document opens it, after the question.
    s.editor.select_all();
    press(&mut s, f(8));
    typed(&mut s, "../notes/b.md#part\n");
    press(&mut s, f(11));
    assert!(s.status().contains("DIALOG=UNSAVED"));
    press(&mut s, KEY_RIGHT);
    assert_eq!(press(&mut s, KEY_ENTER), Outcome::Open("ram:notes/b.md".into()));
    // A page of it, which is not the document's own file.
    menu(&mut s, "File", "A copy as a web page");
    assert_eq!(press(&mut s, KEY_ENTER), Outcome::Save { path: "ram:docs/letter.html".into(), sure: false });
    assert!(s.bytes().starts_with(b"<!DOCTYPE html>"));
    s.saved(Ok(1));
    assert!(s.status().contains("FILE=ram:docs/letter.md SAID=A copy in letter.html"), "{}", s.status());
    // One that is read only is saved elsewhere.
    s.file.read_only = true;
    press(&mut s, f(4));
    assert!(s.status().contains("DIALOG=SAVEAS"));
    // What is no document is refused, a text in another encoding read.
    for (bytes, why) in [(&b"PK\x03\x04abc"[..], "archive"), (b"%PDF-1.7", "PDF"), (b"a\0b", "zero bytes"), (b"ab\xFFcd", "byte 3")] { let error = files::read(bytes).err().unwrap(); assert!(error.contains(why), "{error}"); }
    let (document, charset) = files::read(b"\xCF\xF0\xE8\xE2\xE5\xF2, \xEC\xE8\xF0! \xCF\xE8\xF1\xFC\xEC\xEE \xEE \xF1\xE0\xE4\xE5.").unwrap();
    assert_eq!((document.paragraphs[0].text(), charset), ("Привет, мир! Письмо о саде.", Some(charset::Charset::Windows1251)));
}

#[test]
fn the_mouse_puts_the_cursor_and_selects() {
    let mut s = open("One two three\n\n- [ ] box\n\n| a | b |\n|---|---|\n| c | d |\n");
    let at = |s: &mut Screen, words: &str| { let rows = draw(s, 80, 25).0; let y = rows.iter().position(|row| row.contains(words)).unwrap(); (rows[y].chars().collect::<Vec<_>>().windows(words.chars().count()).position(|part| part.iter().collect::<String>() == words).unwrap(), y) };
    let click = |s: &mut Screen, (x, y): (usize, usize)| { s.pointer(x, y, POINTER_LEFT, 0); s.pointer(x, y, 0, 0) };
    let two = at(&mut s, "two");
    click(&mut s, two);
    assert_eq!(s.editor.cursor(), Place { paragraph: 0, at: 4 });
    // One more press takes the word, a third one the paragraph.
    click(&mut s, two);
    assert_eq!(chosen(&s), "two");
    click(&mut s, two);
    assert_eq!(chosen(&s), "One two three");
    // A drag.
    s.pointer(two.0, two.1, POINTER_LEFT, 0);
    s.pointer(two.0 + 6, two.1, POINTER_LEFT, 0);
    s.pointer(two.0 + 6, two.1, 0, 0);
    assert_eq!(chosen(&s), "two th");
    // A box, a cell beside its words, and below the document's end.
    let there = at(&mut s, "[ ]");
    click(&mut s, (there.0 + 1, there.1));
    assert!(text(&s).contains("- [x] box") && s.editor.cursor().paragraph == 0, "{}", text(&s));
    let (x, y) = at(&mut s, "│ c │ d │");
    click(&mut s, (x + 7, y));
    assert_eq!(s.editor.cursor(), Place { paragraph: 5, at: 1 });
    click(&mut s, (30, 20));
    assert_eq!(s.editor.cursor(), s.editor.end());
    // The menu, the keys at the bottom, a dialog's buttons.
    click(&mut s, (10, 0));
    assert!(s.menu.open);
    click(&mut s, (60, 20));
    assert!(!s.menu.open);
    click(&mut s, (50, 24));
    assert!(s.status().contains("DIALOG=FORM"), "{}", s.status());
    let cancel = at(&mut s, "[ Cancel ]");
    click(&mut s, cancel);
    assert!(!s.waits());
    // The bar at the edge goes through a long document.
    let mut s = open(&"line\n\n".repeat(500));
    draw(&mut s, 80, 25);
    click(&mut s, (79, 22));
    assert!(draw(&mut s, 80, 25).2.is_none() && s.view.top.0 > 450, "{:?}", s.view.top);
    click(&mut s, (79, 1));
    assert_eq!(s.view.top.0, 0);
}

struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as usize % sides }
    fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T { &of[self.roll(of.len())] }
}

#[test]
fn any_keys_on_any_screen() {
    let rounds = std::env::var("MIND_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(400);
    let first = std::env::var("MIND_SEED").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    for seed in first..first + rounds {
        let mut dice = Dice((seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut s = open(*dice.one(&[LETTER, "", "a\n\nb"]));
        let mut size = (80, 25);
        let mut log: Vec<String> = Vec::new();
        for _ in 0..150 {
            if dice.roll(12) == 0 { size = (1 + dice.roll(120), 1 + dice.roll(50)); }
            let was = log.len();
            let outcome = match dice.roll(14) {
                0..=4 => { let c = *dice.one(&['a', ' ', 'я', '#', '-', '1', '.', '>', '[', ']', '*', 'e', '\u{301}', '.']); log.push(format!("{c:?}")); s.key(letter(c, 0)) }
                5 => { let (c, mods) = (*dice.one(&['b', 'i', 'u', 'y', 'x', 'c', 'v', 'a', 'k', 'l', 't', 'n', 's', '0', '2', ' ', 'q', 'f', 'o']), *dice.one(&[MOD_CTRL, MOD_ALT])); log.push(format!("{c:?}+{mods}")); s.key(letter(c, mods)) }
                6..=10 => { let (code, mods) = (KEY_ENTER + dice.roll(26) as u16, *dice.one(&[0, 0, 0, MOD_SHIFT, MOD_CTRL, MOD_ALT, MOD_SHIFT | MOD_CTRL])); log.push(format!("key {code}+{mods}")); s.key(key(code, mods)) }
                11 => { let (menu, y) = (dice.roll(7), dice.roll(16)); log.push(format!("menu {menu} {y}")); s.menu.open = true; s.menu.menu = menu; s.menu.item = y % s.menu.items[menu].len(); press(&mut s, KEY_ENTER) }
                _ => { let (x, y, buttons, wheel) = (dice.roll(size.0 + 2), dice.roll(size.1 + 2), dice.roll(2) as u8, if dice.roll(5) == 0 { dice.roll(7) as i32 - 3 } else { 0 }); log.push(format!("mouse {x},{y} {buttons} {wheel}")); s.pointer(x, y, buttons, wheel) }
            };
            // What the program does with it.
            match outcome {
                Outcome::Save { path, sure } => if !sure && dice.roll(3) == 0 { s.exists(path) } else { let bytes = s.bytes().len(); s.saved(if dice.roll(4) == 0 { Err("no".into()) } else { Ok(bytes) }); },
                Outcome::Paste => { let text = *dice.one(&[None, Some("x\ny"), Some("- z")]); s.pasted(text); }
                Outcome::List(dir) => s.listed(&dir, vec![chooser::Entry { name: "a.md".into(), dir: false }]),
                Outcome::Open(_) => s.refused("not there".into()),
                Outcome::Copy(_) | Outcome::Quit | Outcome::Redraw | Outcome::Ignored => {}
            }
            assert!(log.len() > was);
            let tell = |what: &str, s: &Screen| panic!("seed {seed} at {size:?}: {what}\n{}\n{}\n{}", log[log.len().saturating_sub(12)..].join(", "), s.status(), text(s));
            let (shown, _, cursor) = draw(&mut s, size.0, size.1);
            let tell = |what: &str, s: &Screen| tell(&format!("{what}\n{}", shown.join("|\n")), s);
            if let Some((x, y)) = cursor { if x >= size.0 || y >= size.1 { tell("the cursor is outside", &s); } }
            // Where nothing lies over the page and it goes along, the cursor is seen.
            if s.view.follow && !s.waits() && !s.menu.open && !s.status().contains("DIALOG=") && size.1 > 4 && size.0 > 12 && cursor.is_none() { tell("the cursor is not seen", &s); }
            if writing::write(&s.editor.document).lost.is_some() { tell("something is lost", &s); }
        }
        while s.editor.undo(false) {}
        draw(&mut s, size.0, size.1);
    }
}

/// How long it takes to open, draw and type in a large document.
#[test]
fn a_large_document_is_typed_in_at_once() {
    let part = "## A heading\n\nWords of a paragraph that is long enough to be put on two or three rows of the page, with **bold** ones.\n\n- one\n- two\n- three\n\n| a | b |\n|---|---|\n| c | d |\n\n";
    let count = std::env::var("MIND_SIZE").ok().and_then(|n| n.parse().ok()).unwrap_or(1 << 20) / part.len();
    let text = part.repeat(count);
    let clock = std::time::Instant::now();
    let mut s = open(&text);
    let opened = clock.elapsed();
    s.key(key(KEY_END, MOD_CTRL));
    draw(&mut s, 160, 50);
    let clock = std::time::Instant::now();
    for _ in 0..20 { typed(&mut s, "x"); draw(&mut s, 160, 50); }
    let letter = clock.elapsed() / 20;
    let clock = std::time::Instant::now();
    let peak = || std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().filter(|line| line.starts_with("VmHWM") || line.starts_with("VmRSS")).collect::<Vec<_>>().join(" ");
    let before = peak();
    let bytes = writing::write(&s.editor.document).text.len();
    println!("{before}, then {}", peak());
    println!("{} bytes, {} paragraphs: opened in {opened:?}, a letter in {letter:?}, {bytes} written in {:?}", text.len(), s.editor.document.paragraphs.len(), clock.elapsed());
    assert!(letter.as_millis() < 200, "a letter takes {letter:?}");
}

#[test]
#[ignore]
fn sizes() { println!("Paragraph {} Run {} Frame {} Thing {} Look {}", size_of::<Paragraph>(), size_of::<Run>(), size_of::<Frame>(), size_of::<Thing>(), size_of::<Look>()); }

#[test]
#[ignore]
fn shown() {
    let text = std::env::var("MIND_TEXT").ok().or_else(|| std::fs::read_to_string(std::env::var("MIND_FILE").ok()?).ok()).unwrap();
    let mut screen = open(&text);
    let of = |name: &str, usual: usize| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual);
    for _ in 0..of("MIND_DOWN", 0) { screen.key(Key(event(KEY_PAGE_DOWN, 0, 0))); draw(&mut screen, of("MIND_COLS", 80), of("MIND_ROWS", 60)); }
    show(&mut screen, of("MIND_COLS", 80), of("MIND_ROWS", 60));
    println!("{}", screen.status());
}
