//! Host tests of `calc`'s screen (259-APP-0289): typing, pointing, selecting, copies, fills, undo against a book kept
//! beside it, dialogs, the mouse, and drawing on screens of any size.
#![allow(dead_code)]
extern crate alloc;
#[path = "../common/abi.rs"]
mod abi;
#[path = "../calc/src/book.rs"]
mod book;
#[path = "../calc/src/column.rs"]
mod column;
#[path = "../calc/src/chart.rs"]
mod chart;
#[path = "../calc/src/charting.rs"]
mod charting;
#[path = "../libmind/src/charset.rs"]
mod charset;
#[path = "../libmind/src/chooser.rs"]
mod chooser;
#[path = "../calc/src/csv.rs"]
mod csv;
#[path = "../calc/src/cell_styles.rs"]
mod cell_styles;
#[path = "../calc/src/conditions.rs"]
mod conditions;
#[path = "../calc/src/face.rs"]
mod face;
#[path = "../calc/src/dates.rs"]
mod dates;
#[path = "../libmind/src/deflate.rs"]
mod deflate;
#[path = "../calc/src/entry.rs"]
mod entry;
#[path = "../calc/src/eval.rs"]
mod eval;
#[path = "../calc/src/files.rs"]
mod files;
#[path = "../libmind/src/form.rs"]
mod form;
#[path = "../calc/src/filters.rs"]
mod filters;
#[path = "../calc/src/format.rs"]
mod format;
#[path = "../calc/src/formula.rs"]
mod formula;
#[path = "../calc/src/lines.rs"]
mod lines;
#[path = "../calc/src/functions.rs"]
mod functions;
#[path = "../calc/src/kept.rs"]
mod kept;
#[path = "../calc/src/readers.rs"]
mod readers;
#[path = "../calc/src/rules.rs"]
mod rules;
#[path = "../calc/src/ruling.rs"]
mod ruling;
#[path = "../libmind/src/fs/volumes.rs"]
mod fs;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/keys.rs"]
mod keys;
#[path = "../calc/src/number_styles.rs"]
mod number_styles;
#[path = "../calc/src/ods.rs"]
mod ods;
#[path = "../calc/src/ods_charts.rs"]
mod ods_charts;
#[path = "../calc/src/package.rs"]
mod package;
#[path = "../calc/src/xlsx.rs"]
mod xlsx;
#[path = "../calc/src/xlsx_charts.rs"]
mod xlsx_charts;
#[path = "../calc/src/xlsx_filters.rs"]
mod xlsx_filters;
#[path = "../calc/src/xlsx_rules.rs"]
mod xlsx_rules;
#[path = "../calc/src/xlsx_styles.rs"]
mod xlsx_styles;
#[path = "../calc/src/xlsx_tables.rs"]
mod xlsx_tables;
#[path = "../calc/src/screen.rs"]
mod screen;
#[path = "../calc/src/script.rs"]
mod script;
#[path = "../calc/src/sieve.rs"]
mod sieve;
#[path = "../calc/src/text_form.rs"]
mod text_form;
#[path = "../libmind/src/tui/mod.rs"]
mod tui;
#[path = "../libmind/src/util.rs"]
mod util;
#[path = "../calc/src/value.rs"]
mod value;
#[path = "../libmind/src/waiting.rs"]
mod waiting;
#[path = "../calc/src/work.rs"]
mod work;
#[path = "../calc/src/wire.rs"]
mod wire;
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[path = "../libmind/src/unsaved.rs"]
mod unsaved;
#[path = "own_disk.rs"]
mod own_disk;
#[path = "../libmind/src/xml.rs"]
mod xml;
#[path = "../libmind/src/zip.rs"]
mod zip;
mod maths {
    macro_rules! of { ($($name:ident $method:ident),*) => { $(pub fn $name(x: f64) -> f64 { x.$method() })* } }
    of!(acos acos, asin asin, atan atan, ceil ceil, cos cos, exp exp, fabs abs, floor floor, log ln, log10 log10, log2 log2, round round, sin sin, sqrt sqrt, tan tan, trunc trunc);
    pub fn atan2(y: f64, x: f64) -> f64 { y.atan2(x) }
    pub fn fmod(x: f64, y: f64) -> f64 { x % y }
    pub fn pow(x: f64, y: f64) -> f64 { x.powf(y) }
}
const CLIPBOARD: usize = 65536;

use abi::*;
use std::collections::BTreeMap;
use book::Book;
use book::all_of;
use face::{Face, Side};
use lines::Lines;
use own_disk::Disk;
use formula::{column_name, read_range, Area, At, COLUMNS, ROWS};
use keys::{event, Key};
use screen::{Outcome, Screen};
use tui::{Cell, Grid, CLASSIC};
use value::{Locale, Value};
use work::{area_name, Find, Place, What, Whole, Work};

fn new() -> Screen { let mut screen = Screen::new(Work::new(Book::new("Sheet1", Locale::default()))); draw(&mut screen, 80, 25); screen }
fn key(code: u16, mods: u8) -> Key { Key(event(code, 0, mods)) }
fn letter(c: char, mods: u8) -> Key { Key(event(0, c as u32, mods)) }
fn press(screen: &mut Screen, code: u16) -> Outcome { screen.key(key(code, 0)) }
fn ctrl(screen: &mut Screen, c: char) -> Outcome { screen.key(letter(c, MOD_CTRL)) }
fn f(n: u16) -> u16 { KEY_F1 + n - 1 }
/// Types a text; `\n` is Enter, `\t` Tab.
fn typed(screen: &mut Screen, text: &str) { for c in text.chars() { match c { '\n' => screen.key(Key(event(KEY_ENTER, '\n' as u32, 0))), '\t' => screen.key(Key(event(KEY_TAB, '\t' as u32, 0))), c => screen.key(letter(c, 0)) }; } }
fn draw(screen: &mut Screen, cols: usize, rows: usize) -> (Vec<String>, Vec<Cell>, Option<(usize, usize)>) {
    let mut cells = vec![Cell::BLANK; cols * rows];
    let cursor = { let mut grid = Grid::new(&mut cells, cols, rows); screen.draw(&mut grid, &CLASSIC) };
    (cells.chunks(cols).map(|row| row.iter().map(|cell| cell.ch).collect()).collect(), cells, cursor)
}
fn seen(screen: &mut Screen, text: &str) -> bool { draw(screen, 80, 25).0.iter().any(|line| line.contains(text)) }
fn at(name: &str) -> At { area(name).single().unwrap() }
fn area(name: &str) -> Area { read_range(name, At { sheet: 0, column: 0, row: 0 }, &Book::new("Sheet1", Locale::default())).unwrap() }
fn goto(screen: &mut Screen, name: &str) { press(screen, f(5)); typed(screen, name); typed(screen, "\n"); }
fn shown(screen: &Screen, name: &str) -> String { screen.work.book.shown(at(name)).0 }
fn text(screen: &Screen, name: &str) -> String { screen.work.book.typed_text(at(name)) }
fn selected(screen: &Screen) -> String { area_name(screen.work.place.area()) }

#[test]
fn typing_goes_on() {
    let mut s = new();
    // Tab goes right, Enter back under the first one.
    typed(&mut s, "Item\tPrice\tCount\nTea\t2.5\t4\nMilk\t1,200.5\t2\n");
    assert_eq!((selected(&s).as_str(), shown(&s, "B3").as_str()), ("A4", "1200.5"));
    goto(&mut s, "D2");
    typed(&mut s, "=B2*C2\n");
    assert_eq!((shown(&s, "D2").as_str(), selected(&s).as_str()), ("10", "D3"));
    // An arrow ends a number, but goes along a text that is edited.
    typed(&mut s, "77");
    press(&mut s, KEY_LEFT);
    assert_eq!((shown(&s, "D3").as_str(), selected(&s).as_str()), ("77", "C3"));
    press(&mut s, f(2));
    press(&mut s, KEY_LEFT);
    typed(&mut s, "9\n");
    assert_eq!(shown(&s, "C3"), "92");
    // Esc leaves the cell as it was; Del empties it; what is typed takes its place.
    goto(&mut s, "A2");
    typed(&mut s, "Coffee");
    press(&mut s, KEY_ESC);
    assert_eq!(shown(&s, "A2"), "Tea");
    press(&mut s, KEY_DELETE);
    assert_eq!(shown(&s, "A2"), "");
    // A formula left open is closed; a wrong one stays to be mended, with the cursor at the place.
    goto(&mut s, "A9");
    typed(&mut s, "=SUM(B2:B3,(1+2\n");
    assert_eq!((shown(&s, "A9").as_str(), text(&s, "A9").as_str()), ("1206", "=SUM(B2:B3,(1+2))"));
    typed(&mut s, "=1+*2\n");
    assert!(s.status().contains("ENTRY==1+*2 WRONG="), "{}", s.status());
    assert_eq!(shown(&s, "A10"), "");
    press(&mut s, KEY_DELETE);
    typed(&mut s, "\n");
    assert_eq!(shown(&s, "A10"), "3");
    // Unchanged, it is no step.
    let steps = s.work.steps();
    goto(&mut s, "A10");
    press(&mut s, f(2));
    typed(&mut s, "\n");
    assert_eq!(s.work.steps(), steps);
}

#[test]
fn cells_are_pointed_at() {
    let mut s = new();
    typed(&mut s, "1\n2\n3\n");
    goto(&mut s, "C5");
    typed(&mut s, "=SUM(");
    press(&mut s, KEY_LEFT);
    press(&mut s, KEY_LEFT);
    assert!(s.status().contains("ENTRY==SUM(A5"), "{}", s.status());
    s.key(key(KEY_UP, MOD_CTRL));
    s.key(key(KEY_UP, MOD_CTRL | MOD_SHIFT));
    assert!(s.status().contains("ENTRY==SUM(A3:A1") || s.status().contains("ENTRY==SUM(A1:A3"), "{}", s.status());
    typed(&mut s, ")*");
    press(&mut s, KEY_UP);
    press(&mut s, f(4));
    assert!(s.status().ends_with("*$C$4"), "{}", s.status());
    press(&mut s, f(4));
    press(&mut s, f(4));
    assert!(s.status().ends_with("*$C4"), "{}", s.status());
    press(&mut s, f(4));
    press(&mut s, KEY_BACKSPACE);
    press(&mut s, KEY_BACKSPACE);
    typed(&mut s, "2\n");
    assert_eq!((text(&s, "C5").as_str(), shown(&s, "C5").as_str()), ("=SUM(A1:A3)*2", "12"));
    // Names of functions are offered and finished by Tab.
    goto(&mut s, "D1");
    typed(&mut s, "=aver");
    assert!(seen(&mut s, "Tab: AVERAGE("));
    typed(&mut s, "\tA1:A3\n");
    assert_eq!(text(&s, "D1"), "=AVERAGE(A1:A3)");
    // In a text in quotes nothing is pointed at: the arrow ends the typing, and the formula is wrong.
    typed(&mut s, "=\"a+");
    press(&mut s, KEY_LEFT);
    assert!(s.status().contains("WRONG="), "{}", s.status());
    press(&mut s, KEY_ESC);
    // Another sheet.
    s.key(key(KEY_F1 + 8, 0));
    press(&mut s, KEY_ESC);
    s.work.add_sheet("My sheet").unwrap();
    s.key(key(f(6), 0));
    goto(&mut s, "E1");
    typed(&mut s, "=1+");
    s.key(key(KEY_PAGE_DOWN, MOD_CTRL));
    press(&mut s, KEY_DOWN);
    press(&mut s, KEY_DOWN);
    typed(&mut s, "\n");
    assert_eq!(text(&s, "E1"), "=1+'My sheet'!A2");
    assert!(s.status().starts_with("SHEET=Sheet1 AT=E2"), "{}", s.status());
}

#[test]
fn selecting_and_moving() {
    let mut s = new();
    typed(&mut s, "a\tb\tc\nd\te\tf\n\n\nx\n");
    goto(&mut s, "A1");
    s.key(key(KEY_RIGHT, MOD_CTRL));
    assert_eq!(selected(&s), "C1");
    s.key(key(KEY_RIGHT, MOD_CTRL));
    assert_eq!(selected(&s), "XFD1");
    s.key(key(KEY_LEFT, MOD_CTRL));
    s.key(key(KEY_LEFT, MOD_CTRL));
    s.key(key(KEY_DOWN, MOD_CTRL));
    assert_eq!(selected(&s), "A2");
    s.key(key(KEY_DOWN, MOD_CTRL));
    assert_eq!(selected(&s), "A5");
    s.key(key(KEY_DOWN, MOD_CTRL));
    assert_eq!(selected(&s), "A1048576");
    s.key(key(KEY_UP, MOD_CTRL));
    assert_eq!(selected(&s), "A5");
    s.key(key(KEY_END, MOD_CTRL));
    assert_eq!(selected(&s), "C5");
    s.key(key(KEY_HOME, MOD_CTRL));
    s.key(key(KEY_RIGHT, MOD_SHIFT));
    s.key(key(KEY_DOWN, MOD_SHIFT));
    assert_eq!(selected(&s), "A1:B2");
    assert!(seen(&mut s, "Count 4"));
    s.key(letter(' ', MOD_CTRL));
    assert_eq!(selected(&s), "A:B");
    press(&mut s, KEY_DOWN);
    s.key(letter(' ', MOD_SHIFT));
    assert!(selected(&s).contains(':') && s.work.place.area().columns == (0, COLUMNS - 1), "{}", selected(&s));
    ctrl(&mut s, 'a');
    assert_eq!(s.work.place.area().rows, (0, ROWS - 1));
    goto(&mut s, "b2:c3");
    assert_eq!(selected(&s), "B2:C3");
    goto(&mut s, "nowhere");
    assert!(s.status().contains("DIALOG=FORM"));
    assert!(seen(&mut s, "neither a cell nor a name"));
    press(&mut s, KEY_ESC);
    // Far away the screen follows.
    goto(&mut s, "ZZ5000");
    let (lines, ..) = draw(&mut s, 80, 25);
    assert!(lines[2].contains("ZZ") && lines.iter().any(|line| line.starts_with("5000")), "{lines:?}");
    press(&mut s, KEY_PAGE_DOWN);
    assert_eq!(selected(&s), "ZZ5019");
}

#[test]
fn copies_cuts_and_fills() {
    let mut s = new();
    typed(&mut s, "1\t=A1*10\n2\n3\n4\n");
    goto(&mut s, "B1:B4");
    ctrl(&mut s, 'd');
    assert_eq!(["B1", "B2", "B4"].map(|name| text(&s, name)), ["=A1*10", "=A2*10", "=A4*10"]);
    // One cell over all that is selected.
    goto(&mut s, "B1");
    assert_eq!(ctrl(&mut s, 'c'), Outcome::Redraw, "no system clipboard");
    goto(&mut s, "C1:D3");
    ctrl(&mut s, 'v');
    assert_eq!((text(&s, "D3").as_str(), selected(&s).as_str()), ("=C3*10", "C1:D3"));
    // Values only, formats only.
    goto(&mut s, "F1");
    s.key(key(f(9), 0));
    press(&mut s, KEY_RIGHT);
    for _ in 0..5 { press(&mut s, KEY_DOWN); }
    typed(&mut s, "\n");
    assert_eq!(text(&s, "F1"), "10");
    // Cut: what refers to the cells follows, and a second paste has nothing.
    goto(&mut s, "A1:A2");
    ctrl(&mut s, 'x');
    goto(&mut s, "H7");
    ctrl(&mut s, 'v');
    assert_eq!((text(&s, "B1").as_str(), text(&s, "B2").as_str(), text(&s, "B3").as_str(), shown(&s, "H8").as_str(), shown(&s, "A1").as_str()), ("=H7*10", "=H8*10", "=A3*10", "2", ""));
    goto(&mut s, "J1");
    ctrl(&mut s, 'v');
    assert!(s.status().contains("WRONG=nothing was copied"), "{}", s.status());
    for _ in 0..2 { ctrl(&mut s, 'u'); }
    assert_eq!((text(&s, "B1").as_str(), shown(&s, "A1").as_str(), shown(&s, "F1").as_str()), ("=A1*10", "1", ""));
    // Series: numbers, tenths, days, months, a text's number, from two rows at once.
    let mut s = new();
    typed(&mut s, "1\t0.1\t2026-01-31\t2026-01-31\tItem 9\tx\n\t0.2\t\t2026-02-28\n");
    goto(&mut s, "D2");
    typed(&mut s, "2026-02-28\n");
    goto(&mut s, "A1:F4");
    s.key(letter('d', MOD_ALT));
    assert_eq!(["A4", "B3", "B4", "C4", "E3", "F4"].map(|name| shown(&s, name)), ["4", "0.3", "0.4", "2026-02-03", "Item 11", "x"]);
    goto(&mut s, "G1");
    typed(&mut s, "2026-01-15\n2026-03-15\n");
    goto(&mut s, "G1:G4");
    s.key(letter('d', MOD_ALT));
    assert_eq!(shown(&s, "G4"), "2026-07-15");
    goto(&mut s, "A9:B9");
    s.key(letter('r', MOD_ALT));
    assert!(s.status().contains("WRONG=the first cell is empty"));
}

#[test]
fn the_clipboard() {
    let mut s = new();
    s.system = true;
    typed(&mut s, "1.5\tx y\n=A1*2\t\n");
    goto(&mut s, "A1:B2");
    assert_eq!(ctrl(&mut s, 'c'), Outcome::Copy("1.5\tx y\n3\t".into()));
    goto(&mut s, "D1");
    assert_eq!(ctrl(&mut s, 'v'), Outcome::Paste);
    s.pasted(Some("1.5\tx y\n3\t"));
    assert_eq!(text(&s, "D2"), "=D1*2", "its own cells, not their text");
    goto(&mut s, "D5");
    ctrl(&mut s, 'v');
    s.pasted(Some("12%\t2026-12-24\r\n=D5*2\t=(\r\n"));
    assert_eq!(["D5", "E5", "D6", "E6"].map(|name| shown(&s, name)), ["12%", "2026-12-24", "0.24", "=("]);
    assert_eq!(selected(&s), "D5:E6");
    ctrl(&mut s, 'u');
    assert_eq!(["D5", "E5", "D6"].map(|name| shown(&s, name)), ["", "", ""]);
    // Into a formula being typed goes the first line.
    typed(&mut s, "=2*");
    assert_eq!(ctrl(&mut s, 'v'), Outcome::Paste);
    s.pasted(Some("A1\nB1"));
    typed(&mut s, "\n");
    assert_eq!(text(&s, "D5"), "=2*A1");
    // Too much for the clipboard: copied here only.
    goto(&mut s, "K1:K9000");
    typed(&mut s, "a long text");
    s.key(Key(event(KEY_ENTER, '\n' as u32, MOD_ALT)));
    assert_eq!(shown(&s, "K9000"), "a long text");
    assert_eq!(ctrl(&mut s, 'c'), Outcome::Redraw);
    goto(&mut s, "L1");
    ctrl(&mut s, 'v');
    s.pasted(Some("older"));
    assert_eq!(shown(&s, "L9000"), "a long text");
}

#[test]
fn sheets_names_and_looks() {
    let mut s = new();
    typed(&mut s, "5\n6\n=SUM(A1:A2)\n");
    // A name through the menu, used in a formula, in "go to" and in the list.
    goto(&mut s, "A1:A2");
    press(&mut s, f(9));
    for _ in 0..2 { press(&mut s, KEY_RIGHT); }
    for _ in 0..2 { press(&mut s, KEY_UP); }
    typed(&mut s, "\ncosts\n");
    goto(&mut s, "C1");
    typed(&mut s, "=SUM(costs)*2\n");
    assert_eq!(shown(&s, "C1"), "22");
    goto(&mut s, "Costs");
    assert_eq!(selected(&s), "A1:A2");
    // A new sheet, renamed, moved and removed; undone one by one.
    press(&mut s, f(9));
    for _ in 0..3 { press(&mut s, KEY_RIGHT); }
    typed(&mut s, "\n\n");
    assert!(s.status().starts_with("SHEET=Sheet2 AT=A1"), "{}", s.status());
    typed(&mut s, "=Sheet1!A3\n");
    s.work.rename_sheet("Sum").unwrap();
    s.work.move_sheet(false);
    assert!(draw(&mut s, 80, 25).0[23].starts_with(" Sum   Sheet1   + "), "{:?}", draw(&mut s, 80, 25).0[23]);
    press(&mut s, f(6));
    assert!(s.status().starts_with("SHEET=Sheet1 AT=A1 SELECTED=A1:A2"), "{}", s.status());
    s.work.remove_sheet().unwrap();
    assert!(s.status().starts_with("SHEET=Sum"));
    let sum = At { sheet: 1, column: 0, row: 0 };
    assert_eq!((s.work.book.shown(sum).0, s.work.book.typed_text(sum)), ("#REF!".into(), "=#REF!".into()));
    for expected in ["11", "11", "11"] { ctrl(&mut s, 'u'); assert_eq!(s.work.book.shown(sum).0, expected); }
    assert_eq!(s.work.book.sheets(), [0, 1]);
    ctrl(&mut s, 'u');
    ctrl(&mut s, 'u');
    assert_eq!(s.work.book.sheets(), [0]);
    ctrl(&mut s, 'y');
    ctrl(&mut s, 'y');
    assert_eq!(s.work.book.shown(sum).0, "11");
    // Hidden rows and columns are gone over; what stays, stays.
    let mut s = new();
    goto(&mut s, "B1:C1");
    s.work.relook("test", |look| { look.widths.insert(1, 0); look.widths.insert(2, 0); look.hidden.extend(1..=3); });
    goto(&mut s, "A1");
    press(&mut s, KEY_RIGHT);
    press(&mut s, KEY_DOWN);
    assert_eq!(selected(&s), "D5");
    let lines = draw(&mut s, 80, 25).0;
    assert!(!lines[2].contains(" B ") && lines[4].starts_with("  5"), "{lines:?}");
    ctrl(&mut s, 'u');
    goto(&mut s, "B3");
    s.work.relook("test", |look| look.frozen = (1, 2));
    goto(&mut s, "Z99");
    let lines = draw(&mut s, 80, 25).0;
    assert!(lines[2].contains(" A ") && lines[2].contains(" Z ") && lines[3].starts_with("  1") && lines[4].starts_with("  2") && lines[5].trim_start().parse::<String>().is_ok(), "{lines:?}");
    assert!(lines[22].starts_with(" 99") || lines.iter().any(|line| line.starts_with(" 99")), "{lines:?}");
}

#[test]
fn finding_and_replacing() {
    let mut s = new();
    typed(&mut s, "Red tea\t5\n=B1*2\tgreen TEA\nteapot\t15\n");
    goto(&mut s, "A1");
    press(&mut s, f(7));
    typed(&mut s, "tea\n");
    assert_eq!(selected(&s), "B2");
    s.key(key(f(7), MOD_SHIFT));
    assert_eq!(selected(&s), "A3");
    s.key(key(f(7), MOD_SHIFT));
    assert_eq!(selected(&s), "A1", "round to the start");
    s.key(key(f(7), MOD_ALT));
    assert_eq!(selected(&s), "A3");
    s.key(key(f(7), MOD_CTRL));
    press(&mut s, KEY_DOWN);
    typed(&mut s, "coffee");
    press(&mut s, KEY_DOWN);
    typed(&mut s, " \n");
    assert_eq!(["A1", "A3", "B2"].map(|name| shown(&s, name)), ["Red coffee", "coffeepot", "green TEA"], "{}", s.status());
    // In formulas, only in what is selected; and where no formula would be left.
    goto(&mut s, "A2:B2");
    assert_eq!(s.work.replace(&Find { text: "b1".into(), typed: true, ..Find::default() }, "B3"), (1, 0));
    assert_eq!(shown(&s, "A2"), "30");
    assert_eq!(s.work.replace(&Find { text: "*2".into(), typed: true, ..Find::default() }, "*"), (0, 1));
    assert_eq!(text(&s, "A2"), "=B3*2");
    ctrl(&mut s, 'u');
    ctrl(&mut s, 'u');
    assert_eq!((shown(&s, "A2").as_str(), shown(&s, "A3").as_str()), ("10", "teapot"));
}

#[test]
fn the_mouse() {
    let mut s = new();
    typed(&mut s, "1\t2\n3\t4\n");
    // Columns are 10 wide with a line after them; the rows' numbers take 4.
    let (a, b, c) = (5, 16, 27);
    assert_eq!(s.pointer(b, 4, 0, 0, 0), Outcome::Ignored);
    s.pointer(b, 4, POINTER_LEFT, 0, 0);
    s.pointer(b, 4, 0, 0, 0);
    assert_eq!(selected(&s), "B2");
    // Pressed again: edited.
    s.pointer(b, 4, POINTER_LEFT, 0, 0);
    s.pointer(b, 4, 0, 0, 0);
    assert!(s.status().ends_with("ENTRY=4"), "{}", s.status());
    typed(&mut s, "0");
    s.pointer(a, 3, POINTER_LEFT, 0, 0);
    s.pointer(b, 4, POINTER_LEFT, 0, 0);
    s.pointer(b, 4, 0, 0, 0);
    assert_eq!((shown(&s, "B2").as_str(), selected(&s).as_str()), ("40", "A1:B2"));
    assert!(seen(&mut s, "Sum 46  Average 11.5  Count 4"));
    // A formula takes the cells pressed.
    goto(&mut s, "C1");
    typed(&mut s, "=SUM(");
    s.pointer(a, 3, POINTER_LEFT, 0, 0);
    s.pointer(a, 4, POINTER_LEFT, 0, 0);
    s.pointer(a, 4, 0, 0, 0);
    typed(&mut s, ",");
    s.pointer(b, 4, POINTER_LEFT, 0, 0);
    s.pointer(b, 4, 0, 0, 0);
    typed(&mut s, "\n");
    assert_eq!((text(&s, "C1").as_str(), shown(&s, "C1").as_str()), ("=SUM(A1:A2,B2)", "44"));
    // Columns' and rows' names; the line after a column's name is its width, one step for the whole drag.
    s.pointer(a, 2, POINTER_LEFT, 0, 0);
    s.pointer(c, 2, POINTER_LEFT, 0, 0);
    s.pointer(c, 2, 0, 0, 0);
    assert_eq!(selected(&s), "A:C");
    s.pointer(1, 4, POINTER_LEFT, 0, 0);
    s.pointer(1, 4, 0, 0, 0);
    assert_eq!(selected(&s), "2:2");
    let steps = s.work.steps().0;
    draw(&mut s, 80, 25);
    s.pointer(14, 2, POINTER_LEFT, 0, 0);
    for x in 15..=24 { s.pointer(x, 2, POINTER_LEFT, 0, 0); }
    s.pointer(24, 2, 0, 0, 0);
    assert_eq!((s.work.book.sheet(0).unwrap().look.width(0), s.work.steps().0), (20, steps + 1));
    ctrl(&mut s, 'u');
    assert_eq!(s.work.book.sheet(0).unwrap().look.width(0), 10);
    // The wheel leaves the cursor; the next key brings the screen back.
    s.pointer(b, 6, 0, 5, 0);
    assert!(draw(&mut s, 80, 25).0[3].starts_with(" 16"));
    s.pointer(b, 6, 0, 0, 2);
    assert!(draw(&mut s, 80, 25).0[2].contains(" C ") && !draw(&mut s, 80, 25).0[2].contains(" B "));
    goto(&mut s, "A1");
    assert!(draw(&mut s, 80, 25).0[3].starts_with("  1"));
    // The tabs, the key bar and a dialog's list.
    s.pointer(10, 23, POINTER_LEFT, 0, 0);
    s.pointer(10, 23, 0, 0, 0);
    assert!(s.status().contains("DIALOG=FORM"), "{}", s.status());
    typed(&mut s, "\n");
    draw(&mut s, 80, 25);
    s.pointer(1, 23, POINTER_LEFT, 0, 0);
    s.pointer(1, 23, 0, 0, 0);
    assert!(s.status().starts_with("SHEET=Sheet1"));
    s.pointer(60, 24, POINTER_LEFT, 0, 0);
    s.pointer(60, 24, 0, 0, 0);
    let lines = draw(&mut s, 80, 25).0;
    let y = lines.iter().position(|line| line.contains(" 0.00 ")).unwrap();
    s.pointer(30, y, POINTER_LEFT, 0, 0);
    s.pointer(30, y, 0, 0, 0);
    assert_eq!(shown(&s, "A1"), "1.00");
}

#[test]
fn what_the_screen_shows() {
    let mut s = new();
    typed(&mut s, "A long text goes on over empty cells\n1234567.891\n1234567890123\n=1/3\n=1/0\ntrue\n");
    goto(&mut s, "B2");
    typed(&mut s, "x\n");
    goto(&mut s, "A7");
    typed(&mut s, "A long text is cut\ty\n");
    goto(&mut s, "C9");
    let lines = draw(&mut s, 80, 25).0;
    assert!(lines[3].starts_with("  1 A long text goes on over empty cells"), "{:?}", lines[3]);
    assert!(lines[4].starts_with("  2 1234567.89│x"), "{:?}", lines[4]);
    assert!(lines[5].starts_with("  3 1.2346E+12"), "{:?}", lines[5]);
    assert!(lines[6].starts_with("  4 0.33333333"), "{:?}", lines[6]);
    assert!(lines[7].contains("#DIV/0!") && lines[8].contains("TRUE"));
    assert!(lines[9].starts_with("  7 A long te…│y"), "{:?}", lines[9]);
    // A number with a format that has no room is no number cut in two.
    goto(&mut s, "A2");
    s.work.format("#,##0.00").unwrap();
    assert!(draw(&mut s, 80, 25).0[4].starts_with("  2 ##########"));
    s.work.relook("test", |look| { look.widths.insert(0, 14); });
    assert!(draw(&mut s, 80, 25).0[4].starts_with("  2   1,234,567.89"));
    // Formulas in place of values; a decimal comma.
    s.formulas = true;
    assert!(seen(&mut s, "=1/3"));
    s.formulas = false;
    s.work.book.locale.comma = true;
    assert!(seen(&mut s, "1\u{A0}234\u{A0}567,89"));
    // The line above the sheet and the status line.
    goto(&mut s, "A4");
    let lines = draw(&mut s, 80, 25).0;
    assert!(lines[1].starts_with(" A4") && lines[1].contains("│ =1/3") && lines[0].contains("calc: a new book *"), "{lines:?}");
}

#[test]
fn leaving() {
    let mut s = new();
    assert_eq!(press(&mut s, f(10)), Outcome::Quit);
    typed(&mut s, "1\n");
    assert_eq!(press(&mut s, f(10)), Outcome::Redraw);
    assert!(seen(&mut s, "a new book has changed.") && seen(&mut s, "[ Do not save ]"));
    press(&mut s, KEY_ESC);
    assert!(!s.status().contains("DIALOG"));
    // The help fits a screen of 80 by 25, to its last line and each line's end.
    press(&mut s, f(1));
    let lines = draw(&mut s, 80, 25).0;
    for text in ["Enter goes down, Tab right", "Esc closes this.", "one more press on a cell"] { assert!(lines.iter().any(|line| line.contains(text)), "{text}: {lines:?}"); }
    press(&mut s, KEY_ESC);
    ctrl(&mut s, 'u');
    assert_eq!(press(&mut s, f(10)), Outcome::Quit, "as it was opened");
    ctrl(&mut s, 'y');
    press(&mut s, f(10));
    press(&mut s, KEY_RIGHT);
    assert_eq!(enter(&mut s), Outcome::Quit);
}

fn menu(screen: &mut Screen, menu: usize, item: usize) -> Outcome { screen.menu.open = true; (screen.menu.menu, screen.menu.item) = (menu, item); enter(screen) }
fn enter(screen: &mut Screen) -> Outcome { screen.key(Key(event(KEY_ENTER, '\n' as u32, 0))) }
fn first(bytes: &[u8], reading: csv::Reading, locale: Locale) -> Result<files::Parsed, String> { files::first(bytes, locale, reading, text_form::SHOWN as u32).map_err(String::from) }
/// The program's part of an answer: files in memory.
fn disk(screen: &mut Screen, disk: &mut BTreeMap<String, Vec<u8>>, mut outcome: Outcome) -> Outcome {
    if let Outcome::Save { path, sure } = outcome {
        if !sure && disk.contains_key(&path) { screen.exists(path); return Outcome::Redraw; }
        let bytes = screen.bytes(None);
        let len = bytes.len();
        disk.insert(path, bytes);
        outcome = screen.saved(Ok(len));
    }
    match outcome {
        Outcome::Open(path) => match disk.get(&path).map(|bytes| files::open(bytes, &path, false, Locale::default(), Default::default())) { Some(Ok(opened)) => screen.opened(opened), Some(Err(why)) => screen.refused(why.into()), None => screen.refused("none".into()) },
        Outcome::Read(path) => match disk.get(&path) { Some(bytes) => screen.text(first(bytes, screen.reading(), screen.work.book.locale)), None => screen.refused("none".into()) },
        Outcome::First(reading) => { let rows = first(&disk[&screen.file.path], reading, screen.work.book.locale); screen.first(rows); }
        Outcome::ReadSo(reading) => match files::open(&disk[&screen.file.path], &screen.file.path, screen.file.read_only, screen.work.book.locale, reading) { Ok(opened) => screen.opened(opened), Err(why) => screen.refused(why.into()) },
        Outcome::List(dir) => screen.listed(&dir, disk.keys().filter_map(|path| path.strip_prefix(&dir)).map(|name| chooser::Entry { name: name.trim_start_matches('/').into(), dir: false }).collect()),
        other => return other,
    }
    Outcome::Redraw
}

#[test]
fn files_are_opened_and_saved() {
    let (mut s, mut files) = (new(), BTreeMap::new());
    s.root = "ram:".into();
    typed(&mut s, "1\n=A1*2\n");
    // A new book asks for its name; one without a kind is an .ods file.
    assert_eq!(press(&mut s, f(4)), Outcome::Redraw);
    assert!(s.status().contains("DIALOG=SAVEAS") && seen(&mut s, "ram:book.ods"));
    ctrl(&mut s, 'u');
    for _ in 0..12 { press(&mut s, KEY_BACKSPACE); }
    typed(&mut s, "costs");
    let outcome = enter(&mut s);
    assert_eq!(outcome, Outcome::Save { path: "ram:costs.ods".into(), sure: false });
    disk(&mut s, &mut files, outcome);
    assert!(s.status().contains("UNDO=2/0 FILE=ram:costs.ods SAID=Saved ") && draw(&mut s, 80, 25).0[0].contains("calc: costs.ods  "), "{}", s.status());
    assert_eq!(press(&mut s, f(10)), Outcome::Quit, "nothing changed since");
    // Saved again without a question, what is being typed with it; one sheet's values are a copy, and the book stays with
    // its file.
    typed(&mut s, "=1+");
    assert_eq!(ctrl(&mut s, 's'), Outcome::Redraw, "no formula yet");
    press(&mut s, KEY_ESC);
    typed(&mut s, "7");
    let outcome = ctrl(&mut s, 's');
    assert_eq!(outcome, Outcome::Save { path: "ram:costs.ods".into(), sure: true });
    disk(&mut s, &mut files, outcome);
    assert_eq!(text(&s, "A3"), "7");
    typed(&mut s, "\n8\n");
    s.key(key(f(4), MOD_SHIFT));
    for _ in 0.."costs.ods".len() { press(&mut s, KEY_BACKSPACE); }
    typed(&mut s, "a.csv");
    assert_eq!(enter(&mut s), Outcome::Redraw);
    assert!(s.status().contains("DIALOG=LOSES") && seen(&mut s, "a.csv will not have:") && seen(&mut s, "1 formula, written as its value"), "{}", s.status());
    let outcome = enter(&mut s);
    disk(&mut s, &mut files, outcome);
    assert_eq!(files["ram:a.csv"], b"1\r\n2\r\n7\r\n8\r\n");
    assert!(s.status().contains(" CHANGED FILE=ram:costs.ods SAID=A copy in a.csv: 12 bytes. The book itself is in costs.ods"), "{}", s.status());
    // A name that ends with nothing calc writes; a file that is there already.
    s.key(key(f(4), MOD_SHIFT));
    typed(&mut s, "x");
    assert_eq!(enter(&mut s), Outcome::Redraw);
    assert!(seen(&mut s, "the name ends with .ods, .xlsx, .csv or .tsv"));
    press(&mut s, KEY_ESC);
    files.insert("ram:other.ods".into(), b"old".to_vec());
    s.key(key(f(4), MOD_SHIFT));
    for _ in 0.."costs.ods".len() { press(&mut s, KEY_BACKSPACE); }
    typed(&mut s, "other.ods");
    let outcome = enter(&mut s);
    assert_eq!(disk(&mut s, &mut files, outcome), Outcome::Redraw);
    assert!(s.status().contains("DIALOG=EXISTS") && seen(&mut s, "There is a file other.ods already."));
    press(&mut s, KEY_LEFT);
    let outcome = enter(&mut s);
    assert_eq!(outcome, Outcome::Save { path: "ram:other.ods".into(), sure: true });
    disk(&mut s, &mut files, outcome);
    assert!(s.status().contains("FILE=ram:other.ods SAID=Saved") && package::is(&files["ram:other.ods"]), "{}", s.status());
    // Another file is opened: a changed book is saved first, or not.
    typed(&mut s, "9\n");
    let outcome = press(&mut s, f(3));
    assert_eq!(outcome, Outcome::List("ram:".into()));
    disk(&mut s, &mut files, outcome);
    assert!(s.status().contains("DIALOG=OPEN") && seen(&mut s, "costs.ods"));
    typed(&mut s, "a.c");
    assert_eq!(enter(&mut s), Outcome::Redraw);
    assert!(s.status().contains("DIALOG=UNSAVED") && seen(&mut s, "other.ods has changed."));
    let before = files["ram:other.ods"].clone();
    let outcome = enter(&mut s);
    disk(&mut s, &mut files, outcome);
    assert_ne!(files["ram:other.ods"], before, "saved on the way");
    assert!(s.status().starts_with("SHEET=Sheet1 AT=A1 SELECTED=A1 SHOWN=1 TYPED=1 UNDO=0/0 FILE=ram:a.csv SAID=Text parted by commas, in UTF-8"), "{}", s.status());
    assert_eq!((text(&s, "A2").as_str(), text(&s, "A4").as_str()), ("2", "8"));
    // Its own file, which now gets a formula, tells what goes, once.
    typed(&mut s, "=5+5\n");
    press(&mut s, f(4));
    assert!(s.status().contains("DIALOG=LOSES"), "{}", s.status());
    let outcome = enter(&mut s);
    assert_eq!(outcome, Outcome::Save { path: "ram:a.csv".into(), sure: true });
    disk(&mut s, &mut files, outcome);
    assert!(!s.work.modified());
    typed(&mut s, "11\n");
    assert!(matches!(press(&mut s, f(4)), Outcome::Save { .. }));
    // A write that failed: the book stays changed and open, and what was to follow does not.
    press(&mut s, f(10));
    assert!(s.status().contains("DIALOG=UNSAVED"));
    assert!(matches!(enter(&mut s), Outcome::Save { .. }));
    assert_eq!(s.saved(Err("the disk is full".into())), Outcome::Redraw);
    assert!(s.status().contains(" CHANGED ") && s.status().ends_with("WRONG=Not saved: the disk is full"), "{}", s.status());
    press(&mut s, f(10));
    let outcome = enter(&mut s);
    assert_eq!(disk(&mut s, &mut files, outcome), Outcome::Quit, "saved, then left");
    // A new book; what of a file is not shown is said, and asked about before it is written over.
    press(&mut s, f(9));
    enter(&mut s);
    assert!(s.status().starts_with("SHEET=Sheet1 AT=A1 SELECTED=A1 SHOWN= TYPED= UNDO=0/0") && !s.status().contains("FILE="), "{}", s.status());
    files.insert("ram:theirs.ods".into(), std::fs::read("tests/data/calc/libreoffice.ods").unwrap());
    disk(&mut s, &mut files, Outcome::Open("ram:theirs.ods".into()));
    assert!(s.status().contains("SAID=Not shown, and lost if it is saved here: "), "{}", s.status());
    let left = s.file.left.len();
    assert!(left > 3);
    press(&mut s, f(9));
    for _ in 0..4 { press(&mut s, KEY_DOWN); }
    enter(&mut s);
    assert!(s.status().contains("DIALOG=LEFT") && seen(&mut s, "merged cells"));
    press(&mut s, KEY_ESC);
    press(&mut s, f(4));
    assert!(s.status().contains("DIALOG=LOSES") && seen(&mut s, "theirs.ods will not have:"));
    press(&mut s, KEY_RIGHT);
    assert_eq!(enter(&mut s), Outcome::Redraw);
    assert!(s.status().contains("DIALOG=SAVEAS"));
    typed(&mut s, "\n");
    let outcome = enter(&mut s);
    disk(&mut s, &mut files, outcome);
    assert!(s.file.left.is_empty() && matches!(press(&mut s, f(4)), Outcome::Save { sure: true, .. }));
    // An Excel workbook is saved as one, under whichever name of its kin.
    files.insert("ram:theirs.xlsm".into(), xlsx::write(&s.work.book, at("B2"), xlsx::Sort { macros: true, template: false }, None));
    disk(&mut s, &mut files, Outcome::Open("ram:theirs.xlsm".into()));
    assert!(s.status().contains(" AT=B2 ") && s.status().contains("FILE=ram:theirs.xlsm"), "{}", s.status());
    let was = shown(&s, "A1");
    typed(&mut s, "77\n");
    press(&mut s, f(4));
    assert!(seen(&mut s, "values of formulas with functions calc has not (2)"), "{}", s.status());
    let outcome = enter(&mut s);
    assert!(matches!(outcome, Outcome::Save { sure: true, .. }), "{}", s.status());
    disk(&mut s, &mut files, outcome);
    assert!(s.status().contains("SAID=Saved") && xlsx::is(&files["ram:theirs.xlsm"]));
    let opened = files::open(&files["ram:theirs.xlsm"], "ram:theirs.xlsm", false, Locale::default(), Default::default()).unwrap();
    assert_eq!((opened.book.shown(at("B2")).0, opened.book.shown(at("A1")).0, opened.file.kind), ("77".into(), was, files::Kind::Xlsx(xlsx::Sort { macros: true, template: false })));
    // Under a name of another kind it is what its bytes say.
    assert_eq!(files::open(&files["ram:theirs.xlsm"], "ram:theirs.ods", false, Locale::default(), Default::default()).unwrap().file.kind, files::Kind::Xlsx(xlsx::Sort::default()));
    disk(&mut s, &mut files, Outcome::Open("ram:theirs.ods".into()));
    // What is no table.
    let locked: Vec<u8> = b"\xD0\xCF\x11\xE0 and more ".iter().copied().chain("EncryptedPackage".bytes().flat_map(|b| [b, 0])).chain([0; 9]).collect();
    files.insert("ram:bad".into(), locked);
    disk(&mut s, &mut files, Outcome::Open("ram:bad".into()));
    assert!(s.status().contains("WRONG=") && s.status().contains("locked with a password"), "{}", s.status());
    for (bytes, why) in [(&b"\xD0\xCF\x11\xE0abc"[..], "old Excel"), (b"PK\x03\x04", "no whole .ods"), (b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR", "neither a spreadsheet")] {
        files.insert("ram:bad".into(), bytes.to_vec());
        disk(&mut s, &mut files, Outcome::Open("ram:bad".into()));
        assert!(s.status().contains("FILE=ram:theirs.ods") && s.status().contains("WRONG=") && s.status().contains(why), "{}", s.status());
    }
    // In Russian Windows-1251: read, and written in UTF-8 only once that is agreed to.
    files.insert("ram:win.csv".into(), b"\xD7\xE0\xE9;1,5\r\n\xCA\xEE\xF4\xE5;2,25\r\n\xD1\xE0\xF5\xE0\xF0;3,5\r\n".to_vec());
    disk(&mut s, &mut files, Outcome::Open("ram:win.csv".into()));
    assert!(s.status().contains("SHOWN=Чай") && s.status().contains("SAID=Text parted by semicolons, in Windows-1251"), "{}", s.status());
    press(&mut s, f(4));
    assert!(seen(&mut s, "the encoding Windows-1251: UTF-8 is written"));
    let outcome = enter(&mut s);
    disk(&mut s, &mut files, outcome);
    assert_eq!(String::from_utf8(files["ram:win.csv"].clone()).unwrap(), "Чай;1,5\r\nКофе;2,25\r\nСахар;3,5\r\n");
}

#[test]
fn a_text_is_read_another_way() {
    let (mut s, mut files) = (new(), BTreeMap::new());
    s.root = "ram:".into();
    let another = |s: &mut Screen, files: &mut BTreeMap<String, Vec<u8>>| { press(s, f(9)); for _ in 0..5 { press(s, KEY_DOWN); } let outcome = enter(s); disk(s, files, outcome) };
    // A key in the dialog, whose rows the program reads.
    let go = |s: &mut Screen, files: &mut BTreeMap<String, Vec<u8>>, code: u16| { let outcome = press(s, code); disk(s, files, outcome) };
    let sign = |s: &mut Screen, files: &mut BTreeMap<String, Vec<u8>>, c: char| { let outcome = s.key(letter(c, 0)); disk(s, files, outcome) };
    // Only a text has another way.
    another(&mut s, &mut files);
    assert!(s.status().contains("WRONG=only a text, such as a .csv file"), "{}", s.status());
    // KOI8-R that was taken for Windows-1251, bars for semicolons, and the other order of dates.
    files.insert("ram:odd.csv".into(), b"\xEB\xCF\xC6\xC5~1,5~3/4/2026\n\xFE\xC1\xCA~2,25~24/12/2026\n".to_vec());
    disk(&mut s, &mut files, Outcome::Open("ram:odd.csv".into()));
    assert!(s.status().contains("Another way: File, How the text is read"), "{}", s.status());
    another(&mut s, &mut files);
    assert!(s.status().ends_with("DIALOG=TEXT") && seen(&mut s, "How the text is read") && seen(&mut s, "◄ KOI8-R"), "{}", s.status());
    // Down to the sign, which is the one once it is typed; the rows under it follow.
    go(&mut s, &mut files, KEY_DOWN);
    sign(&mut s, &mut files, '~');
    assert!(seen(&mut s, "◄ the sign below") && seen(&mut s, "Кофе│1,5 │2026-03-04"), "{:#?}", draw(&mut s, 80, 25).0);
    for _ in 0..2 { go(&mut s, &mut files, KEY_DOWN); }
    go(&mut s, &mut files, KEY_RIGHT);
    assert!(seen(&mut s, "Кофе│ 1.5│2026-03-04") && seen(&mut s, "Чай │2.25│24/12/2026"), "{:#?}", draw(&mut s, 80, 25).0);
    go(&mut s, &mut files, KEY_DOWN);
    go(&mut s, &mut files, KEY_RIGHT);
    assert!(seen(&mut s, "Кофе│ 1.5│2026-04-03") && seen(&mut s, "Чай │2.25│2026-12-24"), "{:#?}", draw(&mut s, 80, 25).0);
    let outcome = enter(&mut s);
    disk(&mut s, &mut files, outcome);
    assert!(s.status().contains("SHOWN=Кофе") && s.status().contains("SAID=Text parted by the sign ~, in KOI8-R"), "{}", s.status());
    assert_eq!((*s.work.book.value(at("B2"))).clone(), Value::Number(2.25));
    // It is written with the same signs, in UTF-8; the dialog knows how it was read, and how it is written since.
    goto(&mut s, "B1");
    typed(&mut s, "7.5\n");
    press(&mut s, f(4));
    let outcome = enter(&mut s);
    disk(&mut s, &mut files, outcome);
    assert_eq!(String::from_utf8(files["ram:odd.csv"].clone()).unwrap(), "Кофе~7,5~2026-04-03\nЧай~2,25~2026-12-24\n");
    another(&mut s, &mut files);
    for words in ["◄ the sign below", "◄ UTF-8", "◄ 1,5", "◄ 24/12/2026", "Кофе│ 7.5│2026-04-03"].map(|words| words.replace("◄ UTF-8", "  UTF-8")) { assert!(seen(&mut s, &words), "{words}: {:#?}", draw(&mut s, 80, 25).0); }
    // The mouse: the right half of a line is the next choice; the sheet stays till Enter.
    let (lines, ..) = draw(&mut s, 80, 25);
    let y = lines.iter().position(|line| line.contains("Encoding")).unwrap();
    let outcome = s.pointer(50, y, POINTER_LEFT, 0, 0);
    assert!(matches!(outcome, Outcome::First(_)));
    disk(&mut s, &mut files, outcome);
    s.pointer(50, y, 0, 0, 0);
    assert!(seen(&mut s, "UTF-16 LE"));
    // What cannot be read so stays in the dialog and says why.
    go(&mut s, &mut files, KEY_UP);
    go(&mut s, &mut files, KEY_BACKSPACE);
    assert!(seen(&mut s, "type the sign between the cells"), "{:#?}", draw(&mut s, 80, 25).0);
    let outcome = enter(&mut s);
    disk(&mut s, &mut files, outcome);
    assert!(s.status().contains("DIALOG=TEXT"), "{}", s.status());
    sign(&mut s, &mut files, '"');
    assert!(seen(&mut s, "quotes are around a cell"));
    go(&mut s, &mut files, KEY_ESC);
    assert!(s.status().contains("AT=B2 SELECTED=B2 SHOWN=2.25") && !s.status().contains("DIALOG="), "{}", s.status());
    // A changed book is asked about first.
    typed(&mut s, "9\n");
    another(&mut s, &mut files);
    assert!(s.status().contains("DIALOG=UNSAVED"), "{}", s.status());
    press(&mut s, KEY_RIGHT);
    let outcome = enter(&mut s);
    assert_eq!(outcome, Outcome::Read("ram:odd.csv".into()));
    disk(&mut s, &mut files, outcome);
    assert!(s.status().contains("DIALOG=TEXT") && s.work.modified());
    let outcome = enter(&mut s);
    assert!(matches!(outcome, Outcome::ReadSo(_)));
    disk(&mut s, &mut files, outcome);
    assert!(!s.work.modified() && !s.status().contains("DIALOG="), "{}", s.status());
    // A workbook has no such things to say.
    let refused = files::open(&std::fs::read("tests/data/calc/libreoffice.ods").unwrap(), "a.csv", false, Locale::default(), csv::Reading { comma: Some(true), ..Default::default() });
    assert!(refused.err().unwrap().contains("a workbook and no text"));
    // It is drawn wherever there is little room.
    another(&mut s, &mut files);
    for (cols, rows) in [(80, 25), (40, 12), (45, 60), (20, 6), (1, 1), (200, 60)] { draw(&mut s, cols, rows); }
}

/// All there is in a book, for comparing.
fn everything(book: &Book) -> String {
    let mut all = String::new();
    for &sheet in book.sheets() {
        let held = book.sheet(sheet).unwrap();
        all += &format!("[{} {:?}]", held.name, held.look);
        for (at, _) in book.held(Area { sheet, columns: (0, 40), rows: (0, 60) }) { all += &format!("{}{}:{}|{}|{};", column_name(at.column), at.row + 1, book.typed_text(at), book.shown(at).0, book.style(at).format); let look = book.style(at).face.in_words(); if !look.is_empty() { all += &format!("({look})"); } }
    }
    for (name, area) in book.names() { all += &format!("{name}={area:?}"); }
    all
}

/// How cells look: by keys, the menu and the dialog, on the screen, taken back, and what a CSV does not get
/// (259-APP-0293).
#[test]
fn looks_of_cells() {
    let mut s = new();
    typed(&mut s, "Name\tPrice\nTea\t1.5\nMilk\t2\n");
    let face = |s: &Screen, name: &str| s.work.book.style(at(name)).face.in_words();
    let cell_at = |s: &mut Screen, x: usize, y: usize| { let (_, cells, _) = draw(s, 80, 25); cells[y * 80 + x] };
    // Bold for all by the cell the cursor is in, and off again.
    goto(&mut s, "A1:B1");
    ctrl(&mut s, 'b');
    assert_eq!((face(&s, "A1"), face(&s, "B1"), face(&s, "A2")), ("bold".into(), "bold".into(), "".into()));
    goto(&mut s, "D9");
    let panel = tui::CLASSIC.panel;
    assert_eq!((cell_at(&mut s, 4, 3).ch, cell_at(&mut s, 4, 3).style.fg, cell_at(&mut s, 4, 4).style), ('N', 0xFFFFFF, panel));
    // The dialog: the place, letters and ground of a selection that looks in two ways; what was not touched stays.
    goto(&mut s, "A1:B2");
    s.key(key(f(8), MOD_SHIFT));
    assert!(s.status().contains("DIALOG=FORM") && seen(&mut s, "Look of A1:B2") && seen(&mut s, "Text and 123.45"));
    for _ in 0..2 { press(&mut s, KEY_DOWN); }
    typed(&mut s, "r"); // right
    press(&mut s, KEY_DOWN);
    typed(&mut s, "r"); // red
    press(&mut s, KEY_DOWN);
    typed(&mut s, "llll"); // light grey, red, orange, yellow
    typed(&mut s, "\n");
    assert_eq!((face(&s, "A1"), face(&s, "B2")), ("bold, right, red on light yellow".into(), "right, red on light yellow".into()));
    goto(&mut s, "A1");
    assert!(s.status().contains("LOOK=bold, right, red on light yellow") && draw(&mut s, 80, 25).0[0].contains("bold, right, red on light yellow"), "{}", s.status());
    goto(&mut s, "D9");
    let lines = draw(&mut s, 80, 25).0;
    assert!(lines[3].starts_with("  1       Name│     Price│") && lines[4].starts_with("  2        Tea│       1.5│"), "{lines:?}");
    // The line between two cells of one colour is of that colour; the one after them is the sheet's.
    let (inside, between, after) = (cell_at(&mut s, 5, 3), cell_at(&mut s, 14, 3), cell_at(&mut s, 25, 3));
    assert_eq!((inside.style, between.ch, between.style.bg, after.ch, after.style), (tui::Style::new(0xC00000, 0xFFF2CC), '│', 0xFFF2CC, '│', tui::CLASSIC.dim));
    // A text at the right that is too long goes on over the empty cells after it, from the left.
    goto(&mut s, "D5");
    typed(&mut s, "A text longer than the column\n");
    goto(&mut s, "D5");
    s.work.face(|face| { face.side = Side::Right; face.ink = Some(0x000080); }).unwrap();
    goto(&mut s, "A9");
    assert!(draw(&mut s, 80, 25).0[7].contains("│A text longer than the column"));
    // Dark blue for white paper is lighter on the blue of the screen.
    let ink = cell_at(&mut s, 37, 7).style;
    assert!(ink.bg == panel.bg && ink.fg != 0x000080, "{ink:?}");
    // Numbers keep their looks when their format changes, and "as usual" takes both.
    goto(&mut s, "B2");
    s.work.format("0.00").unwrap();
    assert_eq!((shown(&s, "B2"), face(&s, "B2")), ("1.50".into(), "right, red on light yellow".into()));
    press(&mut s, KEY_DELETE);
    typed(&mut s, "7\n");
    assert_eq!((shown(&s, "B2"), face(&s, "B2")), ("7.00".into(), "right, red on light yellow".into()));
    goto(&mut s, "B2");
    menu(&mut s, 4, 10);
    assert_eq!((shown(&s, "B2"), face(&s, "B2")), ("7".into(), "".into()));
    ctrl(&mut s, 'u');
    menu(&mut s, 4, 3);
    assert_eq!(face(&s, "B2"), "italic, right, red on light yellow");
    // A copy has the look with it, and a paste of formats alone brings it too.
    goto(&mut s, "A1");
    ctrl(&mut s, 'c');
    goto(&mut s, "A3");
    menu(&mut s, 1, 6);
    assert_eq!((text(&s, "A3"), face(&s, "A3")), ("Milk".into(), "bold, right, red on light yellow".into()));
    // Nothing chosen changes nothing; Esc leaves it.
    let steps = s.work.steps();
    s.key(key(f(8), MOD_SHIFT));
    typed(&mut s, "\n");
    s.key(key(f(8), MOD_SHIFT));
    typed(&mut s, " ");
    press(&mut s, KEY_ESC);
    assert_eq!(s.work.steps(), steps);
    assert_eq!(files::lost(&s.work.book, 0, files::Kind::Text(csv::Manner::of(Locale::default()))), ["how cells look: colours, bold letters, places, lines"]);
}

/// The colours of signs can be read on what is behind them, whatever a file says.
#[test]
fn colours_that_can_be_read() {
    let light = |colour: u32| [(16, 0.2126), (8, 0.7152), (0, 0.0722)].iter().map(|(shift, part)| { let c = (colour >> shift & 0xFF) as f64 / 255.0; part * if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }).sum::<f64>();
    let contrast = |a: u32, b: u32| { let (a, b) = (light(a), light(b)); (a.max(b) + 0.05) / (a.min(b) + 0.05) };
    let mut worst = 99.0f64;
    for ground in face::COLOURS.iter().map(|(_, colour)| *colour).chain([0x0000AA, 0x101820, 0x777777, 0xFF00FF, 0x00FF00, 0x0000FF]) {
        for ink in face::COLOURS.iter().map(|(_, colour)| *colour).chain([ground]) {
            let (is, was) = (face::readable(ink, ground), contrast(ink, ground));
            worst = worst.min(contrast(is, ground));
            if was > 4.0 { assert_eq!(is, ink, "{ink:06X} on {ground:06X}"); }
        }
    }
    assert!(worst > 2.5, "{worst}");
}

/// Any changes, taken back one by one and done again: each time the book is what it was then.
#[test]
fn undo_against_what_was() {
    let mut state = 11u64;
    let mut dice = |sides: u64| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state % sides };
    let mut did = [0; 19];
    for _ in 0..90 {
        let mut work = Work::new(Book::new("Sheet1", Locale::default()));
        let mut before = vec![everything(&work.book)];
        for _ in 0..60 {
            let sheets = work.book.sheets().to_vec();
            let sheet = sheets[dice(sheets.len() as u64) as usize];
            let from = At { sheet, column: dice(5) as u32, row: dice(8) as u32 };
            work.place = Place { anchor: (dice(2) == 0).then(|| At { sheet, column: from.column + dice(3) as u32, row: from.row + dice(3) as u32 }), whole: match dice(24) { 0..=2 => Whole::Columns, 3..=5 => Whole::Rows, 6 => Whole::All, _ => Whole::No }, ..Place::at(from) };
            let steps = work.steps().0;
            // Whole rows are not filled: 16 384 cells at each step would make this long.
            let part = work.place.whole == Whole::No;
            let which = dice(19) as usize;
            match which {
                0 | 1 => { let text = ["7", "2026-12-24", "Item 1", "", "12%"][dice(5) as usize]; let _ = work.enter(text, part && dice(3) == 0); }
                2 | 3 => { let text = format!("={}{}{}:{}{})+{}", ["SUM(", "SUBTOTAL(9,", "SUBTOTAL(103,"][dice(3) as usize], column_name(dice(5) as u32), dice(8) + 1, column_name(dice(5) as u32), dice(8) + 1, dice(9)); let _ = work.enter(&text, part && dice(3) == 0); }
                4 => work.clear(),
                5 | 6 => if let Ok(clip) = work.clip(which == 6) { let to = At { sheet: sheets[dice(sheets.len() as u64) as usize], column: dice(6) as u32, row: dice(9) as u32 }; work.place = Place::at(to); let _ = work.paste(&clip, [What::All, What::Values, What::Formats][if which == 6 { 0 } else { dice(3) as usize }]); }
                7 if part => { let _ = work.fill(dice(2) == 0); }
                8 if part => { let _ = work.series(dice(2) == 0); }
                9 => { let _ = work.shift(dice(2) == 0, dice(2) == 0); }
                10 => { let _ = work.format(["0.00", "0%", "General"][dice(3) as usize]); }
                11 => { let name = work.free_name(); match dice(4) { 0 | 1 => { let _ = work.add_sheet(&name); } 2 => { let _ = work.rename_sheet(&name); } _ => { let _ = if dice(2) == 0 { work.remove_sheet() } else { work.move_sheet(true); Ok(()) }; } } }
                12 => { let _ = work.name(["one", "two"][dice(2) as usize], dice(3) > 0); }
                13 => { let area = Area { sheet, columns: (dice(3) as u32, 3 + dice(3) as u32), rows: (dice(3) as u32, 4 + dice(5) as u32) }; let by = [work::By { column: area.columns.0, down: dice(2) == 0 }, work::By { column: area.columns.1, down: false }]; let _ = work.sort(area, dice(3) == 0, &by); }
                14 if work.filtered().is_none() || dice(3) == 0 => { let _ = work.filter_on(); }
                14 | 15 => {
                    if let Some(columns) = work.look().filter.as_ref().map(|filter| filter.columns) {
                        let column = columns.0 + dice((columns.1 - columns.0 + 1) as u64) as u32;
                        let texts = work.book.texts_of(sheet, column, 100).unwrap();
                        let test = match dice(4) { 0 => None, 1 => Some(book::Test::Where { tests: vec![">3".into(), "I*".into()], any: dice(2) == 0 }), _ => Some(book::Test::Among(texts.into_iter().filter(|_| dice(2) == 0).map(|seen| seen.text).collect())) };
                        work.filter_by(column, test);
                    }
                }
                16 => { let colour = [None, Some(0xFFFF00), Some(0x123456)][dice(3) as usize]; let _ = match dice(4) { 0 => work.as_usual(), 1 => work.face(|face| face.bold = !face.bold), 2 => work.face(|face| face.ground = colour), _ => work.face(|face| face.side = Side::Middle) }; }
                17 => {
                    let cells = Area { sheet, columns: (from.column, from.column + dice(4) as u32), rows: (from.row, from.row + dice(6) as u32) };
                    if work.look().charts.len() > 3 { work.relook("no chart", |look| { look.charts.remove(1); }); } else {
                        let mut new = charting::new(&work);
                        new.show(chart::Table::guess(cells, &work.book)).unwrap();
                        work.relook("a chart", |look| look.charts.push(std::rc::Rc::new(new)));
                    }
                }
                _ => work.relook("test", |look| { look.widths.insert(dice(5) as u32, dice(20) as u16); look.hidden.insert(dice(9) as u32); }),
            }
            if work.steps().0 > steps { did[which] += 1; before.push(everything(&work.book)); }
        }
        let count = before.len() - 1;
        assert_eq!(work.steps(), (count, 0));
        for round in 0..2 {
            for back in (0..count).rev() { let what = work.undo().unwrap(); assert_eq!(everything(&work.book), before[back], "round {round}: undoing {what}, step {back}"); }
            assert!(work.undo().is_none() && !work.modified());
            for on in 1..=count { let what = work.redo().unwrap(); assert_eq!(everything(&work.book), before[on], "round {round}: {what} again, step {on}"); }
        }
        // And what is there is what a new book with the same cells has.
        let mut fresh = Book::new("Sheet1", Locale::default());
        let numbers: Vec<u32> = work.book.sheets().to_vec();
        if numbers == [0] && work.book.names().next().is_none() {
            // Its styles have other numbers.
            fresh.sheet_mut(0).unwrap().look = book::Look { columns: Lines::NONE, rows: Lines::NONE, ..work.book.sheet(0).unwrap().look.clone() };
            for (at, _) in work.book.held(Area { sheet: 0, columns: (0, 40), rows: (0, 60) }) {
                // What is typed may bring a format along, and is read by the one that is there.
                let format = work.book.style(at).format.clone();
                fresh.set_format(at, &format).unwrap();
                fresh.enter(at, &work.book.typed_text(at)).unwrap();
                fresh.set_format(at, &format).unwrap();
            }
            fresh.compute();
            for (at, _) in work.book.held(Area { sheet: 0, columns: (0, 40), rows: (0, 60) }) { assert_eq!(fresh.shown(at), work.book.shown(at), "{at:?}"); }
        }
    }
    assert!(did.iter().all(|&count| count > 20), "{did:?}");
}

/// Whole columns and rows with a look (259-APP-0294): any changes, against a model that knows how each place looks by
/// itself. The places are the first ones and some far off; what is put in among them is taken from the book.
#[test]
fn lines_against_places() {
    type There = std::collections::BTreeMap<At, (String, String, String)>;
    let mut state = 7u64;
    let mut dice = |sides: u64| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state % sides };
    let (columns, rows): (Vec<u32>, Vec<u32>) = ((0..9).chain([100, COLUMNS - 1]).collect(), (0..14).chain([1000, ROWS - 1]).collect());
    // Formats by conditions (259-APP-0296) by their names: which of them a place has.
    let ruled = |book: &Book, at: At| { let mut all: Vec<String> = book.sheet(at.sheet).unwrap().look.rules.iter().filter(|rule| rule.has(at)).map(|rule| match &rule.kind { rules::Kind::When(_, paint) => paint.name.to_string(), _ => unreachable!() }).collect(); all.sort(); all.join(" ") };
    let is = |book: &Book, at: At| { let style = book.style(at); (book.typed_text(at), format!("{} {:?}", style.format, style.face), ruled(book, at)) };
    let mut did = [0; 11];
    for _ in 0..150 {
        let mut book = Book::new("One", Locale::default());
        book.add_sheet("Two").unwrap();
        let all: Vec<At> = [0, 1].iter().flat_map(|&sheet| columns.iter().flat_map({ let rows = &rows; move |&column| rows.iter().map(move |&row| At { sheet, column, row }) })).collect();
        let mut work = Work::new(book);
        let mut model: There = all.iter().map(|&at| (at, is(&work.book, at))).collect();
        for step in 0..40 {
            let from = At { sheet: dice(2) as u32, column: dice(5) as u32, row: dice(9) as u32 };
            let whole = match dice(8) { 0 | 1 => Whole::Columns, 2 | 3 => Whole::Rows, 4 if dice(4) == 0 => Whole::All, _ => Whole::No };
            work.place = Place { anchor: (dice(2) == 0).then(|| At { sheet: from.sheet, column: from.column + dice(3) as u32, row: from.row + dice(3) as u32 }), whole, ..Place::at(from) };
            let area = work.place.area();
            let was = model.clone();
            let which = dice(11) as usize;
            let mut to = area;
            let done = match which {
                0 => { let text = ["7", "word", "", "1.5"][dice(4) as usize]; let many = whole == Whole::No && dice(2) == 0; let style = was[&from].1.clone(); for (at, there) in &mut model { if *at == from { there.0 = text.into(); } else if many && area.has(*at) { (there.0, there.1) = (text.into(), style.clone()); } } work.enter(text, many).map_err(|wrong| wrong.why) }
                1 => { for (at, there) in &mut model { if area.has(*at) { there.0.clear(); } } work.clear(); Ok(()) }
                2..=4 => {
                    let colour = Some([0xFFFF00, 0x123456][dice(2) as usize]);
                    let change: Box<dyn Fn(&mut Face)> = match dice(4) { 0 => Box::new(|face| face.bold = !face.bold), 1 => Box::new(move |face| face.ground = colour), 2 => Box::new(|face| face.side = Side::Middle), _ => Box::new(|face| *face = Face::default()) };
                    // What it does to a look, by a book of its own.
                    for (at, there) in &mut model { if area.has(*at) { let mut style = work.book.style(*at).clone(); change(&mut style.face); there.1 = format!("{} {:?}", style.format, style.face); } }
                    work.face(change)
                }
                5 | 6 => {
                    let (what, clip) = ([What::All, What::All, What::Values, What::Formats][if which == 6 { 0 } else { dice(4) as usize }], work.clip(which == 6).unwrap());
                    let at = At { sheet: dice(2) as u32, column: if matches!(whole, Whole::Rows | Whole::All) { 0 } else { dice(6) as u32 }, row: if matches!(whole, Whole::Columns | Whole::All) { 0 } else { dice(10) as u32 } };
                    work.place = Place::at(at);
                    to = Area { sheet: at.sheet, columns: (at.column, at.column + area.width() - 1), rows: (at.row, at.row + area.height() - 1) };
                    let done = work.paste(&clip, what);
                    for (place, there) in &mut model {
                        if to.has(*place) {
                            match was.get(&At { sheet: area.sheet, column: place.column - at.column + area.columns.0, row: place.row - at.row + area.rows.0 }) {
                                Some(source) => match what { What::All => *there = source.clone(), What::Formats => (there.1, there.2) = (source.1.clone(), source.2.clone()), What::Values => if !source.0.is_empty() { there.0 = source.0.clone(); } },
                                None => *there = is(&work.book, *place),
                            }
                        } else if which == 6 && area.has(*place) { *there = (String::new(), is(&work.book, *place).1, String::new()); }
                    }
                    done
                }
                7 => {
                    let down = dice(2) == 0;
                    // From the first of them, or for a single one from the one before.
                    let far = if whole != Whole::No { None } else if down { if area.height() > 1 { Some(area.rows.0) } else { area.rows.0.checked_sub(1) } } else if area.width() > 1 { Some(area.columns.0) } else { area.columns.0.checked_sub(1) };
                    if let Some(first) = far { for (at, there) in &mut model { if area.has(*at) { *there = was[&if down { At { row: first, ..*at } } else { At { column: first, ..*at } }].clone(); } } work.fill(down) } else { Ok(()) }
                }
                9 => {
                    let name = ["a", "b", "c"][dice(3) as usize];
                    for (at, there) in &mut model { if area.has(*at) && !there.2.split(' ').any(|its| its == name) { let mut all: Vec<&str> = there.2.split(' ').filter(|its| !its.is_empty()).chain([name]).collect(); all.sort(); there.2 = all.join(" "); } }
                    let kind = rules::Kind::When(rules::Test::Error(name == "a"), std::rc::Rc::new(rules::Paint { name: name.into(), ..Default::default() }));
                    work.relook("a rule", |look| match look.rules.iter().position(|rule| rule.kind == kind) {
                        Some(index) => { let rule = std::rc::Rc::make_mut(&mut look.rules[index]); rule.areas = rules::apart(rule.areas.iter().copied().chain([area]).collect()); }
                        None => look.rules.insert(0, std::rc::Rc::new(rules::Rule { areas: vec![area], kind })),
                    });
                    Ok(())
                }
                10 => { for (at, there) in &mut model { if area.has(*at) { (there.1, there.2) = ("General ".to_string() + &format!("{:?}", Face::default()), String::new()); } } work.as_usual() }
                _ => {
                    let (lines, out) = (dice(2) == 0, dice(2) == 0);
                    if matches!(whole, Whole::No) || matches!((whole, lines), (Whole::Rows, true) | (Whole::Columns, false)) {
                        let (first, count) = if lines { (area.rows.0, area.height()) } else { (area.columns.0, area.width()) };
                        let done = work.shift(lines, out);
                        if done.is_ok() {
                            for (at, there) in &mut model {
                                if at.sheet != area.sheet { continue; }
                                let line = if lines { at.row } else { at.column };
                                let source = if line < first { Some(line) } else if out { Some(line + count) } else { (line >= first + count).then(|| line - count) };
                                let source = source.map(|line| if lines { At { row: line, ..*at } } else { At { column: line, ..*at } });
                                *there = match source.and_then(|source| was.get(&source)) { Some(source) => source.clone(), None => { let mut is = is(&work.book, *at); if source.is_none() { is.0.clear(); } is } };
                            }
                        }
                        done
                    } else { Ok(()) }
                }
            };
            match done { Ok(()) => did[which] += 1, Err(why) => { assert!(which == 8 && why.contains("no room"), "{which} {whole:?} {area:?} {to:?}: {why}"); model = was; } }
            for (at, there) in &model { assert_eq!(&is(&work.book, *at), there, "step {step}: {which} {whole:?} of {area:?} to {to:?}, at {at:?}"); }
            for sheet in [0, 1] {
                // No place is twice in a rule, and none of them is there twice or for nothing.
                let all = &work.book.sheet(sheet).unwrap().look.rules;
                for (index, rule) in all.iter().enumerate() {
                    assert!(!rule.areas.is_empty() && all[..index].iter().all(|other| other.kind != rule.kind), "step {step}: {which}: {all:?}");
                    for (index, area) in rule.areas.iter().enumerate() { assert!(area.sheet == sheet && rule.areas[..index].iter().all(|other| other.columns.1 < area.columns.0 || area.columns.1 < other.columns.0 || other.rows.1 < area.rows.0 || area.rows.1 < other.rows.0), "step {step}: {which}: {rule:?}"); }
                }
            }
            // A cell with nothing in it is held only where its place would look otherwise.
            for sheet in [0, 1] { let look = &work.book.sheet(sheet).unwrap().look; for (at, cell) in work.book.held(all_of(sheet)) { assert!(cell.value != Value::Empty || cell.style != look.style(at.column, at.row), "step {step}: {which} {whole:?}, {at:?}"); } }
        }
        while work.undo().is_some() {}
        assert!(work.book.cells() == 0 && !work.look().is_lined() && [0, 1].iter().all(|&sheet| work.book.sheet(sheet).unwrap().look.rules.is_empty()));
    }
    assert!(did.iter().all(|&count| count > 100), "{did:?}");
}

/// Whole columns and rows get a look from the screen: what is typed there has it, and it is seen to the last row.
#[test]
fn looks_of_lines() {
    let mut s = new();
    typed(&mut s, "Name\tPrice\nTea\t1.5\nMilk\t2\n");
    let ground = |s: &Screen, name: &str| s.work.book.style(at(name)).face.ground;
    goto(&mut s, "B2");
    s.work.place.whole = Whole::Columns;
    s.work.face(|face| face.ground = Some(0xFFFF00)).unwrap();
    s.work.format("0.00").unwrap();
    assert_eq!((ground(&s, "B1"), ground(&s, "B1048576"), ground(&s, "C5"), shown(&s, "B3").as_str()), (Some(0xFFFF00), Some(0xFFFF00), None, "2.00"));
    // Three cells are held and one run, not a million.
    assert_eq!((s.work.book.cells(), s.work.book.sheet(0).unwrap().look.columns.runs().len()), (6, 1));
    goto(&mut s, "B900");
    typed(&mut s, "7\n");
    assert_eq!((shown(&s, "B900").as_str(), ground(&s, "B900")), ("7.00", Some(0xFFFF00)));
    let yellow = draw(&mut s, 80, 25).1.chunks(80).filter(|row| row.iter().any(|cell| cell.style.bg == 0xFFFF00)).count();
    assert!(yellow > 15, "{yellow}");
    // A bold row across it: where they meet both are seen.
    goto(&mut s, "A2");
    s.work.place.whole = Whole::Rows;
    ctrl(&mut s, 'b');
    let look = |s: &Screen, name: &str| s.work.book.style(at(name)).face.in_words();
    assert_eq!([look(&s, "A2"), look(&s, "B2"), look(&s, "C2"), look(&s, "XFD2"), look(&s, "B3")], ["bold", "bold, on yellow", "bold", "bold", "on yellow"]);
    // A cell with the usual look stays so when the column gets another colour and is put in order with its row.
    goto(&mut s, "B3");
    s.work.as_usual().unwrap();
    assert_eq!((look(&s, "B3").as_str(), shown(&s, "B3").as_str()), ("", "2"));
    let area = Area { sheet: 0, columns: (0, 1), rows: (0, 2) };
    s.work.sort(area, true, &[work::By { column: 1, down: true }]).unwrap();
    assert_eq!((shown(&s, "A2").as_str(), look(&s, "B2").as_str(), look(&s, "A2").as_str(), look(&s, "B3").as_str(), look(&s, "C2").as_str()), ("Milk", "", "", "bold, on yellow", "bold"));
    while s.work.undo().is_some() {}
    assert!(!s.work.look().is_lined() && s.work.book.cells() == 0);
}

/// Lines around cells (259-APP-0306): any of them, against a model that knows the line at each edge of the first cells and
/// of some far off. An edge between two cells is one, and what was set last is there.
#[test]
fn lines_around_cells() {
    use cell_styles::{line_at, Edge, EDGES};
    let mut state = 5u64;
    let mut dice = |sides: u64| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state % sides };
    let (columns, rows): (Vec<u32>, Vec<u32>) = ((0..9).chain([100, 101, COLUMNS - 1]).collect(), (0..14).chain([1000, 1001, ROWS - 1]).collect());
    type Edges = BTreeMap<(bool, u32, u32), String>;
    // The line above the cell or to the left of it, by the cell's place; the last line of the sheet is after its last cell.
    let edge_of = |column: u32, row: u32, edge: Edge| match edge { Edge::Above => (true, column, row), Edge::Below => (true, column, row + 1), Edge::Left => (false, column, row), Edge::Right => (false, column + 1, row) };
    let mut did = [[0; 9]; 4];
    for round in 0..120 {
        let mut book = Book::new("One", Locale::default());
        // Some books' usual cells have lines themselves.
        if round % 3 == 2 { book.set_usual(Face::default(), vec![(0, "0.74pt solid #112233".into())]); }
        let usual = if round % 3 == 2 { format!("{:?}", line_at(&Face::default(), &book.usual, Edge::Above)) } else { "None".into() };
        let mut work = Work::new(book);
        let mut model = Edges::new();
        let mut before = Vec::new();
        for step in 0..30 {
            let from = At { sheet: 0, column: dice(6) as u32, row: dice(9) as u32 };
            let whole = match dice(8) { 0 => Whole::Columns, 1 => Whole::Rows, 2 if dice(4) == 0 => Whole::All, _ => Whole::No };
            work.place = Place { anchor: (dice(3) > 0).then(|| At { sheet: 0, column: from.column + dice(3) as u32, row: from.row + dice(4) as u32 }), whole, ..Place::at(from) };
            let area = work.place.area();
            let (places, line) = (dice(9) as usize, cell_styles::LINES_OFFERED.get(dice(8) as usize).map(|(_, line)| format!("{line} #{:06x}", [0, 0xC00000, 0x1234AB][dice(3) as usize])));
            before.push(everything(&work.book));
            let steps = work.steps().0;
            let done = work.lines(work::PLACES[places].1, line.as_deref());
            if done.is_err() { assert!(work.steps().0 == steps && before.pop().as_ref() == Some(&everything(&work.book)), "step {step}"); }
            let seen = {
                let mut face = Face::default();
                cell_styles::set_lines(&mut face.kept, &Vec::new(), &EDGES, line.as_deref());
                format!("{:?}", line_at(&face, &Vec::new(), Edge::Left))
            };
            if done.is_ok() {
                did[match whole { Whole::No => 0, Whole::Columns => 1, Whole::Rows => 2, Whole::All => 3 }][places] += 1;
                for &column in &columns { for &row in &rows { if area.has(At { sheet: 0, column, row }) { for edge in EDGES {
                    let outer = match edge { Edge::Above => row == area.rows.0, Edge::Below => row == area.rows.1, Edge::Left => column == area.columns.0, Edge::Right => column == area.columns.1 };
                    let (flat, named) = (matches!(edge, Edge::Above | Edge::Below), match edge { Edge::Above => 5, Edge::Below => 6, Edge::Left => 7, Edge::Right => 8 });
                    if match places { 0 => true, 1 => outer, 2 => !outer, 3 => !outer && flat, 4 => !outer && !flat, named_place => outer && named_place == named } { model.insert(edge_of(column, row, edge), seen.clone()); }
                } } } }
            }
            // Both cells of an edge are asked, and the stronger of their lines is what is seen.
            for &column in &columns { for &row in &rows { for edge in EDGES {
                // Nothing is at the sheet's end but the border of its last cell.
                if row == ROWS - 1 && edge == Edge::Below || column == COLUMNS - 1 && edge == Edge::Right { continue; }
                let at = At { sheet: 0, column, row };
                let other = match edge { Edge::Above => row.checked_sub(1).map(|row| (At { row, ..at }, Edge::Below)), Edge::Below => Some((At { row: row + 1, ..at }, Edge::Above)), Edge::Left => column.checked_sub(1).map(|column| (At { column, ..at }, Edge::Right)), Edge::Right => Some((At { column: column + 1, ..at }, Edge::Left)) };
                let is = |(at, edge): (At, Edge)| line_at(&work.book.style(at).face, &work.book.usual, edge);
                let there = format!("{:?}", is((at, edge)).max(other.and_then(is)));
                let known = model.get(&edge_of(column, row, edge)).unwrap_or(&usual);
                // Whole columns begin at the sheet's edge: a line between their cells does not keep the one there.
                if &there != known { assert!(places == 2 || places == 3 || places == 4, "round {round} step {step}: {places} {whole:?} {area:?} {line:?}: {edge:?} of {at:?} is {there}, not {known}, {done:?}"); assert!(matches!(whole, Whole::Columns | Whole::Rows | Whole::All) && (row == 0 && edge == Edge::Above || column == 0 && edge == Edge::Left), "round {round} step {step}: {places} {whole:?} {area:?} {line:?}: {edge:?} of {at:?} is {there}, not {known}"); model.insert(edge_of(column, row, edge), there); }
            } } }
            // What is kept is in order, each once, and nothing of it says what the usual cell has.
            for style in work.book.styles() { assert!(style.face.kept.windows(2).all(|two| two[0].0 < two[1].0), "{:?}", style.face.kept); }
        }
        for before in before.iter().rev() { work.undo().unwrap(); assert_eq!(&everything(&work.book), before); }
        assert!(work.undo().is_none());
    }
    println!("{did:?}");
    assert!(did[..3].iter().flatten().filter(|&&count| count > 5).count() >= 25, "{did:?}");
}

/// The same from the menu, and how lines are drawn: below a row in its blanks, between columns in the place of the sheet's own.
#[test]
fn lines_are_drawn() {
    let mut s = new();
    typed(&mut s, "Name\tPrice\nTea\t1.5\nMilk\t2\n");
    let picture = |s: &mut Screen| draw(s, 80, 25).0[2..8].iter().map(|line| line.chars().take(41).collect::<String>()).collect::<Vec<_>>();
    goto(&mut s, "A1:B3");
    menu(&mut s, 4, 4);
    assert!(s.status().contains("DIALOG=FORM") && seen(&mut s, "Lines of A1:B3") && seen(&mut s, "around each cell") && seen(&mut s, "│▁▁▁▁▁▁│"));
    enter(&mut s);
    assert!(s.status().contains("LOOK=lines around"), "{}", s.status());
    goto(&mut s, "E9");
    assert_eq!(picture(&mut s), ["    ▁▁▁▁A▁▁▁▁▁│▁▁▁▁B▁▁▁▁▁│    C     │    ", "  1 Name▁▁▁▁▁▁│Price▁▁▁▁▁│          │    ", "  2 Tea▁▁▁▁▁▁▁│▁▁▁▁▁▁▁1.5│          │    ", "  3 Milk▁▁▁▁▁▁│▁▁▁▁▁▁▁▁▁2│          │    ", "  4           │          │          │    ", "  5           │          │          │    "]);
    let cell_at = |s: &mut Screen, x: usize, y: usize| { let (_, cells, _) = draw(s, 80, 25); cells[y * 80 + x] };
    let theme = &tui::CLASSIC;
    // Black is for white paper: it is bright here, and as it is said on a light ground.
    assert_eq!((cell_at(&mut s, 9, 4).ch, cell_at(&mut s, 9, 4).style), ('▁', tui::Style::new(theme.directory.fg, theme.panel.bg)));
    goto(&mut s, "A1:B3");
    s.work.face(|face| face.ground = Some(0xFFF2CC)).unwrap();
    goto(&mut s, "E9");
    assert_eq!((cell_at(&mut s, 9, 4).ch, cell_at(&mut s, 9, 4).style), ('▁', tui::Style::new(0, 0xFFF2CC)));
    // Another of another colour below them all: the form offers what was chosen last.
    let lined = |s: &mut Screen, name: &str, keys: &str| { goto(s, name); menu(s, 4, 4); for part in keys.split('/') { typed(s, part); press(s, KEY_DOWN); } enter(s) };
    lined(&mut s, "A3:B3", "bbbb/d/r");
    assert!(s.status().contains("LOOK=on light yellow, lines around") && s.work.book.style(at("A3")).face.kept.iter().any(|(_, value)| &**value == "1.76pt double-thin #c00000"), "{:?}", s.work.book.style(at("A3")).face);
    // And the same for the next cells by Enter alone; a medium one between columns.
    goto(&mut s, "C1");
    menu(&mut s, 4, 4);
    assert!(seen(&mut s, "below") && seen(&mut s, "double") && seen(&mut s, "red") && seen(&mut s, "║‗‗‗‗‗‗║"));
    enter(&mut s);
    lined(&mut s, "C2:D4", "bbb/m/b");
    // None at all inside of the first ones: the text goes on over the line that was there.
    lined(&mut s, "A1:B2", "bb/n/");
    lined(&mut s, "C5", "aa/ddd/");
    goto(&mut s, "E9");
    println!("{}", picture(&mut s).join("\n"));
    let red = cell_at(&mut s, 9, 5);
    assert_eq!((red.ch, red.style), ('‗', tui::Style::new(0xC00000, 0xFFF2CC)));
    // One at a time is undone, and nothing between the cells of a single one is said to be so.
    let steps = s.work.steps().0;
    ctrl(&mut s, 'u');
    assert_eq!(s.work.steps(), (steps - 1, 1));
    lined(&mut s, "C9", "bb/t/");
    assert!(s.status().contains("DIALOG=FORM") && seen(&mut s, "nothing is between them: select more cells"));
}

/// Formats by conditions (259-APP-0296) as from the menu and the dialogs: a new one, its cells as they are drawn, another
/// before it, changed, moved, taken away, and each step undone.
#[test]
fn formats_by_conditions() {
    let mut s = new();
    typed(&mut s, "5\n12\n-4\ntext\n20\n");
    let bg = |s: &mut Screen, row: usize| draw(s, 80, 25).1[(row + 2) * 80 + 6].style.bg;
    let plain = tui::CLASSIC.panel.bg;
    goto(&mut s, "A1:A5");
    menu(&mut s, 4, 5);
    assert!(s.status().contains("DIALOG=RULES") && seen(&mut s, "A new one for A1:A5"), "{}", s.status());
    enter(&mut s);
    assert!(s.status().contains("DIALOG=CONDITIONS") && seen(&mut s, "it is more than"));
    enter(&mut s);
    assert!(s.status().contains("DIALOG=FORM") && seen(&mut s, "New format by a condition") && seen(&mut s, "For the cells:"));
    // Without a value it stays and says why.
    enter(&mut s);
    assert!(seen(&mut s, "a value is needed"));
    typed(&mut s, "10\n");
    // Done, the cells are seen again.
    assert!(!s.status().contains("DIALOG"), "{}", s.status());
    goto(&mut s, "A9");
    assert_eq!([1, 2, 3, 4, 5].map(|row| bg(&mut s, row) != plain), [false, true, false, false, true]);
    goto(&mut s, "A2");
    assert!(s.status().contains(" WORN=red on light red") && draw(&mut s, 80, 25).0[0].contains("by a condition"), "{}", s.status());
    // It goes for what is typed there at once.
    typed(&mut s, "1\n");
    goto(&mut s, "A9");
    assert_eq!([1, 2, 5].map(|row| bg(&mut s, row) != plain), [false, false, true]);

    // A formula, relative to the first cell; the new one goes before the other.
    goto(&mut s, "A1:A5");
    menu(&mut s, 4, 5);
    press(&mut s, KEY_HOME);
    enter(&mut s);
    let formula = ruling::ALL.iter().position(|(_, which)| *which == ruling::Which::Formula).unwrap();
    for _ in 0..formula { press(&mut s, KEY_DOWN); }
    enter(&mut s);
    typed(&mut s, "A1>A$1");
    press(&mut s, KEY_DOWN);
    typed(&mut s, " "); // bold
    enter(&mut s);
    let words = |s: &Screen| s.work.look().rules.iter().map(|rule| format!("{} {}", ruling::cells(rule, 40), ruling::in_words(rule, &s.work.book))).collect::<Vec<_>>();
    assert_eq!(words(&s), ["A1:A5 =A1>A$1", "A1:A5 it is more than 10"]);
    goto(&mut s, "A5");
    assert!(s.status().contains(" WORN=bold, red on light red"), "{}", s.status());
    // The list opens at the first that is for the cell; Alt+Down puts it after the other, Del takes it away.
    menu(&mut s, 4, 5);
    assert!(seen(&mut s, "it is more than 10") && seen(&mut s, "A1>A$1"));
    s.key(key(KEY_DOWN, MOD_ALT));
    assert_eq!(words(&s), ["A1:A5 it is more than 10", "A1:A5 =A1>A$1"]);
    s.key(key(KEY_DOWN, MOD_ALT));
    s.key(key(KEY_UP, MOD_ALT));
    assert_eq!(words(&s), ["A1:A5 =A1>A$1", "A1:A5 it is more than 10"]);
    press(&mut s, KEY_DELETE);
    assert_eq!(words(&s), ["A1:A5 it is more than 10"]);
    // The one left is changed: another value and other cells, wrong ones first.
    enter(&mut s);
    assert!(seen(&mut s, "Format by a condition") && seen(&mut s, "Take this format away"));
    ctrl(&mut s, 'y');
    typed(&mut s, "=B1+4");
    for _ in 0..5 { press(&mut s, KEY_DOWN); }
    ctrl(&mut s, 'y');
    typed(&mut s, "nothing\n");
    assert!(s.status().contains("DIALOG=FORM") && seen(&mut s, "cells of this sheet are needed"), "{:?}", draw(&mut s, 80, 25).0);
    ctrl(&mut s, 'y');
    typed(&mut s, "A1:A3 A2:A5 C1\n");
    assert_eq!(words(&s), ["A1:A5 C1 it is more than =B1+4"]);
    // A formula typed is that of the cell the form names, though the rule begins with another one now.
    menu(&mut s, 4, 5);
    enter(&mut s);
    assert!(seen(&mut s, "(formulas as A1 has them)"));
    ctrl(&mut s, 'y');
    typed(&mut s, "=B1+5");
    for _ in 0..5 { press(&mut s, KEY_DOWN); }
    ctrl(&mut s, 'y');
    typed(&mut s, "A4:A5\n");
    assert_eq!(words(&s), ["A4:A5 it is more than =B4+5"]);
    s.work.undo().unwrap();
    // Its cells go with the rows put in, its formulas with the cells, and a copy has it.
    goto(&mut s, "A3");
    s.work.place.whole = Whole::Rows;
    s.work.shift(true, false).unwrap();
    assert_eq!(words(&s), ["A1:A6 C1 it is more than =B1+4"]);
    goto(&mut s, "A6");
    ctrl(&mut s, 'c');
    goto(&mut s, "E9");
    menu(&mut s, 1, 6);
    assert_eq!(words(&s), ["A1:A6 C1 E9 it is more than =B1+4"]);
    goto(&mut s, "E9");
    assert!(!s.status().contains(" WORN="), "{}", s.status());
    typed(&mut s, "30\n");
    goto(&mut s, "E9");
    assert!(s.status().contains(" WORN="), "{}", s.status());
    // "As usual" takes it from these cells only.
    menu(&mut s, 4, 10);
    assert_eq!(words(&s), ["A1:A6 C1 it is more than =B1+4"]);
    // Taken away by the form.
    goto(&mut s, "A1");
    menu(&mut s, 4, 5);
    enter(&mut s);
    for _ in 0..6 { press(&mut s, KEY_DOWN); }
    typed(&mut s, " \n");
    assert!(words(&s).is_empty() && !s.status().contains("DIALOG"));
    // By touch: a line of the lists is pressed.
    let tap = |s: &mut Screen, words: &str| {
        let lines = draw(s, 80, 25).0;
        let y = lines.iter().position(|line| line.contains(words)).unwrap_or_else(|| panic!("{words}: {lines:#?}"));
        let x = lines[y].split(words).next().unwrap().chars().count() + 2;
        s.pointer(x, y, POINTER_LEFT, 0, 0);
        s.pointer(x, y, 0, 0, 0);
    };
    menu(&mut s, 4, 5);
    tap(&mut s, "A new one for A1");
    if s.status().contains("DIALOG=RULES") { tap(&mut s, "A new one for A1"); }
    assert!(s.status().contains("DIALOG=CONDITIONS"), "{}", s.status());
    tap(&mut s, "it is there only once");
    if s.status().contains("DIALOG=CONDITIONS") { tap(&mut s, "it is there only once"); }
    assert!(s.status().contains("DIALOG=FORM") && seen(&mut s, "it is there only once"), "{}", s.status());
    press(&mut s, KEY_ESC);
    // Step by step to where it began, and again to the end.
    let mut steps = 0;
    while s.work.undo().is_some() { steps += 1; }
    assert!(s.work.look().rules.is_empty() && s.work.book.cells() == 0 && steps > 12, "{steps}");
    for _ in 0..steps { s.work.redo().unwrap(); }
    assert!(words(&s).is_empty() && s.work.redo().is_none());
}

/// Colours, bars and signs as they are drawn, with numbers and without them.
#[test]
fn colours_bars_and_signs_are_drawn() {
    let mut s = new();
    typed(&mut s, "0\t0\t0\n5\t5\t5\n10\t10\t10\n-5\t\ttext\n");
    let which = |words: &str| ruling::ALL.iter().find(|(other, _)| *other == words).unwrap().1;
    for (cells, words) in [("B1:B4", "colours: white to blue"), ("A1:A4", "bars, as long as the number is large"), ("C1:C4", "arrows before the numbers")] {
        goto(&mut s, cells);
        menu(&mut s, 4, 5);
        press(&mut s, KEY_HOME);
        enter(&mut s);
        for _ in 0..ruling::ALL.iter().position(|(_, other)| *other == which(words)).unwrap() { press(&mut s, KEY_DOWN); }
        enter(&mut s);
        enter(&mut s);
        press(&mut s, KEY_ESC);
    }
    goto(&mut s, "E9");
    let (lines, cells, _) = draw(&mut s, 80, 25);
    let row = |row: usize| lines[row + 2].chars().skip(4).take(33).collect::<String>();
    // A bar of 5 of 10 with -5 at its other side: a third of 10 characters to the left, two thirds to the right.
    assert_eq!([row(1), row(2), row(3), row(4)], ["         0│         0│▼        0│", "   ▍  ▋  5│         5│►        5│", "   ▍    10│        10│▲       10│", "   ▍    -5│          │text      │"].map(String::from), "{lines:#?}");
    let bg = |column: usize, row: usize| cells[(row + 2) * 80 + column].style.bg;
    assert_eq!((bg(16, 1), bg(16, 3), bg(16, 4)), (0xFFFFFF, 0x5A8AC6, tui::CLASSIC.panel.bg));
    assert_eq!((bg(8, 2), bg(9, 3), bg(13, 3), bg(5, 4)), (0x4A86C8, 0x4A86C8, 0x4A86C8, 0xE04040));
    assert!(bg(13, 2) == tui::CLASSIC.panel.bg && bg(5, 2) == tui::CLASSIC.panel.bg);
    goto(&mut s, "A3");
    assert!(s.status().contains(" BAR=33-100%"), "{}", s.status());
    goto(&mut s, "C3");
    assert!(s.status().contains(" SIGN=▲"), "{}", s.status());
    // The numbers are not shown: the bars and signs still are.
    for name in ["A1", "C1"] {
        goto(&mut s, name);
        menu(&mut s, 4, 5);
        enter(&mut s);
        typed(&mut s, " \n");
        press(&mut s, KEY_ESC);
    }
    goto(&mut s, "E9");
    let (lines, ..) = draw(&mut s, 80, 25);
    let row = |row: usize| lines[row + 2].chars().skip(4).take(33).collect::<String>();
    assert_eq!([row(1), row(3)], ["          │         0│         ▼│", "   ▍      │        10│         ▲│"].map(String::from));
    // Another book has nothing of what was worked out for this one.
    let mut other = new();
    for plain in [false, true] {
        let mut opened = files::open(&std::fs::read("tests/data/calc/rules.ods").unwrap(), "x.ods", false, Locale::default(), Default::default()).unwrap();
        // One rule left, that goes for no cell.
        if plain { let mut look = opened.book.sheet(0).unwrap().look.clone(); look.rules.drain(..40); opened.book.set_look(0, look); }
        other.opened(opened);
        other.work.place = Place::at(at("F4"));
        assert_eq!(draw(&mut other, 110, 25).1[5 * 110 + 50].style.bg != 0xFBAA77, plain);
        assert_eq!(!other.status().contains("WORN="), plain, "{}", other.status());
        assert_eq!(other.work.look().rules.len(), if plain { 1 } else { 41 });
    }
    // On every width of the columns and of the screen.
    for width in [1, 2, 3, 40] {
        let mut look = s.work.look().clone();
        for column in 0..3 { look.widths.insert(column, width); }
        let sheet = s.work.place.cursor.sheet;
        s.work.book.set_look(sheet, look);
        for cols in 1..90 { draw(&mut s, cols, 25); }
    }
}

/// A table is put in order and filtered as from the menu and the dialogs (259-APP-0292).
#[test]
fn sorting() {
    let mut s = new();
    typed(&mut s, "Name\tPrice\tCount\tSum\nTea\t2.5\t4\t=B2*C2\nmilk\t1\t7\t=B3*C3\nBread\t3\t2\t=B4*C4\nTea\t2\t\t=B5*C5\n");
    goto(&mut s, "B3");
    let column = |s: &Screen, name: char| (1..=5).map(|row| shown(s, &format!("{name}{row}"))).collect::<Vec<_>>().join(" ");
    // By the cursor's column at once: the names stay, the formulas go along with their rows.
    menu(&mut s, 5, 1);
    assert_eq!(column(&s, 'A'), "Name milk Tea Tea Bread");
    assert_eq!((column(&s, 'D'), text(&s, "D2")), ("Sum 7 0 10 6".into(), "=B2*C2".into()));
    assert!(s.status().contains("SAID=4 rows of A1:D5 are in order by B"), "{}", s.status());
    ctrl(&mut s, 'u');
    assert_eq!(column(&s, 'A'), "Name Tea milk Bread Tea");
    // By two columns, the second the largest first; empty cells are last either way.
    menu(&mut s, 5, 0);
    assert!(seen(&mut s, "The rows of A1:D5") && seen(&mut s, " By           ◄ B  Price") && seen(&mut s, "[x] The first row has the columns' names"));
    typed(&mut s, "a");
    for _ in 0..2 { press(&mut s, KEY_DOWN); }
    typed(&mut s, "c");
    press(&mut s, KEY_DOWN);
    typed(&mut s, " ");
    enter(&mut s);
    assert_eq!((column(&s, 'A'), column(&s, 'C')), ("Name Bread milk Tea Tea".into(), "Count 2 7 4 ".into()));
    assert!(s.status().contains("in order by A, then C, the largest first"), "{}", s.status());
    // A column selected is not torn from its rows, unless that is asked for.
    goto(&mut s, "B2:B5");
    menu(&mut s, 5, 2);
    assert_eq!((column(&s, 'A'), column(&s, 'B')), ("Name Bread Tea Tea milk".into(), "Price 3 2.5 2 1".into()));
    menu(&mut s, 5, 0);
    assert!(seen(&mut s, "The rows of A2:D5") && seen(&mut s, "[ ] Only the selected cells"));
    press(&mut s, KEY_UP);
    typed(&mut s, " ");
    enter(&mut s);
    assert_eq!((column(&s, 'A'), column(&s, 'B')), ("Name Bread Tea Tea milk".into(), "Price 1 2 2.5 3".into()));
    // The names are among the texts where all is text; there is nothing to sort in an empty place.
    goto(&mut s, "H9");
    menu(&mut s, 5, 0);
    assert!(s.status().contains("WRONG=there is no table here"), "{}", s.status());
}

#[test]
fn filtering() {
    let mut s = new();
    typed(&mut s, "Name\tPrice\tDay\nTea\t2.5\t2026-12-24\nmilk\t1\t2026-12-25\nBread\t3\t2026-12-24\nTea\t2\t2026-12-26\n\t9\n=SUBTOTAL(9;B2:B6)\t=SUM(B2:B6)\n");
    goto(&mut s, "A1:C6");
    ctrl(&mut s, 'l');
    assert!(s.status().contains(" ROWS=5/5 "), "{}", s.status());
    let rows = |s: &mut Screen| { draw(s, 80, 25); s.laid_rows(9) };
    goto(&mut s, "A3");
    // The values to tick: the first line is for all of them.
    s.key(key(KEY_DOWN, MOD_ALT));
    for text in ["═ Name ═", "[x] all", "[x] Bread", "[x] milk", "[x] Tea", "[x] (empty)"] { assert!(seen(&mut s, text), "{text}"); }
    typed(&mut s, " ");
    enter(&mut s);
    assert!(seen(&mut s, "nothing is ticked"));
    for _ in 0..3 { press(&mut s, KEY_DOWN); }
    typed(&mut s, " ");
    enter(&mut s);
    assert_eq!(rows(&mut s), [0, 1, 4, 6, 7, 8, 9, 10, 11]);
    assert!(s.status().contains("AT=A5 ") && s.status().contains("ROWS=2/5") && s.status().contains("2 of 5 rows are shown"), "{}", s.status());
    assert_eq!((shown(&s, "A7"), shown(&s, "B7")), ("4.5".into(), "17.5".into()));
    assert!(seen(&mut s, "2 of 5 rows"));
    // Sums, copies and clearing go by what is shown.
    goto(&mut s, "B2:B5");
    assert!(seen(&mut s, "Sum 4.5"));
    assert_eq!(s.work.copied_text(100).as_deref(), Some("2.5\n2"));
    press(&mut s, KEY_DELETE);
    assert_eq!((shown(&s, "B2"), shown(&s, "B3"), shown(&s, "B5"), shown(&s, "A7")), ("".into(), "1".into(), "".into(), "0".into()));
    ctrl(&mut s, 'u');
    goto(&mut s, "A2:A5");
    ctrl(&mut s, 'x');
    assert!(s.status().contains("WRONG=rows the filter hides are in the way"), "{}", s.status());
    // A second column on top of the first: only what the first one lets pass is offered.
    goto(&mut s, "C2");
    s.key(key(KEY_DOWN, MOD_ALT));
    assert!(seen(&mut s, "2026-12-26") && !seen(&mut s, "2026-12-25"));
    // What is typed narrows the list, and what is seen is what is taken.
    typed(&mut s, "26\n");
    assert!(!s.status().contains("DIALOG"), "{}", s.status());
    assert_eq!(rows(&mut s)[..3], [0, 1, 4], "both days have 26 in them");
    s.key(key(KEY_DOWN, MOD_ALT));
    typed(&mut s, "-26\n");
    assert_eq!(rows(&mut s)[..3], [0, 4, 6]);
    // All of them again, and the filter stays; then by conditions.
    menu(&mut s, 5, 5);
    assert!(s.status().contains("ROWS=5/5"), "{}", s.status());
    goto(&mut s, "B1");
    s.key(key(KEY_DOWN, MOD_ALT));
    press(&mut s, KEY_END); press(&mut s, KEY_DOWN);
    typed(&mut s, "<2");
    press(&mut s, KEY_DOWN);
    typed(&mut s, ">2,5"); // a text, as this book has a point in its numbers
    for _ in 0..2 { press(&mut s, KEY_BACKSPACE); }
    typed(&mut s, ".5");
    press(&mut s, KEY_DOWN);
    typed(&mut s, " \n");
    assert_eq!(rows(&mut s)[..5], [0, 2, 3, 5, 6]);
    // The same conditions are there again, with the sign the user has now.
    menu(&mut s, 6, 2);
    s.key(key(KEY_DOWN, MOD_ALT));
    assert!(seen(&mut s, " >2,5 ") && seen(&mut s, "[x] Either of the two"));
    press(&mut s, KEY_ESC);
    // Another price: the rows stay as they are until the filter is applied again; a row put under the table is of it.
    goto(&mut s, "B3"); typed(&mut s, "2\n");
    assert_eq!(rows(&mut s)[..3], [0, 2, 3]);
    menu(&mut s, 5, 6);
    assert_eq!(rows(&mut s)[..3], [0, 3, 5]);
    // The sign at a name opens the column's dialog; a press on a value ticks it.
    let (lines, ..) = draw(&mut s, 80, 25);
    let names = lines.iter().position(|line| line.contains("Price")).unwrap();
    let signs: Vec<usize> = lines[names].chars().enumerate().filter(|(_, c)| *c == '▼').map(|(x, _)| x).collect();
    assert_eq!(signs.len(), 3);
    s.pointer(signs[0], names, POINTER_LEFT, 0, 0); s.pointer(signs[0], names, 0, 0, 0);
    assert!(s.status().contains("DIALOG=FILTER"));
    let (lines, ..) = draw(&mut s, 80, 25);
    let y = lines.iter().position(|line| line.contains("] Bread")).unwrap();
    s.pointer(40, y, POINTER_LEFT, 0, 0); s.pointer(40, y, 0, 0, 0);
    assert!(seen(&mut s, "[ ] Bread"));
    enter(&mut s);
    assert_eq!(rows(&mut s)[..3], [0, 5, 6]);
    // Rows that are shown are taken out alone, and a row above the table moves the filter down.
    goto(&mut s, "A6");
    menu(&mut s, 2, 2);
    assert_eq!(s.work.look().filter.as_ref().unwrap().rows, (0, 4));
    goto(&mut s, "A1");
    menu(&mut s, 2, 0);
    assert_eq!((s.work.look().filter.as_ref().unwrap().rows, rows(&mut s)[..3].to_vec()), ((1, 5), vec![0, 1, 6]));
    // No filter any more, and it can be taken back.
    ctrl(&mut s, 'l');
    assert!(!s.status().contains("ROWS="));
    assert_eq!(rows(&mut s)[..3], [0, 1, 2]);
    ctrl(&mut s, 'u');
    assert!(s.status().contains("ROWS=0/4"), "{}", s.status());
}

#[test]
fn what_can_be_undone_is_bounded() {
    let mut work = Work::new(Book::new("Sheet1", Locale::default()));
    for n in 0..1200 { work.enter(&n.to_string(), false).unwrap(); }
    assert_eq!(work.steps().0, work::STEPS);
    while work.undo().is_some() {}
    assert!(work.modified(), "the first changes are still there");
    // Large ones by their memory: the last one is always kept.
    let mut work = Work::new(Book::new("Sheet1", Locale::default()));
    work.place = Place { anchor: Some(At { sheet: 0, column: 0, row: 249_999 }), ..Place::at(At { sheet: 0, column: 0, row: 0 }) };
    for n in 0..6 { work.enter(&n.to_string(), true).unwrap(); }
    assert!((1..6).contains(&work.steps().0), "{:?}", work.steps());
    work.place = Place { anchor: Some(At { sheet: 0, column: 1, row: 249_999 }), ..work.place };
    assert!(work.enter("1", true).is_err(), "half a million at once");
    assert!(work.undo().is_some());
}

/// Any keys and presses on any screen: nothing ends the program, and the cell the keys go to is on the screen.
#[test]
fn any_keys_on_any_screen() {
    let mut state = 5u64;
    let mut dice = |sides: u64| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state % sides };
    let codes = [KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_HOME, KEY_END, KEY_PAGE_UP, KEY_PAGE_DOWN, KEY_DELETE, KEY_BACKSPACE, KEY_ESC, KEY_ENTER, KEY_TAB, KEY_INSERT];
    let mut own = Disk::default();
    for round in 0..40 {
        let mut s = Screen::new(Work::new(Book::new("Sheet1", Locale::default())));
        s.system = round % 2 == 0;
        // Every kind of format by a condition to go about in.
        if round % 4 == 2 { s.opened(files::open(&std::fs::read("tests/data/calc/charts.ods").unwrap(), "charts.ods", false, Locale::default(), Default::default()).unwrap()); }
        if round % 4 == 1 { s.opened(files::open(&std::fs::read("tests/data/calc/rules.ods").unwrap(), "rules.ods", false, Locale::default(), Default::default()).unwrap()); }
        let (mut cols, mut rows) = (80, 25);
        s.keeps_as(round);
        for step in 0..1500 {
            if dice(50) == 0 { (cols, rows) = [(80, 25), (160, 50), (1, 1), (20, 6), (12, 9), (300, 4), (45, 80)][dice(7) as usize]; }
            let mods = [0, 0, 0, MOD_SHIFT, MOD_CTRL, MOD_ALT][dice(6) as usize];
            s.modifiers = mods;
            let outcome = match dice(10) {
                0..=2 => { let code = codes[dice(codes.len() as u64) as usize]; s.key(Key(event(code, 0, mods))) }
                3 => s.key(key(f(1 + dice(11) as u16), mods)),
                4 | 5 => { let c = ['1', '=', 'A', '2', '+', '(', ')', ':', 'S', 'U', 'c', 'v', 'x', 'd', 'r', 'u', 'y', 'a', ' ', '"', '\'', '.', 'ж', 'l', 'b'][dice(25) as usize]; s.key(letter(c, mods)) }
                6 => { typed(&mut s, ["=SUM(A1:B9)*2\n", "12\n", "=B2\t", "text\n", "=Sheet1!C:C\n"][dice(5) as usize]); Outcome::Redraw }
                7 if dice(8) == 0 => { press(&mut s, KEY_ESC); if dice(2) == 0 { menu(&mut s, 4, 5) } else { menu(&mut s, 2, 9) } }
                7 => s.pointer(dice(cols as u64) as usize, dice(rows as u64) as usize, POINTER_LEFT, 0, 0),
                8 => s.pointer(dice(cols as u64) as usize, dice(rows as u64) as usize, if dice(2) == 0 { POINTER_LEFT } else { 0 }, 0, 0),
                _ => s.pointer(1, 1, 0, dice(7) as i32 - 3, dice(5) as i32 - 2),
            };
            match &outcome {
                Outcome::Chart(id) => s.show_chart(*id),
                Outcome::List(dir) => s.listed(dir, vec![chooser::Entry { name: "a.csv".into(), dir: false }, chooser::Entry { name: "d".into(), dir: true }]),
                Outcome::Open(path) => s.opened(files::open(b"1;2\n3;4\n", path, dice(2) == 0, Locale::default(), Default::default()).unwrap()),
                Outcome::Save { path, sure } => if !sure && dice(2) == 0 { s.exists(path.clone()); } else { let bytes = s.bytes(None).len(); s.saved(if dice(3) == 0 { Err("no".into()) } else { Ok(bytes) }); },
                _ => {}
            }
            if outcome == Outcome::Paste { s.pasted([None, Some("1\t2\n3"), Some("=A1")][dice(3) as usize]); }
            if s.ask_time { s.time(46380.5); }
            // What was not saved is kept now and then, and put back by a key.
            if dice(8) == 0 { keep(&mut s, step * 700, &mut own); }
            if dice(40) == 0 { comes_back(&s); }
            if dice(300) == 0 { menu(&mut s, 0, 6); keep(&mut s, step * 700, &mut own); }
            let (lines, ..) = draw(&mut s, cols, rows);
            assert_eq!(lines.len(), rows);
            s.status();
        }
    }
}

/// Charts by keys and a press: a new one, its form, the list, one as text, and what files do not have (259-APP-0300).
#[test]
fn charts_are_made_and_shown() {
    let mut s = new();
    typed(&mut s, "Month\tNorth\tSouth\nJan\t120\t80\nFeb\t150\t95\nMar\t90\t-30\n");
    goto(&mut s, "B3");
    // Of the table around the cursor; what is not said is seen from the cells.
    press(&mut s, f(11));
    assert!(s.status().contains("DIALOG=FORM"), "{}", s.status());
    let (lines, ..) = draw(&mut s, 80, 25);
    for text in ["A new chart", "◄", "Columns", "A1:C4", "[x] The first row has names", "[x] The first column has names", "[ ] Each row is a series", "Title:", "Under it:", "At its side:", "The scale:"] { assert!(text == "◄" || lines.iter().any(|line| line.contains(text)), "{text}: {lines:#?}"); }
    // Bars, with a title.
    press(&mut s, KEY_RIGHT);
    for _ in 0..6 { press(&mut s, KEY_DOWN); }
    typed(&mut s, "Sales");
    let Outcome::Chart(id) = enter(&mut s) else { panic!("{}", s.status()) };
    let of = |s: &Screen, id: u32| { let (_, chart) = s.work.book.chart(id).unwrap(); (chart.name.clone(), chart.title.clone(), chart.kind, chart.table().map(|table| area_name(table.cells)), chart.place.cell) };
    assert_eq!(of(&s, id), ("Chart 1".into(), "Sales".into(), chart::Kind::Bars, Some("A1:C4".into()), Some((4, 0))));
    assert_eq!((s.work.steps(), s.status().contains("DIALOG")), ((13, 0), false));
    // Where it can have no window it is lines of text, as long as there are any.
    s.show_chart(id);
    let (lines, ..) = draw(&mut s, 80, 25);
    assert!(lines.iter().any(|line| line.contains("Sales")) && lines.iter().any(|line| line.contains("Jan") && line.contains("███▍ 120")) && lines.iter().any(|line| line.contains("South") && line.contains("█ -30")), "{lines:#?}");
    let (lines, ..) = draw(&mut s, 80, 14);
    assert!(lines.iter().any(|line| line.contains("Up, Down: the rest")) && !lines.iter().any(|line| line.contains("Mar ")), "{lines:#?}");
    press(&mut s, KEY_END);
    assert!(draw(&mut s, 80, 14).0.iter().any(|line| line.contains("Mar ")));
    s.pointer(40, 6, 0, -3, 0);
    assert!(draw(&mut s, 80, 14).0.iter().any(|line| line.contains("Feb ")));
    press(&mut s, KEY_ESC);
    // The list, once there is one: the chart is chosen; the line above it makes another one, under it on the sheet.
    draw(&mut s, 80, 25);
    s.key(key(f(5), MOD_SHIFT));
    assert!(s.status().contains("DIALOG=CHARTS") && seen(&mut s, "Bars") && seen(&mut s, "A new one"));
    assert_eq!(enter(&mut s), Outcome::Chart(id));
    press(&mut s, f(11));
    press(&mut s, KEY_UP);
    enter(&mut s);
    assert!(seen(&mut s, "A new chart"));
    for _ in 0..3 { press(&mut s, KEY_RIGHT); }
    let Outcome::Chart(second) = enter(&mut s) else { panic!() };
    assert_eq!(of(&s, second), ("Chart 2".into(), "".into(), chart::Kind::Pie, Some("A1:C4".into()), Some((4, 20))));
    // Changed by F2 in the list: other cells, and what is wrong stays in the form.
    press(&mut s, f(11));
    press(&mut s, KEY_DOWN);
    press(&mut s, f(2));
    assert!(seen(&mut s, " Chart 2 "), "{:#?}", draw(&mut s, 80, 25).0);
    for _ in 0..2 { press(&mut s, KEY_DOWN); }
    for _ in 0..5 { press(&mut s, KEY_BACKSPACE); }
    assert_eq!(enter(&mut s), Outcome::Redraw);
    assert!(seen(&mut s, "which cells it shows is needed"));
    typed(&mut s, "nowhere\n");
    assert!(seen(&mut s, "neither cells nor a name"));
    for _ in 0..7 { press(&mut s, KEY_BACKSPACE); }
    typed(&mut s, "a1:b4");
    for _ in 0..7 { press(&mut s, KEY_DOWN); }
    typed(&mut s, "10; 5");
    enter(&mut s);
    assert!(seen(&mut s, "ends before it begins"));
    for _ in 0..5 { press(&mut s, KEY_BACKSPACE); }
    typed(&mut s, "-5; ; 2.5");
    assert_eq!(enter(&mut s), Outcome::Chart(second));
    let bounds = |s: &Screen| s.work.book.chart(second).unwrap().1.bounds;
    assert_eq!((of(&s, second).3.as_deref(), bounds(&s)), (Some("A1:B4"), chart::Bounds { from: Some(-5.0), to: None, step: Some(2.5) }));
    // Nothing changed: no step; and a press on the list goes to it, another one shows it (000-APP-0304).
    let steps = s.work.steps();
    press(&mut s, f(11));
    press(&mut s, KEY_DOWN);
    press(&mut s, f(2));
    assert!(seen(&mut s, "-5; ; 2.5"));
    assert_eq!((enter(&mut s), s.work.steps()), (Outcome::Chart(second), steps));
    press(&mut s, f(11));
    let (lines, ..) = draw(&mut s, 80, 25);
    let row = lines.iter().position(|line| line.contains("Chart 2")).unwrap();
    assert_eq!((s.pointer(20, row, POINTER_LEFT, 0, 0), s.status().contains("DIALOG=CHARTS")), (Outcome::Redraw, true));
    s.pointer(20, row, 0, 0, 0);
    assert_eq!(s.pointer(20, row, POINTER_LEFT, 0, 0), Outcome::Chart(second));
    s.pointer(20, row, 0, 0, 0);
    // Taken away, back, and what the files have.
    press(&mut s, f(11));
    press(&mut s, KEY_DELETE);
    press(&mut s, KEY_DELETE);
    assert!(s.work.look().charts.is_empty() && seen(&mut s, "Ctrl+U brings it back"));
    ctrl(&mut s, 'u');
    ctrl(&mut s, 'u');
    assert_eq!(s.work.look().charts.len(), 2);
    assert_eq!(files::lost(&s.work.book, 0, files::Kind::Ods), Vec::<String>::new());
    let kind = |path: &str| files::kind_of(path, Locale::default()).unwrap();
    assert!(files::lost(&s.work.book, 0, kind("a.csv")).contains(&"2 charts".into()));
    assert_eq!(files::lost(&s.work.book, 0, kind("a.xlsx")), Vec::<String>::new());
    for path in ["a.xlsx", "a.ods"] {
        s.file.kind = kind(path);
        let opened = files::open(&s.bytes(None), path, false, Locale::default(), Default::default()).unwrap();
        assert_eq!(opened.said, "With 2 charts: F11 on their sheet");
        s.opened(opened);
        assert_eq!(s.work.look().charts.len(), 2);
    }
    assert_eq!(s.work.look().charts.iter().map(|chart| chart.called()).collect::<Vec<_>>(), ["Sales", "Chart 2"]);
    // Points have x before them without being told so.
    let mut s = new();
    typed(&mut s, "0\t5\n1\t6\n2\t8\n");
    goto(&mut s, "A1:B3");
    press(&mut s, f(11));
    press(&mut s, KEY_END);
    let Outcome::Chart(id) = enter(&mut s) else { panic!() };
    let (_, chart) = s.work.book.chart(id).unwrap();
    assert_eq!((chart.kind, chart.names, chart.series.len()), (chart::Kind::Points, Some(area("A1:A3")), 1));
    // A chart whose sheet is taken out cannot be written: it is told.
    s.key(key(f(6), 0));
    let sheet = s.work.book.add_sheet("Two").unwrap();
    s.work.place = Place::at(At { sheet, column: 0, row: 0 });
    let far = (**s.work.book.chart(id).unwrap().1).clone();
    s.work.relook("a chart", |look| look.charts.push(std::rc::Rc::new(far)));
    s.work.place = Place::at(At { sheet: 0, column: 0, row: 0 });
    s.work.remove_sheet().unwrap();
    assert_eq!(files::lost(&s.work.book, sheet, files::Kind::Ods), ["a chart whose cells are gone"]);
}

#[test]
fn what_a_script_asks_for() {
    use script::{Job, What};
    let job = |arguments: &str| script::read(arguments).expect(arguments);
    for none in ["", "data/costs.ods", "data/", "data/--line.ods", "data/a--line b"] { assert_eq!(script::read(none), None, "{none}: with a screen"); }
    let values = |words: &[&str]| What::Values(words.iter().map(|&word| word.into()).collect());
    let of = |file: &str, sheet: Option<&str>, what: What| Ok(Job { file: file.into(), sheet: sheet.map(Into::into), what, reading: Default::default() });
    assert_eq!(job("data/costs.ods --line B3"), of("data/costs.ods", None, values(&["B3"])));
    assert_eq!(job("data/my costs.ods  --line  B3 Sheet2!A1:C4   Total "), of("data/my costs.ods", None, values(&["B3", "Sheet2!A1:C4", "Total"])));
    assert_eq!(job("a.ods --line 'My sheet'!A1 'It''s, that'!B2 C3"), of("a.ods", None, values(&["'My sheet'!A1", "'It''s, that'!B2", "C3"])));
    assert_eq!(job("a.ods --line B1 =SUM(A1:A3) & \"  x\""), of("a.ods", None, values(&["B1", "=SUM(A1:A3) & \"  x\""])), "a formula goes on to the end");
    assert_eq!(job("a.ods --line \"=IF(A1>2; \"\"yes\"\"; 0)\" B1"), of("a.ods", None, values(&["=IF(A1>2; \"yes\"; 0)", "B1"])), "one in quotes to where they close");
    assert_eq!(job("a.ods --line --sheet \"My sheet\" B1"), of("a.ods", Some("My sheet"), values(&["B1"])));
    assert_eq!(job("a.ods --line --sheets"), of("a.ods", None, What::Sheets));
    assert_eq!(job("a.ods --line --charts"), of("a.ods", None, What::Charts));
    assert_eq!(job("a.ods --line --sheet Main --chart \"Sales by month\""), of("a.ods", Some("Main"), What::Chart("Sales by month".into())));
    let manner = csv::Manner { separator: ',', comma: false, mark: false, returns: false };
    assert_eq!(job("a.ods --line --to CSV --sheet Main"), of("a.ods", Some("Main"), What::Print(manner)));
    assert_eq!(job("a.ods --line --to tsv"), of("a.ods", None, What::Print(csv::Manner { separator: '\t', ..manner })));
    let saved = |arguments: &str| match job(arguments) { Ok(Job { what: What::Save(path, kind), .. }) => (path, kind), other => panic!("{arguments}: {other:?}") };
    assert_eq!(saved("data/a.ods --line --to b.xlsx"), ("data/b.xlsx".into(), files::Kind::Xlsx(xlsx::Sort::default())), "beside the file");
    assert_eq!(saved("data/a.csv --line --to data/b.ods"), ("data/b.ods".into(), files::Kind::Ods));
    assert_eq!(saved("data/a.csv --line --to old/b.ods").0, "data/old/b.ods");
    assert_eq!(saved("data/a.csv --line --to database/b.ods").0, "data/database/b.ods");
    assert_eq!(saved("ram:a.csv --line --to b.ods").0, "ram:b.ods");
    assert_eq!(saved("ram:a.csv --line --to ram:x/b.ods").0, "ram:x/b.ods");
    assert_eq!(saved("a.csv --line --to b.ods").0, "b.ods");
    let reading = |arguments: &str| job(arguments).unwrap().reading;
    assert_eq!(reading("a.csv --line --separator semicolon --encoding cp866 --decimal comma --dates day B3"), csv::Reading { separator: Some(';'), charset: Some(charset::Charset::Cp866), comma: Some(true), day_first: Some(true) });
    assert_eq!(reading("a.csv --line --to b.ods --separator ~ --decimal point"), csv::Reading { separator: Some('~'), comma: Some(false), ..Default::default() });
    assert_eq!(["tab", "bar", "space", ",", "\" \""].map(|word| reading(&format!("a.csv --line --separator {word} B3")).separator.unwrap()), ['\t', '|', ' ', ',', ' ']);
    for (wrong, why) in [
        ("a.csv --line --separator", "--separator takes"), ("a.csv --line --separator ab B1", "--separator takes"), ("a.csv --line --separator \"\"\"\" B1", "--separator takes"), ("a.csv --line --encoding latin2 B1", "takes one of UTF-8, UTF-16 LE"), ("a.csv --line --decimal dot B1", "point or comma"), ("a.csv --line --dates year B1", "month or day"),
        ("--line B3", "the file comes before"), ("data/ --line B3", "the file comes before"), ("a.ods --line", "nothing is asked"), ("a.ods --line --sheet X", "nothing is asked"), ("a.ods --line --sheet", "one name"),
        ("a.ods --line --to", "--to takes"), ("a.ods --line --to b.pdf", "ends with"), ("a.ods --line --to a.ods", "another file"), ("data/a.ods --line --to DATA/A.ODS", "another file"), ("a.ods --line --to csv B3", "values go without"),
        ("a.ods --line --chart", "--chart takes"), ("a.ods --line --sheets --to csv", "--to is not known, or not with"), ("a.ods --line --eval B3", "--eval is not known"), ("a.ods --line \"B3", "not closed"), ("a.ods --line 'B3", "not closed"),
    ] { let said = job(wrong).expect_err(wrong); assert!(said.contains(why) && said.contains("usage: calc FILE --line"), "{wrong}: {said}"); }

    let mut book = Book::new("Main", Locale::default());
    let main = book.sheets()[0];
    let other = book.add_sheet("My sheet").unwrap();
    for (sheet, name, text) in [(main, "A1", "Tea"), (main, "B1", "2.50"), (main, "C1", "2026-12-24"), (main, "A2", "two\twords\nhere"), (main, "B2", "=1/3"), (main, "C2", "=C1+1"), (main, "D2", "=1/0"), (main, "B4", "12%"), (other, "A1", "7:30"), (other, "C3", "TRUE")] {
        let area = formula::read_range(name, At { sheet, column: 0, row: 0 }, &book).unwrap();
        book.enter(area.single().unwrap(), text).unwrap();
    }
    book.name("Prices", Some(Area { sheet: main, columns: (1, 1), rows: (0, 3) })).unwrap();
    book.refresh(46_380.5);
    let mut told = |sheet: u32, asked: &[&str]| script::values(&mut book, sheet, &asked.iter().map(|&word| word.into()).collect::<Vec<String>>());
    let ok = |text: &str| Ok((String::from(text), false));
    assert_eq!(told(main, &["B1"]), ok("2.5\n"));
    assert_eq!(told(main, &["B2", "C2", "A9"]), ok("0.3333333333333333\n2026-12-25\n\n"), "a line each, an empty cell an empty one");
    assert_eq!(told(main, &["A1:C2"]), ok("Tea\t2.5\t2026-12-24\ntwo words here\t0.3333333333333333\t2026-12-25\n"));
    assert_eq!(told(main, &["prices"]), ok("2.5\n0.3333333333333333\n\n0.12\n"));
    assert_eq!(told(main, &["B:B", "A4:XFD4"]).unwrap().0.lines().map(|line| line.matches('\t').count()).collect::<Vec<_>>(), [0, 0, 0, 0, 3], "to the last cell there is");
    assert_eq!(told(main, &["F7:H9"]), ok("\n"), "nothing there: a line");
    assert_eq!(told(main, &["'my SHEET'!A1:C3"]), ok("07:30\t\t\n\t\t\n\t\tTRUE\n"));
    assert_eq!(told(other, &["A1", "Main!A1", "=Main!B1*2", "=A1"]), ok("07:30\nTea\n5\n07:30\n"), "a cell without a sheet is of the one named");
    assert_eq!(told(main, &["=TODAY()", "=C2-C1", "=\"a\"&B1", "=A1:A2"]).unwrap().0, "2026-12-24\n1\na2.5\nTea\n");
    assert_eq!(told(main, &["B1", "D2"]), Ok((String::from("2.5\n#DIV/0!\n"), true)), "an error is said, and that it is one");
    assert!(told(main, &["=SQRT(-1)"]).unwrap().1);
    assert!(told(main, &["Nothing"]).unwrap_err().contains("Nothing is no cell, range or name"));
    assert!(told(main, &["Sheet9!A1"]).unwrap_err().contains("is no cell"));
    assert!(told(main, &["=SUM(1"]).unwrap_err().starts_with("=SUM(1: "));
    assert_eq!(script::sheets(&book), "Main\nMy sheet\n");
    let mut pie = chart::Chart { name: "Chart 1".into(), kind: chart::Kind::Pie, title: "All of it".into(), ..Default::default() };
    pie.show(chart::Table { cells: Area { sheet: main, columns: (0, 1), rows: (0, 1) }, titled: false, named: true, by_rows: false }).unwrap();
    book.sheet_mut(main).unwrap().look.charts.push(std::rc::Rc::new(pie));
    assert_eq!((script::charts(&book, None).as_str(), script::charts(&book, Some(other)).as_str()), ("Main\tChart 1\tPie\tAll of it\n", ""));
    let bars = script::chart(&book, None, "all OF it").unwrap();
    assert!(bars.starts_with("All of it\nTea ") && bars.contains("  88.2 %\n") && script::chart(&book, None, "chart 1").as_ref() == Ok(&bars), "{bars}");
    assert_eq!(script::chart(&book, Some(other), "Chart 1"), Err("there is no chart Chart 1".into()));
    assert_eq!((script::sheet_of(&book, None), script::sheet_of(&book, Some("MY sheet"))), (Ok(main), Ok(other)));
    assert_eq!(script::sheet_of(&book, Some("Third")), Err("there is no sheet Third".into()));
    assert_eq!(String::from_utf8(csv::write(&book, main, manner)).unwrap(), "Tea,2.5,2026-12-24\n\"two\twords\nhere\",0.3333333333333333,2026-12-25,#DIV/0!\n\n,0.12\n");
}

// A press on words of the screen, the lowest of them, and the button let go.
/// While a worker reads a file it is said which, and a press or Esc stops it.
#[test]
fn a_file_that_takes_long_can_be_stopped() {
    let mut s = new();
    let mut cells = vec![Cell::BLANK; 80 * 25];
    let mut waiting = waiting::Waiting::default();
    for (name, shown) in [("a.ods", "a.ods is being read".to_string()), (&*format!("{}таблица.xlsx", "x".repeat(300)), format!("…{}таблица.xlsx is being read", "x".repeat(35)))] {
        let mut grid = Grid::new(&mut cells, 80, 25);
        s.draw(&mut grid, &CLASSIC);
        waiting.draw(&mut grid, "calc", name, 12, &CLASSIC);
        let lines: Vec<String> = cells.chunks(80).map(|row| row.iter().map(|cell| cell.ch).collect()).collect();
        for words in [&*shown, "12 s", "[ Esc: stop ]"] { assert!(lines.iter().any(|line| line.contains(words)), "{words}: {lines:#?}"); }
        let y = lines.iter().position(|line| line.contains("Esc: stop")).unwrap();
        let x = lines[y][..lines[y].find("Esc: stop").unwrap()].chars().count();
        assert!(waiting.press(x, y) && !waiting.press(x, y - 1) && !waiting.press(2, y));
    }
    assert!(waiting.key(key(KEY_ESC, 0)) && !waiting.key(key(KEY_ENTER, 0)) && !waiting.key(letter('q', 0)));
}

fn on(s: &mut Screen, words: &str) -> Outcome {
    let (screen, ..) = draw(s, 80, 25);
    let (x, y) = screen.iter().enumerate().rev().find_map(|(y, line)| line.find(words).map(|at| (line[..at].chars().count() + 1, y))).unwrap_or_else(|| panic!("no {words}: {screen:#?}"));
    let outcome = s.pointer(x, y, POINTER_LEFT, 0, 0);
    s.pointer(x, y, 0, 0, 0);
    outcome
}

#[test]
fn dialogs_are_answered_by_the_mouse() {
    // 000-APP-0304. A changed book: each answer, and a press beside them that is none.
    let changed = || { let mut s = new(); typed(&mut s, "1\n"); press(&mut s, f(10)); s };
    let mut s = changed();
    on(&mut s, "[ Cancel ]");
    assert!(!s.status().contains("DIALOG"));
    assert_eq!(on(&mut changed(), "[ Do not save ]"), Outcome::Quit);
    let mut s = changed();
    on(&mut s, "[ Save ]");
    assert!(s.status().contains("DIALOG=SAVEAS"), "a name is asked for: {}", s.status());
    let mut s = changed();
    draw(&mut s, 80, 25);
    assert_eq!((s.pointer(2, 3, POINTER_LEFT, 0, 0), s.status().contains("DIALOG")), (Outcome::Ignored, true));
    // A form: its fields and its buttons.
    let mut s = new();
    typed(&mut s, "5\n12\n-4\n");
    press(&mut s, f(5));
    typed(&mut s, "C7");
    on(&mut s, "[ OK ]");
    assert_eq!(selected(&s), "C7");
    press(&mut s, f(5));
    typed(&mut s, "D9");
    on(&mut s, "[ Cancel ]");
    assert_eq!((selected(&s).as_str(), s.status().contains("DIALOG")), ("C7", false));
    // Formats: a press takes one, or the one that was typed is taken, or none.
    goto(&mut s, "A1");
    menu(&mut s, 4, 0);
    assert!(s.status().contains("DIALOG=FORMATS"), "{}", s.status());
    on(&mut s, "[ Cancel ]");
    assert_eq!(shown(&s, "A1"), "5");
    menu(&mut s, 4, 0);
    typed(&mut s, "0.000");
    on(&mut s, "[ OK ]");
    assert_eq!(shown(&s, "A1"), "5.000");
    // Conditions: the kinds, back and on; one that was made is gone to, then changed or taken away.
    goto(&mut s, "A1:A3");
    menu(&mut s, 4, 5);
    on(&mut s, "A new one for A1:A3");
    assert!(s.status().contains("DIALOG=CONDITIONS"), "the row the list begins at is taken at once: {}", s.status());
    on(&mut s, "Esc: back");
    on(&mut s, "Enter: change");
    on(&mut s, "Enter: take it");
    assert!(s.status().contains("DIALOG=FORM"), "{}", s.status());
    typed(&mut s, "3");
    on(&mut s, "[ OK ]");
    menu(&mut s, 4, 5);
    on(&mut s, "Esc: close");
    assert!(!s.status().contains("DIALOG"));
    menu(&mut s, 4, 5);
    on(&mut s, "A new one for");
    assert!(s.status().contains("DIALOG=RULES"), "gone to: {}", s.status());
    on(&mut s, "more than 3");
    assert!(s.status().contains("DIALOG=RULES"), "gone to: {}", s.status());
    on(&mut s, "more than 3");
    assert!(s.status().contains("DIALOG=FORM"), "and changed: {}", s.status());
    on(&mut s, "[ Cancel ]");
    menu(&mut s, 4, 5);
    on(&mut s, "Del: remove");
    assert!(!seen(&mut s, "more than 3"));
    // The file to open: none.
    s.listed("ram:", vec![chooser::Entry { name: "a.csv".into(), dir: false }]);
    on(&mut s, "[ Cancel ]");
    assert!(!s.status().contains("DIALOG"), "{}", s.status());
    // How a text is read.
    let mut files = BTreeMap::from([(String::from("ram:t.csv"), b"a~b\n1~2\n".to_vec())]);
    disk(&mut s, &mut files, Outcome::Open("ram:t.csv".into()));
    let ask = |s: &mut Screen, files: &mut BTreeMap<String, Vec<u8>>| { let outcome = menu(s, 0, 5); disk(s, files, outcome); assert!(s.status().contains("DIALOG=TEXT"), "{}", s.status()); };
    ask(&mut s, &mut files);
    on(&mut s, "[ Leave it as it is ]");
    assert_eq!((shown(&s, "A1").as_str(), s.status().contains("DIALOG")), ("a~b", false));
    ask(&mut s, &mut files);
    on(&mut s, "Another sign:");
    let outcome = s.key(letter('~', 0));
    disk(&mut s, &mut files, outcome);
    let outcome = on(&mut s, "[ Read it so ]");
    disk(&mut s, &mut files, outcome);
    assert_eq!((shown(&s, "B2").as_str(), s.status().contains("DIALOG")), ("2", false));
    // A filter's conditions and its ticks.
    let mut s = new();
    typed(&mut s, "Name\nTea\nMilk\nTea\n");
    goto(&mut s, "A1");
    menu(&mut s, 5, 3);
    menu(&mut s, 5, 4);
    assert!(s.status().contains("DIALOG=FILTER"), "{}", s.status());
    on(&mut s, "] Milk");
    on(&mut s, "[ OK ]");
    draw(&mut s, 80, 25);
    assert_eq!(s.laid_rows(3), [0, 1, 3]);
    menu(&mut s, 5, 4);
    on(&mut s, "] Tea");
    on(&mut s, "[ Cancel ]");
    draw(&mut s, 80, 25);
    assert_eq!(s.laid_rows(3), [0, 1, 3]);
}

#[test]
fn a_closed_window_asks_about_a_changed_book() {
    // Nothing to ask about: it ends, whatever is open.
    for open in [0, 1, 3, 7, 9] { let mut s = new(); if open > 0 { press(&mut s, f(open)); } assert_eq!(s.closes(), Outcome::Quit, "F{open}"); }
    // Changed, or a cell is being typed: the question F10 asks, over whatever was open.
    for (text, open) in [("1\n", 0), ("1", 0), ("1\n", 1), ("1\n", 7), ("1\n", 9)] {
        let mut s = new();
        typed(&mut s, text);
        if open > 0 { press(&mut s, f(open)); }
        assert_eq!((s.closes(), s.waits()), (Outcome::Redraw, true));
        assert!(s.status().contains("DIALOG=UNSAVED") && self::text(&s, "A1") == "1", "{}", s.status());
        // Closed again: the same question, the answer chosen stays.
        press(&mut s, KEY_RIGHT);
        assert_eq!(s.closes(), Outcome::Redraw);
        assert_eq!(enter(&mut s), Outcome::Quit);
        let mut s = new();
        typed(&mut s, text);
        s.closes();
        assert_eq!((press(&mut s, KEY_ESC), s.waits(), self::text(&s, "A1").as_str()), (Outcome::Redraw, false, "1"));
        assert_eq!((s.closes(), s.waits()), (Outcome::Redraw, true));
    }
    // What was typed cannot be taken: it is shown, and the program stays.
    let mut s = new();
    typed(&mut s, "=1+");
    assert_eq!(s.closes(), Outcome::Redraw);
    assert!(!s.waits() && seen(&mut s, "=1+"));
}

// --- What was not saved comes back (000-APP-0390) ---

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
    let mut s = new();
    s.root = "ram:".into();
    s.keeps_as(writer);
    if !path.is_empty() { s.opened(files::open(text.as_bytes(), path, false, Locale::default(), Default::default()).unwrap()); }
    s.time(46380.5);
    s
}
/// The book of a screen, packed and unpacked, is the same one: in its file, and in the value and the text of every cell.
fn comes_back(s: &Screen) {
    let (book, cursor) = (&s.work.book, s.work.place.cursor);
    let (came, at) = wire::unpack(&wire::pack(book, cursor, unsaved::MOST).unwrap()).unwrap();
    assert!((at.column, at.row, book.sheets()[at.sheet as usize]) == (cursor.column, cursor.row, cursor.sheet) && ods::write(book, cursor, None) == ods::write(&came, at, None), "{}", s.status());
    for (&one, &other) in book.sheets().iter().zip(came.sheets()) {
        let (held, back) = (book.held(all_of(one)), came.held(all_of(other)));
        assert_eq!(held.len(), back.len());
        for ((at, cell), (place, kept)) in held.iter().zip(&back) { assert_eq!((at.column, at.row, &cell.value, book.typed_text(*at)), (place.column, place.row, &kept.value, came.typed_text(*place))); }
    }
}

#[test]
fn what_was_not_saved_comes_back() {
    let first = "Tea,3\nCoffee,4\n";
    let mut own = Disk::default();
    let mut s = run(first, "ram:a.csv", 1);
    assert_eq!(keep(&mut s, 0, &mut own), unsaved::Kept::default());
    // Two seconds after the last change, not before; what is typed in a cell is none until the cell takes it.
    goto(&mut s, "B3");
    typed(&mut s, "=B1*B2\n");
    assert_eq!(keep(&mut s, 1000, &mut own).again, Some(2000));
    typed(&mut s, "=SU");
    assert_eq!(keep(&mut s, 2900, &mut own).again, Some(100));
    let kept = keep(&mut s, 3000, &mut own);
    assert!(kept.again.is_none() && !kept.shown && kept.told.len() == 1 && kept.told[0].starts_with("KEPT ") && kept.told[0].ends_with(" BYTES OF ram:a.csv IN 1-0.kept"), "{kept:?}");
    typed(&mut s, "M(B1:B3)\n");
    let place = s.work.place.cursor;
    keep(&mut s, 60_000, &mut own);
    keep(&mut s, 62_000, &mut own);
    // Nothing is written again while nothing changes: not for the time, nor for another cell that is gone to.
    let steps = own.steps;
    goto(&mut s, "A1");
    s.time(46381.25);
    assert_eq!((keep(&mut s, 70_000, &mut own), own.steps, own.records()), (unsaved::Kept::default(), steps, vec!["1-1.kept"]));
    // The program is gone; the next one offers it before anything is typed.
    let mut s = run(first, "ram:a.csv", 2);
    assert!(s.asks_kept() && keep(&mut s, 0, &mut own).shown && !s.asks_kept());
    assert!(s.status().contains("DIALOG=KEPT") && seen(&mut s, "ram:a.csv as it was at 1980-00-00 00:00") && seen(&mut s, "Put it back?") && seen(&mut s, "[ Restore ] [ Later ] [ Throw away ]"));
    enter(&mut s);
    let kept = keep(&mut s, 0, &mut own);
    assert_eq!((kept.told, kept.shown), (vec!["RESTORED FROM 1-1.kept".to_string()], true));
    assert!(s.ask_time && s.work.modified() && s.work.place.cursor == place && seen(&mut s, "What was not saved is back"), "{}", s.status());
    let texts = |s: &Screen| ["B1", "B3", "B4"].map(|cell| (s.work.book.value(at(cell)).clone(), s.work.book.typed_text(at(cell))));
    assert_eq!(texts(&s), [(Value::Number(3.0), "3".into()), (Value::Number(12.0), "=B1*B2".into()), (Value::Number(19.0), "=SUM(B1:B3)".into())]);
    // It stays kept, under its name, until another state is.
    s.time(46381.25);
    assert_eq!((keep(&mut s, 60_000, &mut own), own.records()), (unsaved::Kept::default(), vec!["1-1.kept"]));
    // Taken back the file is as it was, and nothing is kept; done again it is.
    ctrl(&mut s, 'u');
    assert_eq!((texts(&s)[1].clone(), s.work.modified()), ((Value::Empty, String::new()), false));
    assert_eq!(keep(&mut s, 60_000, &mut own).told, ["NO LONGER KEPT: 1-1.kept"]);
    ctrl(&mut s, 'y');
    assert_eq!(texts(&s)[2].0, Value::Number(19.0));
    keep(&mut s, 61_000, &mut own);
    keep(&mut s, 63_000, &mut own);
    assert_eq!(own.records(), ["2-0.kept"]);
    // Saved, it is no longer needed.
    let mut outcome = press(&mut s, f(4));
    if s.status().contains("DIALOG=LOSES") { outcome = enter(&mut s); }
    assert!(matches!(outcome, Outcome::Save { sure: true, .. }), "{}", s.status());
    s.saved(Ok(10));
    keep(&mut s, 63_000, &mut own);
    assert!(own.files.is_empty());
}

/// A record is the whole book: what its file has no place for, and what is in it of a sheet that is gone.
#[test]
fn a_record_has_what_the_file_has_not() {
    let mut own = Disk::default();
    let mut s = run("1,2\n", "ram:a.csv", 1);
    let first = s.work.book.sheets()[0];
    s.work.add_sheet("Second").unwrap();
    s.work.book.sheet(first).unwrap();
    typed(&mut s, "=a!A1+1\n");
    keep(&mut s, 0, &mut own);
    keep(&mut s, 2000, &mut own);
    comes_back(&s);
    let mut s = run("1,2\n", "ram:a.csv", 2);
    keep(&mut s, 0, &mut own);
    enter(&mut s);
    keep(&mut s, 0, &mut own);
    assert_eq!(s.work.book.sheets().len(), 2);
    comes_back(&s);
}

#[test]
fn nothing_is_kept_of_what_was_given_up() {
    let large: String = (0..30_000).map(|row| format!("item {row},{}.5\n", row * 7)).collect();
    for way in 0..5 {
        let mut own = Disk::default();
        let mut s = run(&large, "ram:a.csv", 1);
        keep(&mut s, 0, &mut own);
        typed(&mut s, "b\n");
        keep(&mut s, 0, &mut own);
        // In two of the ways the record is not whole yet.
        if way > 2 { s.keep(2000, &mut own); s.keep(2000, &mut own); assert!(own.open.is_some()); } else { keep(&mut s, 2000, &mut own); assert_eq!(own.records().len(), 1); }
        match way {
            0 | 3 => { press(&mut s, f(10)); press(&mut s, KEY_RIGHT); assert_eq!(enter(&mut s), Outcome::Quit); }
            1 => { press(&mut s, f(10)); assert!(matches!(enter(&mut s), Outcome::Save { .. })); assert_eq!(s.saved(Ok(7)), Outcome::Quit); }
            _ => {
                menu(&mut s, 0, 0); press(&mut s, KEY_RIGHT); enter(&mut s);
                keep(&mut s, 2000, &mut own);
                assert!(own.files.is_empty() && own.open.is_none() && !s.waits(), "{way}");
            }
        }
        s.leave(&mut own);
        assert!(own.files.is_empty() && own.open.is_none(), "{way}");
    }
    // A disk that is full is said once, and the work goes on.
    let mut own = Disk { room: Some(100), ..Disk::default() };
    let mut s = run("1,2\n", "ram:a.csv", 1);
    typed(&mut s, "b\n");
    keep(&mut s, 0, &mut own);
    let kept = keep(&mut s, 2000, &mut own);
    assert!(kept.shown && kept.told == ["NOT KEPT: the disk is full"] && own.files.is_empty() && seen(&mut s, "What is not saved is not kept for a crash: the disk is full"), "{kept:?}");
    typed(&mut s, "c\n");
    assert!(!keep(&mut s, 62_000, &mut own).shown);
}

#[test]
fn a_new_book_and_the_list_of_all() {
    let mut own = Disk::default();
    for (n, path, words) in [(1, "", "a new one\n"), (2, "ram:a.csv", "of a\n"), (3, "data/b.csv", "of b\n")] {
        let mut s = run("1\n", path, n);
        keep(&mut s, 0, &mut own);
        assert!(!s.waits());
        typed(&mut s, words);
        for now in [0, 2000] { keep(&mut s, now, &mut own); }
    }
    assert_eq!(own.files.len(), 3);
    // Without a file the new one is offered; left there, it is in the list with the others.
    let mut s = run("", "", 4);
    keep(&mut s, 0, &mut own);
    assert!(seen(&mut s, "A new book as it was at"));
    press(&mut s, KEY_ESC);
    keep(&mut s, 0, &mut own);
    assert!(!s.waits() && own.files.len() == 3);
    let list = |s: &mut Screen, own: &mut Disk| { menu(s, 0, 6); assert!(keep(s, 0, own).shown && s.status().contains("DIALOG=NOTSAVED"), "{}", s.status()); };
    list(&mut s, &mut own);
    let rows = draw(&mut s, 80, 25).0;
    let row = |text: &str| rows.iter().position(|row| row.contains(text)).unwrap_or_else(|| panic!("{text}: {rows:#?}"));
    assert!(row("data/b.csv") < row("ram:a.csv") && row("ram:a.csv") < row("(a new book)"));
    // One of a file that is not open is opened, and offered there: by a press as by Enter.
    let (y, x) = (row("ram:a.csv"), rows[row("ram:a.csv")].chars().position(|c| c == 'r').unwrap());
    assert_eq!(s.pointer(x, y, POINTER_LEFT, 0, 0), Outcome::Open("ram:a.csv".into()));
    s.opened(files::open(b"1\n", "ram:a.csv", false, Locale::default(), Default::default()).unwrap());
    assert!(!s.asks_kept() && seen(&mut s, "ram:a.csv as it was at"));
    enter(&mut s);
    keep(&mut s, 0, &mut own);
    assert_eq!(s.work.book.typed_text(at("A1")), "of a");
    // The new one, in the place of this one, which is asked about first.
    list(&mut s, &mut own);
    press(&mut s, KEY_DOWN);
    enter(&mut s);
    assert!(s.status().contains("DIALOG=UNSAVED"), "{}", s.status());
    press(&mut s, KEY_RIGHT);
    enter(&mut s);
    assert!(s.file.path.is_empty() && seen(&mut s, "A new book as it was at"));
    enter(&mut s);
    keep(&mut s, 0, &mut own);
    assert_eq!((s.work.book.typed_text(at("A1")).as_str(), own.files.len()), ("a new one", 2));
    // Of a file that cannot be opened what was not saved goes into a new book.
    list(&mut s, &mut own);
    press(&mut s, KEY_RIGHT);
    enter(&mut s);
    press(&mut s, KEY_RIGHT);
    assert_eq!(enter(&mut s), Outcome::Open("data/b.csv".into()));
    s.refused("data/b.csv: no such file".into());
    assert!(s.file.path.is_empty() && seen(&mut s, "data/b.csv as it was at") && seen(&mut s, "data/b.csv: no such file"));
    // Thrown away it is gone; the cancelled question leaves all as it is.
    press(&mut s, KEY_RIGHT);
    press(&mut s, KEY_RIGHT);
    enter(&mut s);
    assert!(keep(&mut s, 0, &mut own).told[0].starts_with("THROWN AWAY: 3-0.kept"));
    typed(&mut s, "x\n");
    let mut other = run("1\n", "data/c.csv", 5);
    typed(&mut other, "of c\n");
    for now in [0, 2000] { keep(&mut other, now, &mut own); }
    list(&mut s, &mut own);
    enter(&mut s);
    press(&mut s, KEY_ESC);
    assert!(!s.waits() && !s.asks_kept());
    s.refused("something else".into());
    assert!(!s.waits() && s.work.book.typed_text(at("A1")) == "x");
}

/// A file that another program changed since it was read is asked about before it is written over.
#[test]
fn a_file_changed_by_another_program_is_asked_about() {
    let mut s = run("1,2\n", "ram:a.csv", 1);
    s.file.stamp = Some(Some((4, 1000)));
    typed(&mut s, "5\n");
    let Outcome::Save { path, sure: true } = press(&mut s, f(4)) else { panic!("{}", s.status()) };
    assert!(!s.asks_first(&path, true, Some(Some((4, 1000)))) && !s.asks_first(&path, true, None));
    assert!(s.asks_first(&path, true, Some(Some((9, 1001)))) && s.status().contains("DIALOG=CHANGED") && seen(&mut s, "Another program changed a.csv since it was read here."));
    // Another name is chosen unless the user says otherwise; written over, it is asked about no more.
    enter(&mut s);
    assert!(s.status().contains("DIALOG=SAVEAS"));
    press(&mut s, KEY_ESC);
    press(&mut s, f(4));
    s.file.stamp = Some(Some((4, 1000)));
    assert!(s.asks_first(&path, true, Some(None)));
    press(&mut s, KEY_LEFT);
    assert_eq!(enter(&mut s), Outcome::Save { path: path.clone(), sure: true });
    assert!(!s.asks_first(&path, true, Some(None)));
    s.saved(Ok(6));
    assert!(s.file.stamp.is_none() && !s.work.modified());
    // Another file that is there is asked about as before.
    assert!(!s.asks_first("ram:b.csv", false, Some(None)) && s.asks_first("ram:b.csv", false, Some(Some((1, 1)))) && s.status().contains("DIALOG=EXISTS"));
}
