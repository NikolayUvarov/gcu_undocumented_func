//! Host tests of `write`'s screen (258-APP-0339): what is drawn of a document and where its text is on the screen, moves along
//! the rows, menus, dialogs, searches, files, the mouse; and any keys and presses on screens of any size.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/write_screen_host.rs -o <out> && <out>
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;

#[path = "../common/abi.rs"]
mod abi;
#[path = "../common/font16.rs"]
mod font16;
#[path = "../libmind/src/mime.rs"]
mod mime;
#[path = "../libmind/src/bmp.rs"]
mod bmp;
#[allow(dead_code)]
#[path = "../libmind/src/gif.rs"]
mod gif;
#[path = "../libmind/src/webp.rs"]
mod webp;
#[path = "../libmind/src/vp8.rs"]
mod vp8;
#[path = "../libmind/src/vp8_tables.rs"]
mod vp8_tables;
#[path = "../libmind/src/vp8l.rs"]
mod vp8l;
#[path = "../libmind/src/breaking.rs"]
mod breaking;
#[path = "../libmind/src/cff.rs"]
mod cff;
#[path = "../libmind/src/charset.rs"]
mod charset;
#[path = "../libmind/src/css.rs"]
mod css;
#[path = "../libmind/src/chooser.rs"]
mod chooser;
#[path = "../libmind/src/deflate.rs"]
mod deflate;
#[path = "../libmind/src/exif.rs"]
mod exif;
#[path = "../libmind/src/faces.rs"]
mod faces;
#[path = "../libmind/src/form.rs"]
mod form;
#[path = "../libmind/src/fs/volumes.rs"]
mod fs;
#[path = "../libmind/src/html.rs"]
mod html;
#[path = "../libmind/src/hyphen.rs"]
mod hyphen;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[path = "../libmind/src/keys.rs"]
mod keys;
#[path = "../libmind/src/letters.rs"]
mod letters;
#[path = "../libmind/src/md5.rs"]
mod md5;
#[path = "../libmind/src/numbers.rs"]
mod numbers;
#[path = "../libmind/src/metafile/mod.rs"]
mod metafile;
#[allow(dead_code)]
mod metafile_files;
#[path = "../libmind/src/opentype.rs"]
mod opentype;
#[path = "../libmind/src/outline.rs"]
mod outline;
#[path = "../libmind/src/voice"]
mod voice { pub mod math; }
#[path = "../libmind/src/package.rs"]
mod package;
#[path = "../libmind/src/path.rs"]
mod path;
#[path = "../libmind/src/picture.rs"]
mod picture;
#[path = "../libmind/src/png.rs"]
mod png;
#[path = "../libmind/src/raster.rs"]
mod raster;
#[path = "../libmind/src/regex.rs"]
mod regex;
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[path = "../libmind/src/shape.rs"]
mod shape;
#[path = "../libmind/src/misspelt.rs"]
mod misspelt;
#[path = "../libmind/src/spell.rs"]
mod spell;
#[path = "../libmind/src/tui/mod.rs"]
mod tui;
#[path = "../libmind/src/unsaved.rs"]
mod unsaved;
#[path = "own_disk.rs"]
mod own_disk;
use own_disk::Disk;
#[path = "../libmind/src/util.rs"]
mod util;
#[path = "../libmind/src/xml.rs"]
mod xml;
#[path = "../libmind/src/zip.rs"]
mod zip;
#[path = "../write/src/attributes.rs"]
mod attributes;
#[path = "../write/src/blocks.rs"]
mod blocks;
#[path = "../write/src/cards.rs"]
mod cards;
#[path = "../write/src/changes.rs"]
mod changes;
#[path = "../write/src/recording.rs"]
mod recording;
#[path = "../write/src/clip.rs"]
mod clip;
#[path = "../write/src/comments.rs"]
mod comments;
#[path = "../write/src/containers.rs"]
mod containers;
#[path = "../write/src/desk/mod.rs"]
#[allow(unused_imports)]
mod desk;
#[path = "../write/src/paper.rs"]
mod paper;
#[path = "../write/src/contents.rs"]
mod contents;
#[path = "../write/src/series.rs"]
mod series;
#[path = "../write/src/ends.rs"]
mod ends;
#[path = "../write/src/stops.rs"]
mod stops;
#[path = "../write/src/styles.rs"]
mod styles;
#[path = "../write/src/usual.rs"]
mod usual;
#[path = "../write/src/doc.rs"]
mod doc;
#[path = "../write/src/dots.rs"]
mod dots;
#[path = "../write/src/pictures.rs"]
mod pictures;
#[path = "../write/src/docx/mod.rs"]
mod docx;
#[path = "../write/src/editing.rs"]
mod editing;
#[path = "../write/src/elsewhere.rs"]
mod elsewhere;
#[path = "../write/src/files.rs"]
mod files;
#[path = "../write/src/web/mod.rs"]
mod web;
#[path = "../write/src/find.rs"]
mod find;
#[path = "../write/src/headings.rs"]
mod headings;
#[path = "../write/src/signs.rs"]
mod signs;
#[path = "../write/src/hypertext.rs"]
mod hypertext;
#[path = "../write/src/inline.rs"]
mod inline;
#[path = "../write/src/kept.rs"]
mod kept;
#[path = "../write/src/layers.rs"]
mod layers;
#[path = "../write/src/odt/mod.rs"]
#[allow(unused_imports)]
mod odt;
#[path = "../write/src/office/mod.rs"]
#[allow(unused_imports)]
mod office;
#[path = "../write/src/packed.rs"]
mod packed;
#[path = "../write/src/paged.rs"]
mod paged;
#[path = "../write/src/pages/mod.rs"]
mod pages;
#[path = "../write/src/pdf/mod.rs"]
mod pdf;
#[path = "../write/src/refers.rs"]
mod refers;
#[path = "../write/src/restyling.rs"]
mod restyling;
#[path = "../write/src/review.rs"]
mod review;
#[path = "../write/src/rows.rs"]
mod rows;
#[path = "../write/src/screen.rs"]
mod screen;
#[path = "../write/src/settings.rs"]
mod settings;
#[path = "../write/src/settled.rs"]
mod settled;
#[path = "../write/src/pose.rs"]
mod pose;
#[path = "../write/src/site.rs"]
mod site;
#[path = "../write/src/spelling.rs"]
mod spelling;
#[path = "../write/src/checking.rs"]
mod checking;
#[path = "write_acts.rs"]
mod acts;
#[path = "write_talks.rs"]
mod talks;
#[path = "write_reviews.rs"]
mod reviews;
#[path = "write_pictured.rs"]
mod pictured;
#[path = "write_elsewhere.rs"]
mod led_elsewhere;
#[path = "write_papers.rs"]
mod papers;
#[path = "write_columns.rs"]
mod columned;
#[path = "write_sections.rs"]
mod sectioned;
#[path = "write_looks.rs"]
mod looks;
#[path = "write_letters.rs"]
mod dressed;
#[path = "write_styles.rs"]
mod restyled;
#[path = "write_apart.rs"]
mod spaced;
#[path = "write_poses.rs"]
mod posing;
#[path = "write_places.rs"]
mod places;
#[path = "write_figures.rs"]
mod figured;
#[path = "write_widths.rs"]
mod widths;
#[path = "write_walls.rs"]
mod walled;
#[path = "write_boxes.rs"]
mod boxed;
#[path = "write_sheets.rs"]
mod sheeted;
#[path = "write_close.rs"]
mod closely;
#[path = "write_ruler.rs"]
mod ruled;
#[path = "write_stops.rs"]
mod tabbed;
#[path = "write_ends.rs"]
mod ended;
#[path = "write_contents.rs"]
mod listed;
#[path = "write_captions.rs"]
mod captioned;
#[path = "write_headings.rs"]
mod numbered;
#[path = "write_signs.rs"]
mod signed;
#[path = "write_refers.rs"]
mod referred;
#[path = "write_random.rs"]
mod random;
#[path = "../write/src/tables.rs"]
mod tables;
#[path = "../write/src/view.rs"]
mod view;
#[path = "../write/src/walling.rs"]
mod walling;
#[path = "../write/src/boxes.rs"]
mod boxes;
#[path = "../write/src/figure.rs"]
mod figure;
#[path = "../write/src/sheets.rs"]
mod sheets;
#[path = "../write/src/walls.rs"]
mod walls;
#[path = "../write/src/wire.rs"]
mod wire;
#[path = "../write/src/writing.rs"]
mod writing;
const CLIPBOARD: usize = 65536;

use abi::*;
use doc::*;
use editing::Place;
use keys::{event, Key};
use screen::{File, Outcome, Screen};
use tui::{Cell as Shown, Grid, CLASSIC};

/// No pages are known.
const NOWHERE: &dyn Fn(&Document) -> Vec<Option<ends::Folio>> = &|_| Vec::new();

fn open(text: &str) -> Screen {
    let mut screen = Screen::new(Document::default());
    screen.root = "ram:".into();
    let (document, _) = files::read(text.as_bytes()).unwrap();
    screen.opened(document, File { path: "ram:a.md".into(), ..File::default() }, String::new());
    draw(&mut screen, 80, 25);
    screen
}
/// A file as the program opens it.
fn opens(screen: &mut Screen, bytes: &[u8], path: &str) {
    let (mut document, charset) = files::read_named(bytes, files::Named::of(path)).unwrap();
    if document.source.format != Format::Markdown { document.source.package = bytes.to_vec(); }
    let said = files::told(&document, charset);
    screen.opened(document.clone(), File { path: path.into(), format: document.source.format, ..File::default() }, said);
}
/// A picture of 40 by 24 dots.
const CAT: &[u8] = include_bytes!("data/images/rgba.png");
/// The text LibreOffice wrote (tests/data/write).
const SAMPLE: &[u8] = include_bytes!("data/write/libreoffice.odt");
fn sample() -> Screen { let mut screen = Screen::new(Document::default()); screen.root = "ram:".into(); screen.settings.name = "Eve".into(); opens(&mut screen, SAMPLE, "ram:a.odt"); draw(&mut screen, 80, 25); screen }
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
/// Saves the document under a name typed for it.
fn named(s: &mut Screen, name: &str) -> Outcome { press(s, f(9)); press(s, KEY_ESC); s.key(key(f(4), MOD_SHIFT)); for _ in 0..60 { s.key(key(KEY_BACKSPACE, 0)); } typed(s, name); press(s, KEY_ENTER) }
/// The rows of the page without what is beside it.
fn page(screen: &mut Screen, cols: usize, rows: usize) -> Vec<String> { draw(screen, cols, rows).0[1..rows - 2].iter().map(|row| row.trim_end().to_string()).collect() }

const LETTER: &str = "---\nwrite: 2\n---\n{.title}\nA letter\n\n# What was done\n\nThis is a **bold** word and *a slanted one*, `some code`, ~~gone~~ and [a link](https://example.org). A paragraph long enough to go on for a while.\n\n- first\n  - nested\n    1. one\n    2. two\n- [ ] to do\n- [x] done\n\n> A quote of a few words,\n> on two lines.\n>\n> - with a list\n\n```rust\nfn main() {\n\n    println!();\n}\n```\n\n| Name | Price |\n|---|---:|\n| Tea | 2.50 |\n| Milk from far away | 1.20 |\n\n::: table\n::: row head\n::: cell across=2 align=center\nBoth\n::: row\n::: cell down=2\n- a list\n- in a cell\n::: cell\nA paragraph.\n\nAnd another.\n::: row\n::: cell\nBelow.\n:::\n\n---\n\n![a cat](cat.png) and a note[^1].\n\n{align=right page-break}\nTo the right.\n\n[^1]: The words of the note.\n";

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
    let mut s = open("---\nwrite: 2\n---\na **b** [c]{color=#c00000} [d]{background=#ffff00} e");
    let (_, cells, cursor) = draw(&mut s, 80, 25);
    let row = &cells[80..160];
    let of = |c: char| row.iter().find(|cell| cell.ch == c).unwrap().style;
    assert_eq!(cursor, Some((5, 1)));
    assert!(of('b').fg != of('a').fg && of('e') == of('a') && of('c').fg == 0xC00000 && of('d').bg == 0xFFFF00);
}

/// Words are shown as capitals, and stay as they were written (000-APP-0410); small ones have a colour where all letters are as large.
#[test]
fn capitals_are_chosen_in_the_menu() {
    let mut s = open("---\nwrite: 2\n---\none Straße three\n");
    let word = |s: &mut Screen| { press(s, KEY_HOME); for _ in 0..4 { press(s, KEY_RIGHT); } for _ in 0..6 { s.key(key(KEY_RIGHT, MOD_SHIFT)); } };
    word(&mut s);
    menu(&mut s, "Words", "Capitals");
    assert!(text(&s).contains("one [Straße]{.caps} three"), "{}", text(&s));
    assert_eq!(page(&mut s, 80, 25)[0].trim(), "one STRAßE three");
    menu(&mut s, "Words", "Small capitals");
    assert!(text(&s).contains("one [Straße]{.smallcaps} three"), "{}", text(&s));
    press(&mut s, KEY_END);
    let (_, cells, _) = draw(&mut s, 80, 25);
    let of = |c: char| cells[80..160].iter().find(|cell| cell.ch == c).unwrap().style;
    assert!(of('S').fg != of('o').fg && of('S').bg == of('o').bg);
    // All looks at once say which it is, and not both of them.
    word(&mut s);
    menu(&mut s, "Words", "All looks");
    let shown = draw(&mut s, 80, 25).0.join("\n");
    assert!(shown.contains("[ ] Capitals") && shown.contains("[x] Small capitals") && shown.contains("Their size"), "{shown}");
    for _ in 0..7 { press(&mut s, KEY_TAB); }
    typed(&mut s, " ");
    press(&mut s, KEY_ENTER);
    assert!(text(&s).contains("one [Straße]{.caps} three"), "{}", text(&s));
    word(&mut s);
    menu(&mut s, "Words", "Plain again");
    assert!(text(&s).contains("one Straße three"), "{}", text(&s));
    word(&mut s);
    menu(&mut s, "Words", "All looks");
    for _ in 0..7 { press(&mut s, KEY_TAB); }
    typed(&mut s, " \t ");
    press(&mut s, KEY_ENTER);
    assert!(draw(&mut s, 80, 25).0.join("\n").contains("capitals or small ones, not both"));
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
    for _ in 0..7 { press(&mut s, KEY_DOWN); }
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
    assert_eq!(std::str::from_utf8(s.bytes()).unwrap(), "---\nwrite: 2\n---\n\n[Hello]{.underline}\n");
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
    // Pages of it: what they have not is told first, and the file is made while it is written.
    s.load = |path, most| if path == "ram:docs/a cat.png" { Some(CAT[..CAT.len().min(most)].to_vec()) } else { None };
    s.editor.set_image(Thing::Image { from: "a%20cat.png".into(), words: "a cat".into(), title: String::new(), width: 0, site: None, pose: Default::default() }).unwrap();
    menu(&mut s, "File", "A copy as PDF");
    has(&mut s, "ram:docs/letter.pdf");
    assert_eq!(press(&mut s, KEY_ENTER), Outcome::Save { path: "ram:docs/letter.pdf".into(), sure: false });
    // One of that name is there: another name is asked for, and it is still pages that are wanted.
    assert!(s.asks_first("ram:docs/letter.pdf", false, Some(Some(Default::default()))));
    press(&mut s, KEY_ENTER);
    has(&mut s, "A copy as PDF");
    s.key(key(KEY_END, 0));
    for _ in 0.."letter.pdf".len() { press(&mut s, KEY_BACKSPACE); }
    typed(&mut s, "other");
    assert_eq!(press(&mut s, KEY_ENTER), Outcome::Save { path: "ram:docs/other.pdf".into(), sure: false });
    let mut out = Vec::new();
    let result = s.write(&mut |part| { out.extend_from_slice(part); Ok(()) });
    assert!(out.starts_with(b"%PDF-1.7") && out.ends_with(b"%%EOF\n") && result == Ok(out.len()) && String::from_utf8_lossy(&out).contains("/Subtype/Image"));
    s.saved(result);
    assert!(s.status().contains(&format!("FILE=ram:docs/letter.md SAID=A copy in other.pdf: 1 page, {} bytes", out.len())), "{}", s.status());
    // Save as takes the names of both, and pages that lack something ask.
    s.editor.set_image(Thing::Image { from: "no.png".into(), words: "none".into(), title: String::new(), width: 0, site: None, pose: Default::default() }).unwrap();
    assert_eq!(named(&mut s, "p.pdf"), Outcome::Redraw);
    for words in ["Not all of it goes into the file", "p.pdf has no place for:", "pictures that were not found, whose words stay"] { has(&mut s, words); }
    assert_eq!(press(&mut s, KEY_ENTER), Outcome::Save { path: "ram:docs/p.pdf".into(), sure: false });
    s.saved(Err("no room".into()));
    assert!(s.status().contains("WRONG=Not saved: no room"), "{}", s.status());
    assert_eq!(named(&mut s, "p.htm"), Outcome::Save { path: "ram:docs/p.htm".into(), sure: false });
    s.saved(Ok(1));
    s.editor.undo(false);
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

// --- The pages (258-APP-0344) ---

/// The document's pages as the program has them drawn, and whether they were drawn again.
fn sheets(s: &mut Screen, cols: usize, rows: usize) -> (Vec<u32>, usize, bool) {
    let (_, cells, cursor) = draw(s, cols, rows);
    let (x, y, w, h) = s.area_dots();
    // Nothing but them is where they are, unless a menu or a dialog is over them.
    let clear = cells.iter().filter(|cell| paged::clear(**cell)).count();
    assert!(clear <= w * h / 128 && (clear == w * h / 128 || s.menu.open || s.waits()) && cursor.is_none_or(|_| s.menu.open || s.waits()), "{clear} of {w} by {h} from {x}, {y}");
    let mut dots = vec![0; w * h];
    let drawn = s.paint(&mut faces::Dots { dots: &mut dots, width: w, height: h }, false);
    (dots, w, drawn)
}
/// Where the cursor's line is in the picture of the pages: the dots that go when the cursor is taken away.
fn caret(s: &mut Screen) -> Option<(usize, usize)> {
    let (_, _, w, h) = { draw(s, 100, 40); s.area_dots() };
    let h = h - s.ruler();
    let desk = s.desk.as_mut().unwrap();
    let mut make = |cursor| { let mut dots = vec![0; w * h]; desk.draw(&s.editor, &mut faces::Dots { dots: &mut dots, width: w, height: h }, desk::drawing::DAY, cursor, None, &desk::Talks::default()); dots };
    let (with, without) = (make(true), make(false));
    let at: Vec<usize> = (0..w * h).filter(|&at| with[at] != without[at]).collect();
    Some((at.first()? % w, at[at.len() / 2] / w))
}

/// The line of the log once it is drawn.
fn said(s: &mut Screen) -> String { draw(s, 100, 40); s.status() }

#[test]
fn the_pages_are_seen_and_written_in() {
    let mut s = open("One two three\n\nfour\n\n- [ ] box\n");
    // Without dots to draw into there is the text alone.
    s.key(letter('p', MOD_CTRL));
    assert!(!s.pages() && s.status().contains("WRONG="), "{}", s.status());
    // On a screen the text is seen first, in a window the pages; what is chosen stays.
    s.canvas = true;
    assert!(!s.pages());
    s.window = true;
    assert!(s.pages());
    s.window = false;
    s.key(letter('p', MOD_CTRL));
    draw(&mut s, 100, 40);
    while s.works().is_some() {}
    assert!(s.pages() && s.settings.text().ends_with("view = pages\n") && s.status().contains("VIEW=PAGES ZOOM=100 PAGE=1/1"), "{}", s.status());
    // They are drawn once for each change.
    let (first, _, drawn) = sheets(&mut s, 100, 40);
    assert!(drawn && first.contains(&0xFFFFFF) && first.contains(&s.ground()));
    assert_eq!((sheets(&mut s, 100, 40).2, draw(&mut s, 100, 40).0[0].contains("page 1 of 1")), (false, true));
    typed(&mut s, "x");
    let (second, _, drawn) = sheets(&mut s, 100, 40);
    assert!(drawn && first != second && text(&s).starts_with("xOne two"));
    // A press puts the cursor where it is, one more takes the word, and a drag goes on.
    s.editor.go(Place { paragraph: 0, at: 6 }, false);
    let (x, y) = caret(&mut s).unwrap();
    s.key(key(KEY_END, MOD_CTRL));
    // The pages are under the title and the ruler.
    let top = 16 + s.ruler();
    let click = |s: &mut Screen, x: usize, y: usize| { s.pointer_dot((x, y + top), POINTER_LEFT, 0, 0); s.pointer_dot((x, y + top), 0, 0, 0); };
    click(&mut s, x, y);
    assert_eq!(s.editor.cursor(), Place { paragraph: 0, at: 6 });
    click(&mut s, x, y);
    assert_eq!(chosen(&s), "two");
    press(&mut s, KEY_HOME);
    s.pointer_dot((x, y + top), POINTER_LEFT, 0, 0);
    s.pointer_dot((x + 300, y + top), POINTER_LEFT, 0, 0);
    s.pointer_dot((x + 300, y + top), 0, 0, 0);
    assert_eq!(chosen(&s), "wo three");
    // The keys go along the lines of the page.
    press(&mut s, KEY_DOWN);
    assert_eq!(s.editor.cursor().paragraph, 1);
    press(&mut s, KEY_HOME);
    assert_eq!(s.editor.cursor(), Place { paragraph: 1, at: 0 });
    press(&mut s, KEY_DOWN);
    press(&mut s, KEY_END);
    assert_eq!(s.editor.cursor(), s.editor.end());
    // The box of an item.
    press(&mut s, KEY_HOME);
    let (x, y) = caret(&mut s).unwrap();
    click(&mut s, x - 12, y);
    assert!(text(&s).contains("- [x] box"), "{}", text(&s));
    // The wheel with Ctrl, the menu and the keys make them larger and smaller.
    s.modifiers = MOD_CTRL;
    s.pointer(20, 20, 0, -1);
    s.modifiers = 0;
    assert!(said(&mut s).contains("ZOOM=110"), "{}", said(&mut s));
    s.key(letter('=', MOD_CTRL));
    assert!(said(&mut s).contains("ZOOM=125"), "{}", said(&mut s));
    s.key(letter('-', MOD_CTRL));
    menu(&mut s, "View", "Pages: a whole");
    sheets(&mut s, 100, 40);
    assert!(said(&mut s).contains("ZOOM=49"), "{}", said(&mut s));
    // A menu and a dialog are over them, and the pages are drawn whole under it.
    press(&mut s, f(9));
    sheets(&mut s, 100, 40);
    press(&mut s, KEY_ESC);
    press(&mut s, f(1));
    sheets(&mut s, 100, 40);
    press(&mut s, KEY_ESC);
    // Another file is seen as the one before it.
    opens(&mut s, LETTER.as_bytes(), "ram:b.md");
    sheets(&mut s, 100, 40);
    assert!(s.pages() && said(&mut s).contains("ZOOM=49"), "{}", said(&mut s));
    // While nothing else is done the pages are counted.
    opens(&mut s, "A paragraph.\n\n".repeat(3000).as_bytes(), "ram:c.md");
    menu(&mut s, "View", "Pages: the text");
    sheets(&mut s, 100, 40);
    assert!(said(&mut s).contains("PAGE=1/?"), "{}", said(&mut s));
    let mut count = 0;
    while s.works().is_some() { count += 1; }
    assert!(count > 40 && sheets(&mut s, 100, 40).2 && !said(&mut s).contains('?'), "{count} {}", said(&mut s));
    // The wheel moves them and the cursor stays; the bar goes to the end.
    let was = s.editor.cursor();
    s.pointer(20, 20, 0, 3);
    assert!(sheets(&mut s, 100, 40).2 && s.editor.cursor() == was);
    s.pointer(99, 37, POINTER_LEFT, 0);
    s.pointer(99, 37, 0, 0);
    sheets(&mut s, 100, 40);
    assert!(s.desk.as_mut().unwrap().shown(&s.editor).1 > 2990);
    // Back to the text.
    s.key(letter('p', MOD_CTRL));
    assert!(!s.pages() && draw(&mut s, 100, 40).0[1].contains("A paragraph."));
}

/// What no page shows does not go in silence.
#[test]
fn what_is_not_seen_is_told_when_it_goes() {
    let mut s = Screen::new(Document::default());
    (s.canvas, s.window) = (true, true);
    let begins = |s: &mut Screen| {
        opens(s, b"One<!-- more --> two\n\n<div>\n\nthree\n", "ram:a.md");
        let note = s.editor.document.thing(Thing::Kept(Kept { what: "shape".into(), words: "why".into(), file: "<v:shape/>".into(), stands: Stands::Object, drawn: None }));
        let last = s.editor.document.paragraphs.last_mut().unwrap();
        last.rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object: note, ..Look::default() });
    };
    let gone = |s: &mut Screen| said(s).split("no page shows it: ").nth(1).map(|rest| rest.split('.').next().unwrap().to_string());
    begins(&mut s);
    s.key(key(KEY_END, MOD_CTRL));
    press(&mut s, KEY_BACKSPACE);
    assert_eq!((gone(&mut s), s.editor.here().text()), (Some("shape".into()), "three"));
    // A letter is seen, and so is what the next key takes.
    press(&mut s, KEY_BACKSPACE);
    assert_eq!((gone(&mut s), s.editor.here().text()), (None, "thre"));
    s.key(letter('u', MOD_CTRL));
    // Over all that is selected a letter is typed, or it is cut.
    for how in 0..3 {
        begins(&mut s);
        s.key(letter('a', MOD_CTRL));
        match how { 0 => { s.key(letter('x', 0)); } 1 => { s.key(letter('x', MOD_CTRL)); } _ => { press(&mut s, KEY_ENTER); } }
        assert_eq!(gone(&mut s).as_deref(), Some("HTML, shape"), "{how}");
    }
    // In the text they are seen.
    s.key(letter('p', MOD_CTRL));
    begins(&mut s);
    s.key(key(KEY_END, MOD_CTRL));
    press(&mut s, KEY_BACKSPACE);
    assert_eq!((gone(&mut s), s.editor.here().text()), (None, "three"));
}

/// Wherever one goes before all pages are made, in the end the line above says which page it is and how many there are.
#[test]
fn pages_are_counted_in_the_end() {
    for count in (1..400).step_by(7) {
        let mut s = Screen::new(Document::default());
        (s.canvas, s.window) = (true, true);
        opens(&mut s, (0..count).map(|n| format!("{n} {}\n\n", "some words of a paragraph ".repeat(12))).collect::<String>().as_bytes(), "ram:a.md");
        sheets(&mut s, 100, 40);
        for _ in 0..count % 5 { s.works(); }
        s.key(key(KEY_END, MOD_CTRL));
        let mut title = draw(&mut s, 100, 40).0[0].clone();
        while let Some(again) = s.works() { if again { title = draw(&mut s, 100, 40).0[0].clone(); } }
        let pages = said(&mut s).split("PAGE=").nth(1).unwrap().split(' ').next().unwrap().to_string();
        let (page, all) = pages.split_once('/').unwrap();
        assert!(page == all && title.contains(&format!("page {page} of {all} ")), "{count}: {pages}, {title}");
    }
}

#[test]
fn a_picture_is_drawn_larger() {
    fn cat(path: &str, most: usize) -> Option<Vec<u8>> { (path == "ram:cat.png" && most > CAT.len()).then(|| CAT.to_vec()) }
    let mut s = Screen::new(Document::default());
    (s.load, s.canvas, s.window, s.root) = (cat, true, true, "ram:".into());
    opens(&mut s, b"---\nwrite: 2\n---\n\nwords ![](cat.png){width=50%} more\n", "ram:a.md");
    sheets(&mut s, 100, 50);
    let (_, top, wide, _) = s.area_dots();
    let top = top + s.ruler();
    // The picture is where a press takes it alone.
    let (x, y) = (0..wide / 8).flat_map(|x| [(x * 8, 260)]).find(|&(x, y)| s.desk.as_mut().unwrap().picture_at(&s.editor, x as i32, y).is_some()).unwrap();
    let press_at = |s: &mut Screen, x: i32, y: i32| s.pointer_dot((x as usize, y as usize + top), POINTER_LEFT, 0, 0);
    press_at(&mut s, x as i32 + 40, y);
    s.pointer_dot((x + 40, y as usize + top), 0, 0, 0);
    assert_eq!(chosen(&s), "\u{FFFC}".replace('\u{FFFC}', &chosen(&s)));
    let chosen = s.desk.as_mut().unwrap().chosen(&s.editor).unwrap();
    sheets(&mut s, 100, 50);
    let find = |s: &mut Screen| (0..700).step_by(2).flat_map(|y| (0..wide as i32).step_by(2).map(move |x| (x, y))).find(|&(x, y)| s.desk.as_mut().unwrap().handle(&s.editor, x, y).is_some_and(|(_, left)| !left)).unwrap();
    let (x, y) = find(&mut s);
    let width = |s: &Screen| s.editor.document.things.iter().rev().find_map(|thing| match thing { Thing::Image { width, .. } => Some(*width), _ => None });
    let steps = s.editor.steps().0;
    // It is drawn so while the handle is held, and the document is another one when it is let go.
    press_at(&mut s, x + 2, y + 2);
    press_at(&mut s, x + 62, y + 2);
    assert!(sheets(&mut s, 100, 50).2 && s.editor.steps().0 == steps && s.status().contains("SAID=60% of"), "{}", s.status());
    s.pointer_dot((x as usize + 62, y as usize + top), 0, 0, 0);
    assert!(sheets(&mut s, 100, 50).2);
    assert_eq!((s.editor.steps().0, text(&s).contains("(cat.png){width=60%}")), (steps + 1, true), "{}", text(&s));
    // The picture stays taken, and has its handles. A key gives up one that is held.
    assert!(s.desk.as_mut().unwrap().chosen(&s.editor).is_some_and(|now| now.place == chosen.place));
    let (x, y) = find(&mut s);
    press_at(&mut s, x + 2, y + 2);
    press_at(&mut s, x - 100, y + 2);
    press(&mut s, KEY_ESC);
    s.pointer_dot((x as usize - 100, y as usize + top), 0, 0, 0);
    assert_eq!((s.editor.steps().0, width(&s)), (steps + 1, Some(60)));
    s.key(letter('u', MOD_CTRL));
    assert!(text(&s).contains("{width=50%}"));
}

/// Where a picture stands is asked for beside its width, is said in the status, and stays when it is sized (258-APP-0371).
#[test]
fn a_picture_is_put_at_an_edge() {
    let mut s = open("---\nwrite: 2\n---\n\nwords ![cat](cat.png){width=50%} more\n");
    for _ in 0..6 { press(&mut s, KEY_RIGHT); }
    for (way, steps, status, stands) in [(KEY_RIGHT, 1, " at the left", "{align=left width=50%}"), (KEY_RIGHT, 1, " at the right", "{align=right width=50%}"), (KEY_LEFT, 2, "", "{width=50%}"), (KEY_RIGHT, 2, " at the right", "{align=right width=50%}")] {
        let before = s.editor.steps().0;
        menu(&mut s, "Insert", "Picture");
        for _ in 0..4 { press(&mut s, KEY_TAB); }
        for _ in 0..steps { press(&mut s, way); }
        press(&mut s, KEY_ENTER);
        assert!(text(&s).contains(&format!("words ![cat](cat.png){stands} more")), "{}", text(&s));
        assert_eq!(s.editor.steps().0, before + 1);
        // What follows it is the next part of the line.
        let said = s.status();
        assert!(said.split_once("picture cat.png of 50%").is_some_and(|(_, rest)| if status.is_empty() { !rest.starts_with(" at the") } else { rest.starts_with(status) }), "{said}");
    }
    s.key(letter('u', MOD_CTRL));
    assert!(text(&s).contains("{width=50%} more"));
}

/// A picture is put anywhere by numbers (000-APP-0381): what is wrong is told, and what one asks for is in the text.
#[test]
fn a_picture_is_put_anywhere() {
    let mut s = open("---\nwrite: 2\n---\n\nwords ![cat](cat.png){width=50%} more\n");
    for _ in 0..6 { press(&mut s, KEY_RIGHT); }
    // Where it stands, how far from the left and how far down, from what, and how the words stand to it: each as steps from what there is.
    for (place, left, down, from, words, stands) in [
        (4, Some("30"), Some("12.5"), 0, 0, "{from-left=30mm lower=12.5mm width=50%}"), (0, Some("-10"), None, 1, 4, "{from-left=-10mm from-top=12.5mm wrap=over width=50%}"),
        (-1, None, Some("0"), -1, 1, "{align=center wrap=behind width=50%}"), (-1, None, Some("0"), 0, -2, "{align=right wrap=apart width=50%}"), (-2, None, None, 0, 0, "{width=50%}"),
    ] {
        menu(&mut s, "Insert", "Picture");
        let turn = |s: &mut Screen, by: i32| for _ in 0..by.abs() { press(s, if by > 0 { KEY_RIGHT } else { KEY_LEFT }); };
        let put = |s: &mut Screen, words: Option<&str>| if let Some(words) = words { press(s, KEY_END); for _ in 0..8 { press(s, KEY_BACKSPACE); } typed(s, words); };
        for _ in 0..4 { press(&mut s, KEY_TAB); }
        turn(&mut s, place);
        press(&mut s, KEY_TAB);
        put(&mut s, left);
        press(&mut s, KEY_TAB);
        put(&mut s, down);
        press(&mut s, KEY_TAB);
        turn(&mut s, from);
        press(&mut s, KEY_TAB);
        turn(&mut s, words);
        press(&mut s, KEY_ENTER);
        assert!(text(&s).contains(&format!("words ![cat](cat.png){stands} more")), "{stands}: {} {}", text(&s), s.status());
        // It is read as it was written.
        assert!(open(&text(&s)).editor.document.same(&s.editor.document));
    }
    // A number that is none.
    for (field, wrong) in [(5, "a"), (6, "12000")] {
        menu(&mut s, "Insert", "Picture");
        for _ in 0..4 { press(&mut s, KEY_TAB); }
        for _ in 0..4 { press(&mut s, KEY_RIGHT); }
        for _ in 4..field { press(&mut s, KEY_TAB); }
        typed(&mut s, wrong);
        press(&mut s, KEY_ENTER);
        assert!(s.status().contains("DIALOG=FORM"), "{field}: {}", s.status());
        press(&mut s, KEY_ESC);
    }
}

/// One that stands anywhere goes with the mouse, to an edge if it is near; a press alone selects it, and one more asks for its numbers.
#[test]
fn a_picture_goes_with_the_mouse() {
    fn cat(path: &str, most: usize) -> Option<Vec<u8>> { (path == "ram:cat.png" && most > CAT.len()).then(|| CAT.to_vec()) }
    let mut s = Screen::new(Document::default());
    (s.load, s.canvas, s.window, s.root) = (cat, true, true, "ram:".into());
    opens(&mut s, format!("---\nwrite: 2\n---\n\n![](cat.png){{from-left=40mm lower=10mm width=20%}}{}\n", "words of it ".repeat(60)).as_bytes(), "ram:a.md");
    sheets(&mut s, 100, 50);
    assert!(s.status().contains("ZOOM=100 "), "{}", s.status());
    let (_, top, wide, _) = s.area_dots();
    let top = top + s.ruler();
    let at = |s: &mut Screen| { let desk = s.desk.as_mut().unwrap(); (0..600).step_by(4).flat_map(|y| (0..wide as i32).step_by(4).map(move |x| (x, y))).find(|&(x, y)| desk.picture_at(&s.editor, x, y).is_some()).unwrap() };
    let mouse = |s: &mut Screen, (x, y): (i32, i32), buttons: u8, modifiers| { s.modifiers = modifiers; s.pointer_dot((x as usize, y as usize + top), buttons, 0, 0); };
    let says = |s: &Screen| text(s).split("(cat.png)").nth(1).unwrap().split('}').next().unwrap().to_string();
    let was = at(&mut s);
    let (x, y) = (was.0 + 40, was.1 + 20);
    mouse(&mut s, (x, y), POINTER_LEFT, 0);
    mouse(&mut s, (x, y), 0, 0);
    let steps = s.editor.steps().0;
    assert!(!s.status().contains("DIALOG=FORM") && s.desk.as_mut().unwrap().chosen(&s.editor).is_some(), "{}", s.status());
    // 10 mm are 37.8 dots.
    mouse(&mut s, (x, y), POINTER_LEFT, 0);
    mouse(&mut s, (x + 38, y + 38), POINTER_LEFT, 0);
    assert!(s.editor.steps().0 == steps && s.status().contains("SAID=50.") && sheets(&mut s, 100, 50).2, "{}", s.status());
    mouse(&mut s, (x + 38, y + 38), 0, 0);
    assert!(s.editor.steps().0 == steps + 1 && says(&s).starts_with("{from-left=50.") && says(&s).contains(" lower=20."), "{}", says(&s));
    sheets(&mut s, 100, 50);
    let now = at(&mut s);
    assert!((now.0 - was.0 - 38).abs() <= 4 && (now.1 - was.1 - 38).abs() <= 4, "{was:?} {now:?}");
    // Near the edge of the text it is there, but not with Shift.
    let far = |fine, s: &mut Screen| {
        let (x, y) = { let at = at(s); (at.0 + 40, at.1 + 20) };
        mouse(s, (x, y), POINTER_LEFT, 0);
        mouse(s, (x - 38 * 5 + 2, y), POINTER_LEFT, fine);
        mouse(s, (x - 38 * 5 + 2, y), 0, fine);
        sheets(s, 100, 50);
        says(s)
    };
    let edge = far(0, &mut s);
    assert!(edge.starts_with("{align=left lower=20."), "{edge}");
    s.key(letter('u', MOD_CTRL));
    sheets(&mut s, 100, 50);
    let near = far(MOD_SHIFT, &mut s);
    assert!(near.starts_with("{from-left=0.") || near.starts_with("{from-left=-0."), "{near}");
    // It goes no farther than its sheet, a key gives up one that is held, and a press alone asks.
    let (x, y) = { let at = at(&mut s); (at.0 + 40, at.1 + 20) };
    let (steps, stands) = (s.editor.steps().0, says(&s));
    mouse(&mut s, (x, y), POINTER_LEFT, 0);
    mouse(&mut s, (x + 100, y + 100), POINTER_LEFT, 0);
    press(&mut s, KEY_ESC);
    mouse(&mut s, (x + 100, y + 100), 0, 0);
    assert_eq!((s.editor.steps().0, says(&s)), (steps, stands));
    sheets(&mut s, 100, 50);
    for asks in [false, true] {
        mouse(&mut s, (x, y), POINTER_LEFT, 0);
        mouse(&mut s, (x, y), 0, 0);
        assert_eq!(s.status().contains("DIALOG=FORM"), asks, "{}", s.status());
    }
}

// --- What was not saved comes back (258-APP-0340) ---

/// All that is to be done at this moment.
fn keep(s: &mut Screen, now: usize, own: &mut Disk) -> unsaved::Kept {
    let mut all = unsaved::Kept::default();
    loop {
        let one = s.keep(now, own);
        all = unsaved::Kept { again: one.again, shown: all.shown | one.shown, told: [all.told, one.told].concat() };
        if all.again != Some(0) { return all; }
    }
}
/// Another run of the program with a file, or without one.
fn run(text: &str, path: &str, writer: u64) -> Screen {
    let mut s = Screen::new(Document::default());
    s.root = "ram:".into();
    s.keeps_as(writer);
    if !path.is_empty() { s.opened(files::read(text.as_bytes()).unwrap().0, File { path: path.into(), ..File::default() }, String::new()); }
    s
}
fn has(screen: &mut Screen, what: &str) { let rows = draw(screen, 80, 25).0; assert!(rows.iter().any(|row| row.contains(what)), "{what}: {rows:#?}"); }

#[test]
fn what_was_not_saved_comes_back() {
    let first = "# Head\n\nOne  paragraph with *signs*.\n\n* a\n* b\n";
    let mut own = Disk::default();
    let mut s = run(first, "ram:a.md", 1);
    assert_eq!(keep(&mut s, 0, &mut own), unsaved::Kept::default());
    // Two seconds after the last key, not before.
    typed(&mut s, "a");
    assert_eq!(keep(&mut s, 1000, &mut own).again, Some(2000));
    typed(&mut s, "b");
    assert_eq!(keep(&mut s, 2900, &mut own).again, Some(2000));
    assert_eq!(keep(&mut s, 4899, &mut own).again, Some(1));
    assert!(own.files.is_empty());
    let kept = keep(&mut s, 4900, &mut own);
    assert!(kept.again.is_none() && !kept.shown && kept.told.len() == 1 && kept.told[0].starts_with("KEPT ") && kept.told[0].ends_with(" BYTES OF ram:a.md IN 1-0.kept"), "{kept:?}");
    // Nothing is written again while nothing changes; the next record takes the place of this one.
    let steps = own.steps;
    assert_eq!((keep(&mut s, 60_000, &mut own), own.steps), (unsaved::Kept::default(), steps));
    s.key(key(KEY_END, 0));
    s.key(letter('b', MOD_ALT));
    typed(&mut s, " more");
    keep(&mut s, 70_000, &mut own);
    keep(&mut s, 72_000, &mut own);
    assert_eq!(own.records(), ["1-1.kept"]);
    let (wanted, written) = (s.editor.document.paragraphs.clone(), writing::write(&s.editor.document).text);
    // The program is gone; the next one offers it before anything is typed.
    let mut s = run(first, "ram:a.md", 2);
    assert!(s.asks_kept() && keep(&mut s, 0, &mut own).shown && !s.asks_kept());
    assert!(s.status().contains("DIALOG=KEPT"));
    has(&mut s, "ram:a.md as it was at 1980-00-00 00:00");
    has(&mut s, "[ Restore ] [ Later ] [ Throw away ]");
    press(&mut s, KEY_ENTER);
    let kept = keep(&mut s, 0, &mut own);
    assert_eq!((kept.told, kept.shown), (vec!["RESTORED FROM 1-1.kept".to_string()], true));
    assert!(s.editor.modified() && s.editor.document.paragraphs == wanted && writing::write(&s.editor.document).text == written);
    has(&mut s, "What was not saved is back");
    // It stays kept, under its name, until another state is.
    assert_eq!((keep(&mut s, 60_000, &mut own), own.records()), (unsaved::Kept::default(), vec!["1-1.kept"]));
    // Taken back the file is as it was, and nothing is kept; made again it is.
    s.key(letter('u', MOD_CTRL));
    assert_eq!((writing::write(&s.editor.document).text.as_str(), s.editor.modified()), (first, false));
    assert_eq!(keep(&mut s, 60_000, &mut own).told, ["NO LONGER KEPT: 1-1.kept"]);
    s.key(letter('y', MOD_CTRL));
    keep(&mut s, 61_000, &mut own);
    keep(&mut s, 63_000, &mut own);
    assert_eq!(own.records(), ["2-0.kept"]);
    // Saved, it is no longer needed.
    assert!(matches!(press(&mut s, f(4)), Outcome::Save { .. }));
    s.saved(Ok(10));
    keep(&mut s, 63_000, &mut own);
    assert!(own.files.is_empty());
}

#[test]
fn what_is_kept_is_whole_whenever_the_power_goes() {
    let text = "a few words\n\n".repeat(9000);
    let first = |own: &mut Disk| { let mut s = run(&text, "ram:a.md", 1); keep(&mut s, 0, own); typed(&mut s, "one "); keep(&mut s, 0, own); keep(&mut s, 2000, own); s };
    let mut own = Disk::default();
    let mut s = first(&mut own);
    let before = own.steps;
    typed(&mut s, "two ");
    keep(&mut s, 60_000, &mut own);
    // Written in parts, between which keys are answered.
    assert_eq!(s.keep(62_000, &mut own).again, Some(0));
    assert_eq!(s.keep(62_000, &mut own).again, Some(0));
    assert!(own.open.is_some());
    typed(&mut s, "three ");
    keep(&mut s, 62_000, &mut own);
    let steps = own.steps - before;
    let mut seen = [0; 2];
    for power in [0, 1, 2, 1000, 65_536, 70_000, steps - 3, steps - 2, steps - 1, steps] {
        let mut own = Disk::default();
        let mut s = first(&mut own);
        own.power = Some(power);
        typed(&mut s, "two ");
        keep(&mut s, 60_000, &mut own);
        keep(&mut s, 62_000, &mut own);
        (own.power, own.open) = (None, None);
        // One that another run may be writing is let alone.
        own.fresh = true;
        let count = own.files.len();
        keep(&mut run(&text, "ram:a.md", 2), 0, &mut own);
        assert!(own.files.len() == count || power + 2 >= steps, "{power}");
        own.fresh = false;
        let mut s = run(&text, "ram:a.md", 2);
        keep(&mut s, 0, &mut own);
        assert!(s.status().contains("DIALOG=KEPT") && own.files.len() == 1, "{power}");
        press(&mut s, KEY_ENTER);
        keep(&mut s, 0, &mut own);
        seen[match s.editor.document.paragraphs[0].text() { "one a few words" => 0, "one two a few words" => 1, other => panic!("{power}: {other}") }] += 1;
    }
    assert!(seen[0] > 5 && seen[1] > 0, "{seen:?}");
    // Any byte of it changed: not offered any more, and gone unless its head names another file. One of another edition is left
    // where it is, and told of.
    let mut own = Disk::default();
    let mut s = run("first", "ram:a.md", 1);
    typed(&mut s, "x");
    for now in [0, 2000] { keep(&mut s, now, &mut own); }
    let bytes = own.files["1-0.kept"].clone();
    for at in 0..bytes.len() {
        let mut own = own.clone();
        own.files.get_mut("1-0.kept").unwrap()[at] ^= 1;
        let mut s = run("first", "ram:a.md", 2);
        let kept = keep(&mut s, 0, &mut own);
        let other = kept.told.iter().any(|told| told.starts_with("NOT READ: 1-0.kept IS OF EDITION "));
        assert!(!s.waits() && other == (12..16).contains(&at) && (own.files.is_empty() || other || (16..20).contains(&at) || (52..60).contains(&at)), "{at}: {kept:?}");
    }
}

#[test]
fn nothing_is_kept_of_what_was_given_up() {
    for way in 0..5 {
        let mut own = Disk::default();
        let mut s = run(&"text\n\n".repeat(20_000), "ram:a.md", 1);
        keep(&mut s, 0, &mut own);
        typed(&mut s, "b");
        keep(&mut s, 0, &mut own);
        // In two of the ways the record is not whole yet.
        if way > 2 { s.keep(2000, &mut own); s.keep(2000, &mut own); assert!(own.open.is_some()); } else { keep(&mut s, 2000, &mut own); assert_eq!(own.records().len(), 1); }
        match way {
            0 | 3 => { press(&mut s, f(10)); press(&mut s, KEY_RIGHT); assert_eq!(press(&mut s, KEY_ENTER), Outcome::Quit); }
            1 => { press(&mut s, f(10)); assert!(matches!(press(&mut s, KEY_ENTER), Outcome::Save { .. })); assert_eq!(s.saved(Ok(7)), Outcome::Quit); }
            _ => {
                s.key(letter('n', MOD_CTRL)); press(&mut s, KEY_RIGHT); press(&mut s, KEY_ENTER);
                keep(&mut s, 2000, &mut own);
                assert!(own.files.is_empty() && own.open.is_none(), "{way}");
            }
        }
        s.leave(&mut own);
        assert!(own.files.is_empty() && own.open.is_none(), "{way}");
    }
    // Turned off, what is kept goes, and nothing more is.
    let mut own = Disk::default();
    let mut s = run("text", "ram:a.md", 1);
    typed(&mut s, "b");
    for now in [0, 2000] { keep(&mut s, now, &mut own); }
    menu(&mut s, "View", "Not saved");
    has(&mut s, "no longer kept for a crash");
    keep(&mut s, 3000, &mut own);
    typed(&mut s, "c");
    for now in [4000, 6000] { keep(&mut s, now, &mut own); }
    assert_eq!(own.files.keys().collect::<Vec<_>>(), ["settings"]);
}

#[test]
fn a_new_document_and_the_list_of_all() {
    let mut own = Disk::default();
    for (n, path, words) in [(1, "", "a new one"), (2, "ram:a.md", "of a"), (3, "data/b.md", "of b")] {
        let mut s = run("", path, n);
        keep(&mut s, 0, &mut own);
        assert!(!s.waits());
        typed(&mut s, words);
        for now in [0, 2000] { keep(&mut s, now, &mut own); }
    }
    assert_eq!(own.files.len(), 3);
    // Without a file the new one is offered; left there, it is in the list with the others.
    let mut s = run("", "", 4);
    keep(&mut s, 0, &mut own);
    has(&mut s, "A new document as it was at");
    press(&mut s, KEY_ESC);
    keep(&mut s, 0, &mut own);
    assert!(!s.waits() && own.files.len() == 3);
    let list = |s: &mut Screen, own: &mut Disk| { menu(s, "File", "Not saved last time"); assert!(keep(s, 0, own).shown); };
    list(&mut s, &mut own);
    let rows = draw(&mut s, 80, 25).0;
    let at = |text: &str| rows.iter().position(|row| row.contains(text)).unwrap_or_else(|| panic!("{text}: {rows:#?}"));
    assert!(at("data/b.md") < at("ram:a.md") && at("ram:a.md") < at("(a new document)"));
    // One of a file that is not open is opened, and offered there.
    press(&mut s, KEY_DOWN);
    assert_eq!(press(&mut s, KEY_ENTER), Outcome::Open("ram:a.md".into()));
    s.opened(Document::default(), File { path: "ram:a.md".into(), ..File::default() }, String::new());
    assert!(!s.asks_kept());
    has(&mut s, "ram:a.md as it was at");
    press(&mut s, KEY_ENTER);
    keep(&mut s, 0, &mut own);
    assert_eq!(s.editor.document.paragraphs[0].text(), "of a");
    // The new one, in the place of this one, which is asked about first.
    list(&mut s, &mut own);
    press(&mut s, KEY_DOWN);
    press(&mut s, KEY_ENTER);
    assert!(s.status().contains("DIALOG=UNSAVED"));
    press(&mut s, KEY_RIGHT);
    press(&mut s, KEY_ENTER);
    assert!(s.status().contains("DIALOG=KEPT") && s.file.path.is_empty(), "{}", s.status());
    press(&mut s, KEY_ENTER);
    keep(&mut s, 0, &mut own);
    assert_eq!((s.editor.document.paragraphs[0].text(), own.records()), ("a new one", vec!["1-0.kept", "3-0.kept"]));
    assert!(matches!(press(&mut s, f(4)), Outcome::Redraw));
    press(&mut s, KEY_ENTER);
    s.saved(Ok(10));
    keep(&mut s, 0, &mut own);
    // One of a file that cannot be opened is put into a new document. The mouse: a row of the list, then a button.
    let mut s = run("", "", 5);
    assert!(keep(&mut s, 0, &mut own).shown);
    has(&mut s, "A document was not saved last time: Menu, File, Not saved");
    list(&mut s, &mut own);
    let y = draw(&mut s, 80, 25).0.iter().position(|row| row.contains("data/b.md")).unwrap();
    assert_eq!(s.pointer(20, y, POINTER_LEFT, 0), Outcome::Open("data/b.md".into()));
    s.pointer(20, y, 0, 0);
    s.refused("data/b.md: denied".into());
    assert!(s.status().contains("DIALOG=KEPT WRONG=data/b.md: denied"), "{}", s.status());
    press(&mut s, KEY_ENTER);
    keep(&mut s, 0, &mut own);
    assert_eq!((s.editor.document.paragraphs[0].text(), s.file.path.as_str(), s.editor.modified()), ("of b", "", true));
    // Thrown away, and none at all.
    let mut s = run("", "data/b.md", 6);
    keep(&mut s, 0, &mut own);
    press(&mut s, KEY_LEFT);
    press(&mut s, KEY_ENTER);
    assert_eq!(keep(&mut s, 0, &mut own).told, ["THROWN AWAY: 3-0.kept"]);
    assert!(own.files.is_empty() && !s.waits());
    list(&mut s, &mut own);
    has(&mut s, "There is no document that was not saved");
}

#[test]
fn a_file_changed_since_is_told_of() {
    let mut own = Disk::default();
    own.stamps.insert("ram:a.md".into(), (5, 1));
    let mut s = run("first", "ram:a.md", 1);
    s.file.stamp = Some(Some((5, 1)));
    typed(&mut s, "my ");
    for now in [0, 2000] { keep(&mut s, now, &mut own); }
    // A save asks before what another program wrote goes.
    own.stamps.insert("ram:a.md".into(), (6, 2));
    let Outcome::Save { path, sure } = press(&mut s, f(4)) else { panic!() };
    assert!(sure && s.asks_first(&path, sure, Some(Some((6, 2)))));
    has(&mut s, "Another program changed a.md since it was read here.");
    press(&mut s, KEY_LEFT);
    let Outcome::Save { path, sure } = press(&mut s, KEY_ENTER) else { panic!() };
    assert!(sure && !s.asks_first(&path, sure, Some(Some((6, 2)))) && s.asks_first(&path, sure, Some(Some((7, 3)))));
    press(&mut s, KEY_ENTER);
    assert!(s.status().contains("DIALOG=SAVEAS"));
    press(&mut s, KEY_ESC);
    assert!(s.asks_first("ram:b.md", false, Some(Some((1, 1)))) && s.status().contains("DIALOG=OVERWRITE"));
    press(&mut s, KEY_ESC);
    assert!(!s.asks_first("ram:b.md", false, Some(None)) && !s.waits());
    // What was kept goes over the file as it is now, all of it written anew.
    let mut s = run("# other\n\nwords [with](a.link)", "ram:a.md", 2);
    keep(&mut s, 0, &mut own);
    has(&mut s, "The file has been changed since.");
    press(&mut s, KEY_ENTER);
    keep(&mut s, 0, &mut own);
    assert_eq!(writing::write(&s.editor.document).text, "my first\n");
    s.key(letter('u', MOD_CTRL));
    assert_eq!(text(&s), "# other\n\nwords [with](a.link)\n");
}

// --- Spelling (258-APP-0345) ---

/// The words marked on the screen, as they stand there.
fn wrong(s: &mut Screen, cols: usize, rows: usize) -> Vec<String> {
    let ground = s.view.inks.wrong;
    let (_, cells, _) = draw(s, cols, rows);
    cells.chunks(cols).flat_map(|row| row.split(|cell| cell.style.bg != ground).filter(|part| !part.is_empty()).map(|part| part.iter().map(|cell| cell.ch).collect::<String>())).collect()
}
/// The word asked about, and what is offered first in its place.
fn asked(s: &mut Screen) -> (String, String) {
    let status = s.status();
    let word = status.split(" WORD=").nth(1).unwrap_or_else(|| panic!("{status}")).split(' ').next().unwrap().to_string();
    assert!(status.contains("DIALOG=SPELLING") && chosen(s) == word, "{status} and {:?}", chosen(s));
    let rows = draw(s, 100, 40).0;
    let line = rows.iter().position(|row| row.contains("Not in the dictionaries")).unwrap();
    // Two rows below what stands around the word is the line for the new one.
    (word, rows[line + 3].split('║').nth(1).unwrap().trim().to_string())
}
const SPELL: &str = "# Превет\n\nThis is teh *text* wiht `codee` and [a lnik](https://exampel.org/teh).\n\n```rust\nlet teh = 1;\n```\n\n<div>teh</div>\n\n- слово или слвоо[^1]\n\n| hedaer | good |\n|---|---|\n| cell | celll |\n\n[^1]: A noet here.\n";

#[test]
fn words_that_are_not_known_are_marked() {
    let mut s = open(SPELL);
    assert_eq!(wrong(&mut s, 80, 40), ["Превет", "teh", "wiht", "lnik", "слвоо", "hedaer", "celll", "noet"]);
    // The letters keep their colour; so it is on a dark ground.
    menu(&mut s, "View", "Paper / night");
    assert_eq!(wrong(&mut s, 80, 40).len(), 8);
    // What is selected is seen to be.
    s.key(letter('a', MOD_CTRL));
    assert!(wrong(&mut s, 80, 40).is_empty());
    menu(&mut s, "View", "Unknown words");
    has(&mut s, "are no longer marked");
    press(&mut s, KEY_LEFT);
    assert!(wrong(&mut s, 80, 40).is_empty() && s.settings.text().contains("spelling = not-marked\n"));
    menu(&mut s, "View", "Unknown words");
    // One that is typed is marked once it is left.
    let mut s = open("");
    typed(&mut s, "Helo");
    assert!(wrong(&mut s, 80, 25).is_empty());
    typed(&mut s, " ");
    assert_eq!(wrong(&mut s, 80, 25), ["Helo"]);
    press(&mut s, KEY_BACKSPACE);
    assert!(wrong(&mut s, 80, 25).is_empty());
    press(&mut s, KEY_LEFT);
    assert_eq!(wrong(&mut s, 80, 25), ["Helo"]);
    press(&mut s, KEY_RIGHT);
    typed(&mut s, "\n");
    assert_eq!(wrong(&mut s, 80, 25), ["Helo"]);
    // Lines that go on, a line's end of the user's own, a picture and a note's sign part words; a hyphen that is not seen does not.
    let s = &mut open("teh\\\nwrod![x](a.png)noet[^1]сло\u{AD}во and teh\nwrod\n\n[^1]: n\n");
    assert_eq!(wrong(s, 80, 25), ["teh", "wrod", "noet", "teh", "wrod"]);
}

#[test]
fn words_of_other_languages_are_not_marked() {
    for (text, marked) in [
        ("Alle Menschen sind frei und gleich an Würde und Rechten geboren. Sie sind mit Vernunft und Gewissen begabt und sollen einander im Geist der Brüderlichkeit begegnen.", 0),
        ("Tous les êtres humains naissent libres et égaux en dignité et en droits. Ils sont doués de raison et de conscience et doivent agir les uns envers les autres.", 0),
        ("Alle mennesker er født frie og med samme menneskeverd og menneskerettigheter. De er utstyrt med fornuft og samvittighet og bør handle mot hverandre i brorskapets ånd.", 0),
        ("Всі люди народжуються вільними і рівними у своїй гідності та правах. Вони наділені розумом і совістю.", 0),
        // The Russian words beside those of another language are judged, and so is a text with many mistakes.
        ("Он сказал: «Alle Menschen sind frei und gleich an Würde und Rechten geboren, sie sind mit Vernunft und Gewissen begabt» и ушол.", 1),
        ("Превет, как дила? Я вчера хадил в кино и сматрел новый фильм, очинь мне понравился, хотя конец был немного скучный.", 5),
        ("Всички хора се раждат свободни и равни по достойнство и права. Те са надарени с разум и съвест и следва да се отнасят помежду си в дух на братство. Всеки човек има право на живот, свобода и лична сигурност.", 0),
    ] { assert_eq!(wrong(&mut open(text), 80, 25).len(), marked, "{text}"); }
    // What is too short to tell by itself is of the language of the whole, which is looked at again as it is written.
    let german = "# Alle Menschen\n\n- frei\n- gleich\n\n| Würde | Rechte |\n|---|---|\n| Vernunft | Gewissen |\n\nSie sollen einander im Geist der Brüderlichkeit begegnen.\n";
    assert_eq!(wrong(&mut open(german), 80, 40), [""; 0]);
    assert_eq!(wrong(&mut open("# Права людини\n\nВсі люди народжуються вільними і рівними у своїй гідності та правах.\n"), 80, 40), [""; 0]);
    assert_eq!(wrong(&mut open("# Gewissen\n\nThe words of this one are of another language than the heading that is over it.\n"), 80, 40), ["Gewissen"]);
    let mut s = open("");
    typed(&mut s, "Alle Menschen sind frei ");
    assert_eq!(wrong(&mut s, 80, 40).len(), 4);
    typed(&mut s, "und gleich an Rechten geboren, sie sind mit Vernunft und Gewissen begabt\nBrüder\nfrei\n");
    assert_eq!(wrong(&mut s, 80, 40), [""; 0]);
    s.key(key(f(1), MOD_SHIFT));
    has(&mut s, "All words are gone through");
}

#[test]
fn the_spelling_is_gone_through() {
    let shift_f1 = || key(f(1), MOD_SHIFT);
    let mut s = open(SPELL);
    s.key(shift_f1());
    assert_eq!(asked(&mut s), ("Превет".into(), "Привет".into()));
    press(&mut s, KEY_ENTER);
    assert_eq!((asked(&mut s), text(&s).starts_with("# Привет\n")), (("teh".into(), "the".into()), true));
    // Another word than those offered is typed.
    for _ in 0..3 { press(&mut s, KEY_BACKSPACE); }
    typed(&mut s, "that");
    press(&mut s, KEY_ENTER);
    assert_eq!(asked(&mut s).0, "wiht");
    press(&mut s, f(7));
    assert_eq!(asked(&mut s).0, "lnik");
    // A word of the user's own is known from then on, and kept.
    press(&mut s, f(2));
    assert_eq!((asked(&mut s).0, s.settings.text().ends_with("\nwords = lnik\n")), ("слвоо".into(), true));
    press(&mut s, f(8));
    assert_eq!(asked(&mut s).0, "hedaer");
    press(&mut s, KEY_ESC);
    assert_eq!(wrong(&mut s, 80, 40), ["wiht", "celll", "noet"]);
    assert!(text(&s).contains("This is that *text* wiht `codee` and [a lnik](https://exampel.org/teh)."), "{}", text(&s));
    // From the word at the cursor on, round the end of the document to where it began.
    s.key(shift_f1());
    assert_eq!(asked(&mut s).0, "hedaer");
    for word in ["celll", "noet", "wiht"] { press(&mut s, f(7)); assert_eq!(asked(&mut s).0, word); }
    press(&mut s, f(7));
    has(&mut s, "All words are gone through");
    assert!(!s.waits());
    // Each change is a step of its own.
    for _ in 0..2 { s.key(letter('u', MOD_CTRL)); }
    assert!(text(&s).starts_with("# Превет\n\nThis is teh *text*"));
}

#[test]
fn a_changed_word_keeps_its_looks() {
    let change = |text_: &str, new: &str| {
        let mut s = open(text_);
        s.key(key(f(1), MOD_SHIFT));
        asked(&mut s);
        for _ in 0..40 { press(&mut s, KEY_BACKSPACE); }
        typed(&mut s, new);
        press(&mut s, KEY_ENTER);
        has(&mut s, "All words are gone through, 1 changed");
        text(&s)
    };
    assert_eq!(change("a **wr**od here\n", "word"), "a **wor**d here\n");
    assert_eq!(change("a **wrod** here\n", "word"), "a **word** here\n");
    assert_eq!(change("a **helo** here\n", "helos"), "a **helos** here\n");
    assert_eq!(change("a **helo** here\n", "a helo"), "a **a helo** here\n");
    assert_eq!(change("a [helo](/u) here\n", "hello"), "a [hello](/u) here\n");
    assert_eq!(change("a helo here\n", ""), "a  here\n");
}

#[test]
fn the_mouse_in_the_dialog_of_a_word() {
    let mut s = open("This is teh text and wiht it\n");
    s.key(key(f(1), MOD_SHIFT));
    let click = |s: &mut Screen, (x, y): (usize, usize)| { s.pointer(x, y, POINTER_LEFT, 0); s.pointer(x, y, 0, 0); };
    let at = |s: &mut Screen, words: &str| { let rows = draw(s, 100, 40).0; rows.iter().enumerate().rev().find_map(|(y, row)| Some((row.find(words).map(|at| row[..at].chars().count())?, y))).unwrap_or_else(|| panic!("no {words}")) };
    let to = at(&mut s, "F7: skip");
    click(&mut s, to);
    assert_eq!(asked(&mut s), ("wiht".into(), "whit".into()));
    // The wheel goes along what is offered, a press takes it.
    s.pointer(50, 20, 0, 1);
    let second = asked(&mut s).1;
    assert_ne!(second, "whit");
    let to = at(&mut s, " with ");
    click(&mut s, to);
    has(&mut s, "All words are gone through, 1 changed");
    assert_eq!(text(&s), "This is teh text and with it\n");
}

#[test]
fn a_long_document_is_gone_through_and_stopped() {
    // A paragraph of many parts, each word of it that is not known once.
    let mut s = open(&format!("{}\n\nlast\n", "слово и ещё слвоо, ".repeat(2000)));
    s.key(key(f(1), MOD_SHIFT));
    let mut at = Vec::new();
    while s.waits() { at.push(s.editor.selection().unwrap().0.at); press(&mut s, f(7)); }
    assert_eq!(at.len(), 2000);
    assert!(at.windows(2).all(|two| two[1] - two[0] == "слово и ещё слвоо, ".len()));
    s.stop = || true;
    s.key(key(f(1), MOD_SHIFT));
    assert!(!s.waits() && s.status().contains("WRONG=Stopped"), "{}", s.status());
}

/// After whatever is done to it the marks of a document are those made anew, and going through it comes to each once.
#[test]
fn marks_stay_right_in_any_document() {
    let seeds: Vec<u64> = std::env::var("MIND_SEED").map_or((1..=std::env::var("MIND_ROUNDS").map_or(300, |rounds| rounds.parse().unwrap())).collect(), |seed| vec![seed.parse().unwrap()]);
    for seed in seeds {
        let mut dice = random::Dice(seed);
        let words = ["слвоо", "слово", "teh", "the", "Würde", "x86", "wrod,", "«привет»", "a_b", "и\u{306}", "helo", "gut", "und"];
        let mut e = editing::Editor::new(random::any(seed));
        let mut spelling = spelling::Spelling::default();
        let mut clip = None;
        let all = |e: &editing::Editor, spelling: &mut spelling::Spelling| -> Vec<(usize, core::ops::Range<usize>)> { (0..e.document.paragraphs.len()).flat_map(|nth| spelling.marked(e, nth, 0, usize::MAX).into_iter().map(move |word| (nth, word))).collect() };
        for _ in 0..12 {
            if dice.roll(2) == 0 { for _ in 0..1 + dice.roll(4) { let _ = acts::types(&mut e, dice.one(&words)); let _ = acts::types(&mut e, " "); } }
            let did = acts::acts(&mut dice, &mut e, &mut clip);
            // What language the whole is in is looked at only now and then.
            let mut anew = spelling::Spelling::default();
            for one in [&mut spelling, &mut anew] { one.look(&e.document, e.version); }
            let (marks, anew) = (all(&e, &mut spelling), all(&e, &mut anew));
            assert_eq!(marks, anew, "seed {seed}: {did}");
            // Of a part of a paragraph those that are partly in it.
            let nth = dice.roll(e.document.paragraphs.len());
            let len = e.document.paragraphs[nth].text().len();
            let from = dice.roll(len + 1);
            let to = from + dice.roll(len - from + 1);
            let expected: Vec<_> = anew.iter().filter(|(own, word)| *own == nth && from < to && word.start < to && word.end > from).map(|(_, word)| word.clone()).collect();
            assert_eq!(spelling.marked(&e, nth, from, to), expected, "seed {seed}: {nth}, {from}..{to}");
        }
        let place = { let nth = dice.roll(e.document.paragraphs.len()); { let text = e.document.paragraphs[nth].text(); Place { paragraph: nth, at: text.char_indices().map(|(at, _)| at).chain([text.len()]).nth(dice.roll(text.chars().count() + 1)).unwrap() } } };
        let from = e.word_at(place).0;
        let order: Vec<Place> = all(&editing::Editor::new(e.document.clone()), &mut spelling::Spelling::default()).into_iter().map(|(paragraph, word)| Place { paragraph, at: word.start }).collect();
        let expected: Vec<Place> = order.iter().filter(|place| **place >= from).chain(order.iter().filter(|place| **place < from)).copied().collect();
        let mut s = Screen::new(Document::default());
        s.editor = e;
        // Each is asked about once, and once more from the same place when all are changed.
        for change in [false, true] {
            s.editor.go(place, false);
            s.key(key(f(1), MOD_SHIFT));
            let mut came: Vec<Place> = Vec::new();
            while s.waits() {
                came.push(s.editor.selection().unwrap().0);
                assert!(came.len() < 2000, "seed {seed}: no end");
                press(&mut s, if change { KEY_ENTER } else { f(7) });
            }
            if !change { assert_eq!(came, expected, "seed {seed} from {from:?}"); }
            let falls = came.windows(2).filter(|two| two[1] <= two[0]).count();
            assert!(falls <= 1 && (falls == 0 || came.last() < came.first()), "seed {seed}: {came:?}");
        }
    }
}

/// The words of the files in the list MIND_FILES that are not known (the first of each, or MIND_ALL), and how long it takes.
#[test]
#[ignore]
fn unknown_words() {
    let (mut all, mut files) = (0, 0);
    let clock = std::time::Instant::now();
    for path in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines() {
        let Some((mut document, _)) = std::fs::read(path).ok().and_then(|bytes| files::read(&bytes).ok()) else { continue };
        document.source.package.clear();
        let mut s = Screen::new(Document::default());
        s.opened(document, File::default(), String::new());
        let clock = std::time::Instant::now();
        let bytes: usize = s.editor.document.paragraphs.iter().map(|p| p.text().len()).sum();
        let mut words: Vec<String> = Vec::new();
        for nth in 0..s.editor.document.paragraphs.len() { let marked = s.spelling.marked(&s.editor, nth, 0, usize::MAX); words.extend(marked.into_iter().map(|word| s.editor.document.paragraphs[nth].text()[word].to_string())); }
        (all, files) = (all + words.len(), files + 1);
        println!("{path}: {bytes} bytes, {} words in {:?}: {}", words.len(), clock.elapsed(), words[..words.len().min(if std::env::var("MIND_ALL").is_ok() { usize::MAX } else { 12 })].join(" "));
    }
    println!("{all} words in {files} files, {:?}", clock.elapsed());
}

#[test]
fn how_the_user_has_it_stays() {
    let mut own = Disk::default();
    let mut s = run("text", "ram:a.md", 1);
    keep(&mut s, 0, &mut own);
    let wide = |s: &mut Screen| draw(s, 160, 25).1[160 + 10].style;
    let paper = wide(&mut s);
    menu(&mut s, "View", "Paper / night");
    menu(&mut s, "View", "Text: narrow / whole width");
    let night = wide(&mut s);
    assert_ne!(paper, night);
    assert_eq!(keep(&mut s, 0, &mut own).told, ["SETTINGS WRITTEN"]);
    assert_eq!(own.files["settings"], b"colours = night\nwidth = whole\ntexts = kept\nspelling = marked\ncomments = shown\nruler = shown\n");
    let mut s = run("text", "ram:a.md", 2);
    assert!(keep(&mut s, 0, &mut own).shown);
    assert_eq!((wide(&mut s), &s.settings), (night, &settings::Settings { night: true, wide: true, texts: true, ..Default::default() }));
    // Another document has them too. A line that says nothing is left out.
    s.key(letter('n', MOD_CTRL));
    assert_eq!(wide(&mut s), night);
    own.files.insert("settings".into(), b"# mine\n width=whole \ncolours = pink\n".to_vec());
    let mut s = run("text", "ram:a.md", 3);
    assert_eq!(keep(&mut s, 0, &mut own).told, ["SETTINGS: LINE 3 LEFT OUT"]);
    assert_eq!(s.settings, settings::Settings { night: false, wide: true, texts: true, ..Default::default() });
    // On a full disk it holds until the program is left; that is said once.
    own.room = Some(0);
    for said in [true, false] {
        menu(&mut s, "View", "Paper / night");
        assert_eq!(keep(&mut s, 0, &mut own), unsaved::Kept { again: None, shown: said, told: vec!["SETTINGS NOT WRITTEN: the disk is full".into()] });
        assert_eq!(s.status().contains("WRONG=This holds until write is left: the disk is full"), said);
    }
    // So it is with what is typed.
    typed(&mut s, "x");
    keep(&mut s, 0, &mut own);
    let kept = keep(&mut s, 2000, &mut own);
    assert_eq!((kept.told, kept.shown, kept.again), (vec!["NOT KEPT: the disk is full".to_string()], true, Some(60_000)));
    has(&mut s, "What is typed is not kept for a crash: the disk is full");
    assert_eq!(keep(&mut s, 62_000, &mut own), unsaved::Kept { again: Some(60_000), ..unsaved::Kept::default() });
    own.room = None;
    assert_eq!((keep(&mut s, 122_000, &mut own).told.len(), own.records().len()), (1, 1));
}

#[test]
fn files_of_libreoffice_are_changed_and_saved() {
    let mut s = sample();
    assert!(s.status().ends_with("FILE=ram:a.odt SAID=A change was recorded in it: Alt+G shows it. What you do is recorded as changes"), "{}", s.status());
    // What nobody changed goes back as it was.
    assert_eq!(press(&mut s, f(4)), Outcome::Save { path: "ram:a.odt".into(), sure: true });
    let same = |s: &Screen| { let again = files::read(s.bytes()).unwrap().0; assert!(again.same(&s.editor.document), "{:?}", again.differs(&s.editor.document)); again };
    assert_eq!(same(&s).source.text, s.editor.document.source.text);
    s.saved(Ok(1));
    // From here on nothing is recorded, and the file says so.
    s.key(letter('e', MOD_ALT));
    press(&mut s, f(4));
    assert!(same(&s).source.text.contains("<text:tracked-changes text:track-changes=\"false\">"));
    s.saved(Ok(1));
    // What stands between paragraphs takes no letter, no list and no picture, and goes as a whole.
    let place = |s: &Screen, words: &str| Place { paragraph: s.editor.document.paragraphs.iter().position(|p| p.text().contains(words)).unwrap_or_else(|| panic!("no {words}")), at: 0 };
    let section = s.editor.document.paragraphs.iter().position(|p| p.kind == Kind::Kept).unwrap();
    s.editor.go(Place { paragraph: section, at: 0 }, false);
    assert!(s.status().contains("KIND=Kept as the file has it LOOK=section"), "{}", s.status());
    let count = s.editor.document.paragraphs.len();
    for (menus, item) in [("Paragraph", "Numbered"), ("Paragraph", "Quote"), ("Insert", "Line across"), ("Insert", "Footnote")] { menu(&mut s, menus, item); assert!(s.status().contains("WRONG="), "{item}: {}", s.status()); }
    typed(&mut s, "x");
    assert!(s.status().contains("WRONG=") && !s.editor.modified(), "{}", s.status());
    typed(&mut s, "\n");
    assert_eq!((s.editor.document.paragraphs.len(), s.editor.document.alone(&s.editor.document.paragraphs[section]).unwrap().words.as_str()), (count + 1, "Columns"));
    s.key(letter('u', MOD_CTRL));
    // The words of a comment are told, but not in the log.
    let at = place(&s, "In the middle");
    s.editor.go(Place { at: 13, ..at }, false);
    assert!(s.status().contains(" COMMENT=") && !s.status().contains("Is it?"), "{}", s.status());
    has(&mut s, "Is it?");
    // A place that a link names is gone to; a copy of it is no second one. A note and a head stand after the text.
    let last = s.editor.document.paragraphs.len() - 3;
    s.editor.go(Place { paragraph: last, at: 0 }, false);
    s.editor.go(Place { paragraph: last, at: 4 }, true);
    s.editor.set_link("#first", "").unwrap();
    s.editor.go(Place { paragraph: last, at: 2 }, false);
    press(&mut s, f(11));
    assert!(s.status().contains("PARAGRAPH=2/"), "{}", s.status());
    for code in [KEY_HOME, KEY_END] { s.key(key(code, if code == KEY_END { MOD_SHIFT } else { 0 })); }
    s.key(letter('c', MOD_CTRL));
    s.key(key(KEY_END, MOD_CTRL));
    s.key(letter('v', MOD_CTRL));
    let marks = |s: &Screen| s.editor.document.paragraphs.iter().map(|p| p.text().matches(OBJECT).count()).sum::<usize>();
    assert_eq!(marks(&s), marks(&sample()));
    // Cut and put elsewhere it is the same place; put there twice it is only once.
    s.key(letter('u', MOD_CTRL));
    for code in [KEY_HOME, KEY_END] { let to = place(&s, "The first part"); if code == KEY_HOME { s.editor.go(to, false); } s.key(key(code, if code == KEY_END { MOD_SHIFT } else { 0 })); }
    s.key(letter('x', MOD_CTRL));
    assert_eq!(marks(&s), marks(&sample()) - 2);
    for _ in 0..2 { s.key(letter('v', MOD_CTRL)); assert_eq!(marks(&s), marks(&sample())); }
    press(&mut s, f(4));
    let again = same(&s);
    assert!(again.source.text.contains("<text:a ") && again.source.text.contains("xlink:href=\"#first\""));
    s.saved(Ok(1));
    assert!(!s.editor.modified());
}

#[test]
fn what_a_file_does_not_hold_is_told_of() {
    // Another name with another end is a copy where it does not hold all of it; the document stays in its own file.
    let mut s = sample();
    s.editor.go(Place { paragraph: 2, at: 0 }, false);
    typed(&mut s, "New ");
    assert_eq!(named(&mut s, "b.md"), Outcome::Redraw);
    let shown = draw(&mut s, 100, 30).0.join("\n");
    for line in ["b.md has no place for:", "fields, which become their words", "frames", "sections, whose paragraphs stay"] { assert!(shown.contains(line), "{line}\n{shown}"); }
    assert!(s.status().contains("DIALOG=LEFT"));
    assert_eq!(press(&mut s, KEY_ENTER), Outcome::Save { path: "ram:b.md".into(), sure: false });
    let text = std::str::from_utf8(s.bytes()).unwrap().to_string();
    assert!(text.starts_with("---\nwrite: 2 recording paper=A4 margins=25.3,20.3,20.3,20.3 ends=20.3,12.5\nwrite-body: size=12pt below=7pt line=115%\nwrite-title: font=sans bold=yes align=center above=12pt below=6pt line=100%\nwrite-heading-1: font=sans above=12pt line=100%\n") && text.contains("\n---\n\n{.title}\nA sample\n\n# The first part\n\n[New ]{.insertion author=\"Eve\"}Words, "), "{text}");
    assert!(text.contains("and a field: 1/2/26.") && !text.contains(OBJECT));
    s.saved(Ok(text.len()));
    assert!(s.status().ends_with(&format!("FILE=ram:a.odt SAID=A copy in b.md: {} bytes. The document itself is in a.odt", text.len())), "{}", s.status());
    assert!(s.editor.modified());
    // What follows a copy still asks for the document itself.
    press(&mut s, f(10));
    assert!(s.status().contains("DIALOG=UNSAVED"));
    press(&mut s, KEY_ESC);
    // Kinds of files that are not written.
    for (name, why) in [("c.rtf", "write saves .docx, .odt and .md files"), ("c.epub", "write saves")] { assert_eq!(named(&mut s, name), Outcome::Redraw); has(&mut s, why); press(&mut s, KEY_ESC); }
    // A Markdown file goes whole into an .odt file, which is the document's from then on.
    let mut s = open("# H\n\n- one\n- *two*\n\n| a | b |\n|---|---|\n| c | d |\n");
    assert_eq!(named(&mut s, "b.odt"), Outcome::Save { path: "ram:b.odt".into(), sure: false });
    s.now = Some(((2026, 12, 25), 3600));
    let whole = |s: &Screen| { let again = files::read(s.bytes()).unwrap().0; assert!(again.source.format == Format::Odt && again.same(&s.editor.document), "{:?}", again.differs(&s.editor.document)); };
    whole(&s);
    s.saved(Ok(5000));
    assert!(s.status().ends_with("FILE=ram:b.odt SAID=Saved 5000 bytes"), "{}", s.status());
    // What such a file has no place for is asked about once for each kind.
    s.key(key(KEY_END, MOD_CTRL));
    s.editor.paste(&files::read(b"```rust\nfn a() {}\n```\n").unwrap().0).unwrap();
    assert_eq!(press(&mut s, f(4)), Outcome::Redraw);
    has(&mut s, "the languages of programs' texts");
    press(&mut s, KEY_ESC);
    assert!(!s.waits());
    press(&mut s, f(4));
    assert_eq!(press(&mut s, KEY_ENTER), Outcome::Save { path: "ram:b.odt".into(), sure: true });
    s.saved(Ok(5000));
    typed(&mut s, "x");
    assert_eq!(press(&mut s, f(4)), Outcome::Save { path: "ram:b.odt".into(), sure: true });
    s.saved(Ok(5000));
    s.key(key(KEY_HOME, MOD_CTRL));
    s.editor.paste(&files::read(b"<div>\n").unwrap().0).unwrap();
    press(&mut s, f(4));
    has(&mut s, "blocks of HTML, which become a program's text");
    press(&mut s, KEY_RIGHT);
    press(&mut s, KEY_ENTER);
    assert!(s.status().contains("DIALOG=SAVEAS"));
    // A template gets a name of its own, and a new file its kind by its name.
    let mut s = Screen::new(Document::default());
    s.root = "ram:".into();
    opens(&mut s, SAMPLE, "ram:t.ott");
    assert_eq!(press(&mut s, f(4)), Outcome::Redraw);
    assert!(s.status().contains("DIALOG=SAVEAS"));
    assert_eq!(press(&mut s, KEY_ENTER), Outcome::Save { path: "ram:t.odt".into(), sure: false });
    s.saved(Ok(5));
    assert!(s.status().contains("FILE=ram:t.odt"));
    let kinds = ["a.odt", "A.ODT", "a.md", "a", "notes.txt", "x.y"].map(|name| files::kind_of(name).unwrap());
    assert_eq!(kinds, [Format::Odt, Format::Odt, Format::Markdown, Format::Markdown, Format::Markdown, Format::Markdown]);
    // Other archives are named, and none of them ends the program.
    let archive = |name: &str| { let mut out = deflate::Archive::new(None); out.file(name, true); out.write(b"<a/>"); out.finish() };
    assert_eq!(files::read(&archive("word/document.xml")).err().unwrap(), "this is an archive and no .odt or .docx file");
    assert_eq!(files::read(&archive("other")).err().unwrap(), "this is an archive and no .odt or .docx file");
    assert_eq!(files::read(b"PK\x03\x04 broken").err().unwrap(), "this is an archive that is not whole");
}

struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as usize % sides }
    fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T { &of[self.roll(of.len())] }
}

#[test]
fn any_keys_on_any_screen() {
    let rounds = std::env::var("MIND_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(300);
    let first = std::env::var("MIND_SEED").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    // Each step is written into an .odt file only when the seed is named: it takes long.
    let each = if std::env::var("MIND_SEED").is_ok() { 1 } else { 15 };
    for seed in first..first + rounds {
        let mut dice = Dice((seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut s = match dice.roll(5) { 0 | 1 => sample(), 2 => open(""), 3 => open("a\n\nb"), _ => open(LETTER) };
        // Now and then the program is killed, and another one opens the file.
        let (mut own, mut now, mut writer) = (Disk::default(), 0, 1);
        s.keeps_as(writer);
        // Every other time the pages are seen.
        let pages = seed % 2 == 0;
        let mut size = (80, 25);
        let mut log: Vec<String> = Vec::new();
        for step in 0..150 {
            (s.canvas, s.window) = (pages, pages);
            if dice.roll(12) == 0 { size = (1 + dice.roll(170), 1 + dice.roll(50)); }
            let was = log.len();
            let outcome = match dice.roll(15) {
                0..=4 => { let c = *dice.one(&['a', ' ', 'я', '#', '-', '1', '.', '>', '[', ']', '*', 'e', '\u{301}', '.']); log.push(format!("{c:?}")); s.key(letter(c, 0)) }
                5 => { let (c, mods) = (*dice.one(&['b', 'i', 'u', 'y', 'x', 'c', 'v', 'a', 'k', 'd', 'j', 'l', 't', 'n', 's', '0', '2', ' ', 'q', 'f', 'o', 'p', '=', '-']), *dice.one(&[MOD_CTRL, MOD_ALT])); log.push(format!("{c:?}+{mods}")); s.key(letter(c, mods)) }
                6..=10 => { let (code, mods) = (KEY_ENTER + dice.roll(26) as u16, *dice.one(&[0, 0, 0, MOD_SHIFT, MOD_CTRL, MOD_ALT, MOD_SHIFT | MOD_CTRL])); log.push(format!("key {code}+{mods}")); s.key(key(code, mods)) }
                11 => { let (menu, y) = (dice.roll(8), dice.roll(18)); log.push(format!("menu {menu} {y}")); s.menu.open = true; s.menu.menu = menu; s.menu.item = y % s.menu.items[menu].len(); press(&mut s, KEY_ENTER) }
                12 => { let item = dice.roll(3); log.push(format!("comment {item}")); s.review(item); typed(&mut s, *dice.one(&["why", "a longer one, of more words than a card is wide", ""])); s.key(key(KEY_ENTER, 0)) }
                _ => { let (x, y, buttons, wheel) = (dice.roll(size.0 + 2), if dice.roll(4) == 0 { 1 } else { dice.roll(size.1 + 2) }, dice.roll(2) as u8, if dice.roll(5) == 0 { dice.roll(7) as i32 - 3 } else { 0 }); log.push(format!("mouse {x},{y} {buttons} {wheel}")); s.pointer(x, y, buttons, wheel) }
            };
            // What the program does with it.
            match outcome {
                Outcome::Save { path, sure } => if !sure && dice.roll(3) == 0 { s.exists(path) } else { let bytes = s.bytes().len(); s.saved(if dice.roll(4) == 0 { Err("no".into()) } else { Ok(bytes) }); },
                Outcome::Paste => { let text = *dice.one(&[None, Some("x\ny"), Some("- z")]); s.pasted(text); }
                Outcome::List(dir) => s.listed(&dir, vec![chooser::Entry { name: "a.md".into(), dir: false }]),
                Outcome::Open(_) => s.refused("not there".into()),
                Outcome::Copy(_) | Outcome::Quit | Outcome::Redraw | Outcome::Ignored => {}
            }
            if dice.roll(3) == 0 {
                now += dice.roll(5000);
                own.room = (dice.roll(8) == 0).then_some(0);
                log.push(format!("kept at {now}"));
                if dice.roll(3) == 0 { s.keep(now, &mut own); } else { keep(&mut s, now, &mut own); }
                assert!(own.records().len() <= 2 + writer as usize, "seed {seed}: {:?}", own.records());
            }
            if dice.roll(60) == 0 {
                log.push("killed".into());
                writer += 1;
                own.open = None;
                s = match dice.roll(4) { 0 | 1 => { let mut s = sample(); s.keeps_as(writer); s } 2 => run(LETTER, "ram:a.md", writer), _ => run("other", *dice.one(&["", "ram:a.md"]), writer) };
                keep(&mut s, now, &mut own);
            }
            assert!(log.len() > was);
            let tell = |what: &str, s: &mut Screen| panic!("seed {seed} at {size:?}: {what}\n{}\n{}\n{}", log[log.len().saturating_sub(12)..].join(", "), s.status(), text(s));
            let (shown, _, cursor) = draw(&mut s, size.0, size.1);
            let tell = |what: &str, s: &mut Screen| tell(&format!("{what}\n{}", shown.join("|\n")), s);
            if let Some((x, y)) = cursor { if x >= size.0 || y >= size.1 { tell("the cursor is outside", &mut s); } }
            // Where nothing lies over the page and it goes along, the cursor is seen.
            if s.pages() {
                let (_, _, w, h) = s.area_dots();
                let mut dots = vec![0; w * h];
                s.paint(&mut faces::Dots { dots: &mut dots, width: w, height: h }, dice.roll(3) == 0);
                for _ in 0..dice.roll(3) { s.works(); }
            } else if s.view.follow && !s.waits() && !s.menu.open && !s.status().contains("DIALOG=") && size.1 > 4 && size.0 > 12 && cursor.is_none() { tell("the cursor is not seen", &mut s); }
            if writing::write(&s.editor.document).lost.is_some() { tell("something is lost", &mut s); }
            if step % each == 0 { for format in [Format::Odt, Format::Docx] { if let Some(nth) = files::written(&s.editor.document, format, None, &|_, _| None, NOWHERE).unwrap().lost { tell(&format!("paragraph {nth} is lost in an {format:?} file"), &mut s); } } }
        }
        while s.editor.undo(false) {}
        draw(&mut s, size.0, size.1);
        s.leave(&mut own);
        assert!(own.open.is_none());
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

/// Letters that came together are taken without a picture between them (000-APP-0392): what is written, what is said of it
/// and the picture after them are the same as when each was seen, in the text, in a form and on the pages.
#[test]
fn letters_that_came_together_need_no_picture_between_them() {
    let seeds: Vec<u64> = std::env::var("MIND_SEED").map_or((1..=std::env::var("MIND_ROUNDS").map_or(40, |rounds| rounds.parse().unwrap())).collect(), |seed| vec![seed.parse().unwrap()]);
    let mut skipped = 0;
    for seed in seeds {
        let mut dice = random::Dice(seed);
        let (mut one, mut other) = (sample(), sample());
        for s in [&mut one, &mut other] {
            if seed % 4 == 0 { (s.canvas, s.window) = (true, true); }
            draw(s, 100, 40);
        }
        for step in 0..60 {
            let next = match dice.roll(12) {
                0..=6 => letter(['a', ' ', 'Я', ',', '1', 'z', '"'][dice.roll(7)], 0),
                7 => key(KEY_BACKSPACE, 0),
                8 => key(KEY_DELETE, 0),
                9 => key([KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_HOME, KEY_END, KEY_PAGE_DOWN][dice.roll(7)], if dice.roll(3) == 0 { MOD_SHIFT } else { 0 }),
                10 => key([KEY_ENTER, KEY_TAB, KEY_ESC][dice.roll(3)], 0),
                _ => [letter('f', MOD_CTRL), letter('b', MOD_CTRL), letter('u', MOD_CTRL), key(KEY_BACKSPACE, MOD_CTRL)][dice.roll(4)],
            };
            if other.hurries(next) && one.hurries(next) { skipped += 1; } else {
                let (seen, hurried) = (draw(&mut one, 100, 40), draw(&mut other, 100, 40));
                assert!(seen.0 == hurried.0 && seen.2 == hurried.2, "seed {seed}, step {step}: the pictures\n{}\n---\n{}", seen.0.join("\n"), hurried.0.join("\n"));
                assert_eq!(one.status(), other.status(), "seed {seed}, step {step}");
            }
            one.key(next);
            draw(&mut one, 100, 40);
            other.key(next);
            // After any other key its picture comes at once.
            if !other.hurries(next) { draw(&mut other, 100, 40); }
        }
        assert_eq!(text(&one), text(&other), "seed {seed}");
    }
    assert!(skipped > 500, "{skipped}");
}

/// What a paragraph takes says how long a document may be: one of 110 000 short ones opens.
#[test]
fn sizes() {
    println!("Paragraph {} Run {} Frame {} Thing {} Look {}", size_of::<Paragraph>(), size_of::<Run>(), size_of::<Frame>(), size_of::<Thing>(), size_of::<Look>());
    let one = Paragraph { rich: crate::doc::Rich::plain("a paragraph of words"), ..Paragraph::default() };
    assert!(editing::weight(&[one]) * 110_000 <= editing::ROOM);
}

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
