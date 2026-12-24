//! Host tests of `calc`'s charts (calc/src/chart.rs, plot.rs, ods_charts.rs, 259-APP-0300): what of a table is shown, how a
//! chart follows its cells, scales, bars of text, pictures, and files with charts of LibreOffice's and our own.
#![allow(dead_code)]
extern crate alloc;
#[path = "../calc/src/book.rs"]
mod book;
#[path = "../calc/src/column.rs"]
mod column;
#[path = "../calc/src/chart.rs"]
mod chart;
#[path = "../libmind/src/charset.rs"]
mod charset;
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
#[path = "../calc/src/eval.rs"]
mod eval;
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
#[path = "../calc/src/readers.rs"]
mod readers;
#[path = "../calc/src/rules.rs"]
mod rules;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../calc/src/number_styles.rs"]
mod number_styles;
#[path = "../calc/src/ods.rs"]
mod ods;
#[path = "../calc/src/ods_charts.rs"]
mod ods_charts;
#[path = "../calc/src/package.rs"]
mod package;
#[path = "../calc/src/plot.rs"]
mod plot;
#[path = "../common/font16.rs"]
mod font16;
#[path = "../calc/src/xlsx.rs"]
mod xlsx;
#[path = "../calc/src/xlsx_filters.rs"]
mod xlsx_filters;
#[path = "../calc/src/xlsx_rules.rs"]
mod xlsx_rules;
#[path = "../calc/src/xlsx_styles.rs"]
mod xlsx_styles;
#[path = "../calc/src/xlsx_tables.rs"]
mod xlsx_tables;
#[path = "../calc/src/value.rs"]
mod value;
#[path = "../calc/src/work.rs"]
mod work;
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

use book::Book;
use chart::{Bounds, Chart, Data, Kind, Named, Scale, Series, Stack, Table, KINDS, STACKS};
use formula::{read_range, Area, At};
use value::Locale;
use work::{Place, Whole, Work};

const PLAIN: Locale = Locale { comma: false, russian: false };
fn area(name: &str) -> Area { read_range(name, At { sheet: 0, column: 0, row: 0 }, &Book::new("Sheet1", PLAIN)).unwrap() }
/// A book with these lines of cells, parted by spaces; `.` is an empty one.
fn book(lines: &str) -> Book {
    let mut book = Book::new("Sheet1", PLAIN);
    for (row, line) in lines.lines().map(str::trim).filter(|line| !line.is_empty()).enumerate() {
        for (column, text) in line.split_whitespace().enumerate().filter(|(_, text)| *text != ".") { book.enter(At { sheet: 0, column: column as u32, row: row as u32 }, text).unwrap(); }
    }
    book.compute();
    book
}
const SALES: &str = "Month North South East\nJan 120 80 30\nFeb 150 95 42\nMar 90 130 55\nApr 175 110 -20\nMay 210 140 61";
fn chart(kind: Kind, stack: Stack, cells: &str, book: &Book) -> Chart {
    let mut chart = Chart { kind, stack, name: "Chart 1".into(), ..Chart::default() };
    chart.show(Table::guess(area(cells), book)).unwrap();
    chart
}
fn painted(chart: &Chart, book: &Book, width: usize, height: usize, pointer: Option<(usize, usize)>) -> Vec<u32> {
    let mut pixels = vec![0u32; width * height];
    plot::draw(&mut plot::Canvas::new(&mut pixels, width, height, width), chart, &Data::of(chart, book), pointer);
    pixels
}
/// The box all pixels of a colour are in, and how many there are.
fn seen(pixels: &[u32], width: usize, colour: u32) -> Option<([usize; 4], usize)> {
    let all: Vec<(usize, usize)> = pixels.iter().enumerate().filter(|(_, &pixel)| pixel == colour).map(|(at, _)| (at % width, at / width)).collect();
    let (x, y) = (all.iter().map(|at| at.0), all.iter().map(|at| at.1));
    Some(([x.clone().min()?, y.clone().min()?, x.max()? + 1, y.max()? + 1], all.len()))
}
struct Dice(u64);
impl Dice { fn of(&mut self, sides: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % sides } }

#[test]
fn what_a_table_has() {
    for (cells, lines, titled, named, by_rows) in [
        ("A1:D6", SALES, true, true, false),
        ("A1:D3", SALES, true, true, true), // more series than places: they are the rows
        ("A2:D6", SALES, false, true, false),
        ("B1:D6", SALES, true, false, false),
        ("B2:D6", SALES, false, false, false),
        ("B2:B6", SALES, false, false, false),
        ("B2:D2", SALES, false, false, true),
        ("A1:B6", SALES, true, true, false),
        ("A1:C4", ". Tea Milk\n2026-12-24 1 2\n2026-12-25 3 4\n2026-12-26 3 4", true, true, false), // days are names
        ("A1:C3", "1 2 3\n4 5 6\n7 8 9", false, false, false),
        ("A1:A1", "7", false, false, false),
        ("A1:C9", "a b c", false, true, true), // only names: nothing is one
    ] {
        let book = book(lines);
        let table = Table::guess(area(cells), &book);
        assert_eq!((table.titled, table.named, table.by_rows), (titled, named, by_rows), "{cells} of {lines}");
    }
    // Whole columns end where the cells do.
    let book = book(SALES);
    assert_eq!(Table::guess(area("A:D"), &book).cells, area("A1:D6"));
    assert_eq!(Table::guess(area("A3:XFD3"), &book).cells, area("A3:D3"));
    // What was shown is found again, however it is said.
    for titled in [false, true] { for named in [false, true] { for by_rows in [false, true] { for cells in ["A1:D6", "C3:D9", "A1:C3"] {
        let table = Table { cells: area(cells), titled, named, by_rows };
        let mut chart = Chart::default();
        chart.show(table).unwrap();
        assert_eq!(chart.table(), Some(table));
        assert_eq!(chart.series.len() as u32, if by_rows { table.cells.height() - titled as u32 } else { table.cells.width() - named as u32 });
    } } } }
    // A column of values with a name before it; a row of them.
    for (cells, titled, named, by_rows) in [("A1:B6", true, true, false), ("B1:B6", true, false, false), ("B2:B6", false, false, false), ("A2:D2", false, true, true)] {
        let table = Table { cells: area(cells), titled, named, by_rows };
        let mut chart = Chart::default();
        chart.show(table).unwrap();
        assert_eq!((chart.table(), chart.series.len()), (Some(table), 1), "{cells}");
    }
    assert!(Chart::default().show(Table { cells: area("A1:A9"), titled: false, named: true, by_rows: false }).is_err(), "names alone");
    assert!(Chart::default().show(Table { cells: area("A1:ZZ9"), titled: false, named: false, by_rows: false }).is_err(), "702 series");
}

#[test]
fn a_chart_follows_its_cells() {
    let mut work = Work::new(book(SALES));
    let second = work.book.add_sheet("Other").unwrap();
    let own = chart(Kind::Lines, Stack::Beside, "A1:D6", &work.book);
    let id = own.id;
    // One on another sheet shows the same cells.
    work.place = Place::at(At { sheet: second, column: 0, row: 0 });
    let mut other = own.clone();
    (other.id, other.place.cell) = (chart::next_id(), Some((2, 3)));
    let far = other.id;
    work.relook("a chart", |look| look.charts.push(std::rc::Rc::new(other)));
    work.place = Place::at(At { sheet: 0, column: 0, row: 0 });
    work.relook("a chart", |look| { let mut own = own; own.place.cell = Some((5, 0)); look.charts.push(std::rc::Rc::new(own)); });
    let cells = |work: &Work, id: u32| work.book.chart(id).and_then(|(_, chart)| chart.table()).map(|table| work::area_name(table.cells));
    let place = |work: &Work, id: u32| work.book.chart(id).unwrap().1.place.cell;
    let at = |work: &mut Work, name: &str| { let area = area(name); work.place = Place { cursor: At { sheet: 0, column: area.columns.1, row: area.rows.1 }, anchor: Some(At { sheet: 0, column: area.columns.0, row: area.rows.0 }), whole: Whole::No }; };
    let before = format!("{:?}", work.book.sheets().iter().map(|&sheet| &work.book.sheet(sheet).unwrap().look.charts).collect::<Vec<_>>());
    // A row above, one within, a column taken out.
    at(&mut work, "A1:A2");
    work.shift(true, false).unwrap();
    assert_eq!((cells(&work, id).as_deref(), cells(&work, far).as_deref(), place(&work, id), place(&work, far)), (Some("A3:D8"), Some("A3:D8"), Some((5, 2)), Some((2, 3))));
    at(&mut work, "A5:A5");
    work.shift(true, false).unwrap();
    assert_eq!(cells(&work, id).as_deref(), Some("A3:D9"));
    at(&mut work, "C1:C1");
    work.shift(false, true).unwrap();
    assert_eq!((cells(&work, id).as_deref(), work.book.chart(id).unwrap().1.series.len()), (Some("A3:C9"), 2));
    // The table goes elsewhere, and the chart with it; a part of it does not take the chart along.
    let to = |work: &mut Work, from: &str, to: &str| { at(work, from); let clip = work.clip(true).unwrap(); at(work, to); work.paste(&clip, work::What::All).unwrap(); };
    to(&mut work, "A3:C9", "F20");
    assert_eq!((cells(&work, id).as_deref(), cells(&work, far).as_deref()), (Some("F20:H26"), Some("F20:H26")));
    // All its columns are taken out: it goes too.
    at(&mut work, "F1:H1");
    work.shift(false, true).unwrap();
    assert!(work.book.chart(id).is_none() && work.book.chart(far).is_none());
    // All of it back, and again.
    for _ in 0..2 {
        while work.steps().0 > 2 { work.undo().unwrap(); }
        assert_eq!(format!("{:?}", work.book.sheets().iter().map(|&sheet| &work.book.sheet(sheet).unwrap().look.charts).collect::<Vec<_>>()), before);
        while work.redo().is_some() {}
        assert!(work.book.chart(id).is_none());
    }
    while work.undo().is_some() {}
    assert!(work.book.chart(id).is_none(), "it was never made");
}

#[test]
fn numbers_of_a_chart() {
    let mut book = book(SALES);
    let own = chart(Kind::Columns, Stack::Beside, "A1:D6", &book);
    let data = Data::of(&own, &book);
    assert_eq!((data.names.join(" ").as_str(), data.places(), data.lines.len()), ("Jan Feb Mar Apr May", 5, 3));
    assert_eq!((data.lines[2].name.as_str(), &data.lines[2].values[..]), ("East", &[Some(30.0), Some(42.0), Some(55.0), Some(-20.0), Some(61.0)][..]));
    assert_eq!(data.stand(3, Stack::Beside), [Some((0.0, 175.0)), Some((0.0, 110.0)), Some((0.0, -20.0))]);
    assert_eq!(data.stand(3, Stack::Sum), [Some((0.0, 175.0)), Some((175.0, 285.0)), Some((0.0, -20.0))], "below 0 by themselves");
    let shares: f64 = data.stand(3, Stack::Share).iter().flatten().map(|(from, to)| (to - from).abs()).sum();
    assert!((shares - 1.0).abs() < 1e-12);
    // Hidden rows and columns are left out, unless the chart has them.
    book.sheet_mut(0).unwrap().look.hidden.insert(2);
    book.sheet_mut(0).unwrap().look.widths.insert(2, 0);
    let less = Data::of(&own, &book);
    assert_eq!((less.names.join(" "), less.lines.iter().map(|line| line.name.as_str()).collect::<Vec<_>>().join(" ")), ("Jan Mar Apr May".into(), "North East".into()));
    assert_eq!(less.lines[1].colour, data.lines[2].colour, "a series keeps its colour when another is hidden");
    assert_eq!(Data::of(&Chart { hidden: true, ..own.clone() }, &book).lines, data.lines);
    // A hidden column of names still names; so it does when all of its rows are seen.
    book.sheet_mut(0).unwrap().look = Default::default();
    book.sheet_mut(0).unwrap().look.widths.insert(0, 0);
    assert_eq!(Data::of(&own, &book).names, data.names);
    // Points: x from the first column, or 1, 2, 3 where it has no numbers.
    let book = self::book("0 5\n0.5 6\n. 7\n2 .");
    let mut points = Chart { kind: Kind::Points, ..Chart::default() };
    points.show(Table { cells: area("A1:B4"), titled: false, named: true, by_rows: false }).unwrap();
    let data = Data::of(&points, &book);
    assert_eq!((&data.lines[0].across[..], &data.lines[0].values[..]), (&[Some(0.0), Some(0.5), None, Some(2.0)][..], &[Some(5.0), Some(6.0), Some(7.0), None][..]));
    points.show(Table { cells: area("B1:B4"), titled: false, named: false, by_rows: false }).unwrap();
    assert_eq!(Data::of(&points, &book).lines[0].across, [Some(1.0), Some(2.0), Some(3.0), Some(4.0)]);
    // As the cells show them; a series of names is one without numbers.
    let mut book = self::book("a 0.25\nb 0.5");
    for row in 0..2 { book.set_format(At { sheet: 0, column: 1, row }, "0%").unwrap(); }
    let shares = chart(Kind::Pie, Stack::Beside, "A1:B2", &book);
    assert_eq!(Data::of(&shares, &book).text(0.25, false), "25%");
}

#[test]
fn scales() {
    let scale = |least: f64, most: f64, zero: bool, lines: usize| { let scale = Scale::new(least, most, zero, Bounds::default(), lines); (scale.from, scale.to, scale.step) };
    assert_eq!(scale(-20.0, 210.0, true, 7), (-50.0, 250.0, 50.0));
    assert_eq!(scale(3.0, 9.0, false, 6), (0.0, 10.0, 2.0));
    assert_eq!(scale(1000.0, 1010.0, false, 5), (1000.0, 1010.0, 2.0), "far from 0 it does not begin there");
    assert_eq!(scale(1000.0, 1010.0, true, 5), (0.0, 1500.0, 500.0));
    assert_eq!(scale(5.0, 5.0, true, 5), (0.0, 5.0, 1.0));
    assert_eq!(scale(0.0, 0.0, true, 5), (0.0, 1.0, 0.2));
    assert_eq!(scale(f64::INFINITY, f64::NEG_INFINITY, false, 5), (0.0, 1.0, 0.2), "no values at all");
    let given = |from: Option<f64>, to: Option<f64>, step: Option<f64>| Scale::new(-20.0, 210.0, true, Bounds { from, to, step }, 6);
    assert_eq!(given(Some(-30.0), Some(250.0), Some(70.0)), Scale { from: -30.0, to: 250.0, step: 70.0 });
    assert_eq!(given(Some(-30.0), Some(250.0), Some(70.0)).lines().collect::<Vec<_>>(), [0.0, 70.0, 140.0, 210.0], "its lines are at round numbers");
    assert_eq!(given(None, None, Some(0.001)).step, 50.0, "a step of thousands of lines is not taken");
    assert!(given(Some(300.0), None, None).to > 300.0);
    assert!(given(None, Some(-50.0), None).from < -50.0);
    // Any values: they are within, the lines are few, in order and told apart.
    let mut dice = Dice(3);
    let data = Data::of(&chart(Kind::Columns, Stack::Beside, "A1:D6", &book(SALES)), &book(SALES));
    for _ in 0..20_000 {
        let any = |dice: &mut Dice| (dice.of(2_000_001) as f64 - 1e6) * 10f64.powi(dice.of(24) as i32 - 14);
        let (a, b, count, zero) = (any(&mut dice), any(&mut dice), 1 + dice.of(12) as usize, dice.of(2) == 0);
        let (least, most) = (a.min(b), a.max(b));
        let scale = Scale::new(least, most, zero, Bounds::default(), count);
        let slack = (scale.to - scale.from) * 1e-6;
        assert!(scale.from <= least + slack && scale.to >= most - slack && scale.to > scale.from && (!zero || scale.from <= 0.0 && scale.to >= 0.0), "{least} {most} {zero} {count}: {scale:?}");
        let lines: Vec<f64> = scale.lines().collect();
        assert!(!lines.is_empty() && lines.len() <= count + 3 && lines.windows(2).all(|two| two[1] > two[0]), "{least} {most} {count}: {lines:?}");
        let labels = chart::labels(&scale, &data, false, false);
        assert!(labels.windows(2).all(|two| two[0] != two[1]), "{scale:?}: {labels:?}");
    }
    for bad in [(f64::NAN, 1.0), (f64::MIN, f64::MAX), (0.0, f64::MAX), (0.0, f64::MIN_POSITIVE), (-1e-320, 1e-320)] { let scale = Scale::new(bad.0, bad.1, false, Bounds::default(), 5); assert!(scale.lines().count() <= 1001 && scale.from.is_finite() && scale.to.is_finite(), "{bad:?}: {scale:?}"); }
    assert_eq!(chart::labels(&Scale { from: 0.0, to: 0.5, step: 0.1 }, &data, false, false), ["0", "0.1", "0.2", "0.3", "0.4", "0.5"]);
    assert_eq!(chart::labels(&Scale { from: 0.0, to: 1.0, step: 0.5 }, &data, false, true), ["0 %", "50 %", "100 %"]);
}

#[test]
fn bars_of_text() {
    let book = book(SALES);
    let text = |kind: Kind, stack: Stack, cells: &str, width: usize| { let chart = chart(kind, stack, cells, &book); chart::text(&chart, &Data::of(&chart, &book), width) };
    assert_eq!(text(Kind::Columns, Stack::Beside, "A1:B6", 40), ["North", "Jan ██████████████████▎ 120", "Feb ██████████████████████▉ 150", "Mar █████████████▊ 90", "Apr ██████████████████████████▋ 175", "May ████████████████████████████████ 210"]);
    let several = text(Kind::Columns, Stack::Beside, "A1:D6", 40);
    assert_eq!((several[0].as_str(), several[3].as_str()), ("Jan North    █████████████▏ 120", ""));
    assert!(several[14].starts_with("    East   ██ -20"), "{several:?}");
    let pie = text(Kind::Pie, Stack::Beside, "A1:B6", 60);
    assert!(pie[1].ends_with(" 120  16.1 %") && pie[5].ends_with(" 210  28.2 %"), "{pie:?}");
    for width in [1, 5, 20, 33, 78, 200] { for (kind, _) in KINDS { for (stack, _) in STACKS { for cells in ["A1:D6", "B2:B6", "F9:G12"] {
        let lines = text(kind, stack, cells, width.max(20));
        assert!(lines.iter().all(|line| line.chars().count() <= width.max(20)), "{kind:?} {stack:?} {width}: {lines:#?}");
        text(kind, stack, cells, width);
    } } } }
    assert_eq!(text(Kind::Lines, Stack::Beside, "F9:G12", 40), ["The chart's cells have no numbers"]);
}

/// A picture is what the numbers say: a column's height, a part of a pie, where a point is, and what the pointer is told.
#[test]
fn pictures() {
    let (w, h) = (640, 400);
    let book = book(SALES);
    let grounds = |pixels: &[u32]| pixels.iter().filter(|&&pixel| pixel == 0xFF_FF_FF).count();
    let one = chart(Kind::Columns, Stack::Beside, "A1:B6", &book);
    let pixels = painted(&one, &book, w, h, None);
    let ([left, top, right, bottom], count) = seen(&pixels, w, chart::COLOURS[0]).unwrap();
    // The highest column is 210, the lowest 90, all from one line; their area is that of their numbers.
    let high = (bottom - top) as f64;
    let columns: Vec<usize> = (left..right).map(|x| (0..h).filter(|&y| pixels[y * w + x] == chart::COLOURS[0]).count()).collect();
    let tops: Vec<usize> = columns.split(|&count| count == 0).filter(|column| !column.is_empty()).map(|column| *column.iter().max().unwrap()).collect();
    assert_eq!(tops.len(), 5);
    for (&top, number) in tops.iter().zip([120.0, 150.0, 90.0, 175.0, 210.0]) { assert!((top as f64 / high - number / 210.0).abs() < 0.01, "{number}: {top} of {high}"); }
    assert!(count > 1000 && grounds(&pixels) > w * h / 2);
    // One series needs no list of names, several do.
    assert!(seen(&painted(&chart(Kind::Columns, Stack::Beside, "A1:C6", &book), &book, w, h, None), w, chart::COLOURS[0]).unwrap().0[1] < 30);
    // Lying ones are as long as their numbers, the first on top, or lowest in files that have it so.
    for upwards in [false, true] {
        let pixels = painted(&Chart { upwards, ..chart(Kind::Bars, Stack::Beside, "A1:B6", &book) }, &book, w, h, None);
        let rows: Vec<usize> = pixels.chunks(w).map(|row| row.iter().filter(|&&pixel| pixel == chart::COLOURS[0]).count()).collect();
        let mut long: Vec<usize> = rows.split(|&count| count == 0).filter(|bar| !bar.is_empty()).map(|bar| *bar.iter().max().unwrap()).collect();
        if upwards { long.reverse(); }
        for (&long, number) in long.iter().zip([120.0, 150.0, 90.0, 175.0, 210.0]) { assert!((long as f64 / *rows.iter().max().unwrap() as f64 - number / 210.0).abs() < 0.01, "{number}: {long}"); }
    }
    // The parts of a pie have their share of its pixels.
    let pixels = painted(&chart(Kind::Pie, Stack::Beside, "A1:B6", &book), &book, w, h, None);
    let parts: Vec<f64> = (0..5).map(|part| pixels.iter().enumerate().filter(|(at, &pixel)| at % w < w * 2 / 3 && pixel == chart::COLOURS[part]).count() as f64).collect();
    for (part, number) in parts.iter().zip([120.0, 150.0, 90.0, 175.0, 210.0]) { assert!((part / parts.iter().sum::<f64>() - number / 745.0).abs() < 0.01, "{number}: {parts:?}"); }
    // Points: the middle of three is in the middle.
    let three = self::book("0 0\n5 5\n10 10");
    let mut points = Chart { kind: Kind::Points, ..Chart::default() };
    points.show(Table { cells: area("A1:B3"), titled: false, named: true, by_rows: false }).unwrap();
    let pixels = painted(&points, &three, w, h, None);
    let ([left, top, right, bottom], _) = seen(&pixels, w, chart::COLOURS[0]).unwrap();
    assert_eq!(pixels[(top + bottom) / 2 * w + (left + right) / 2], chart::COLOURS[0]);
    // The pointer over a column changes the picture near it alone; beside the marks it changes nothing.
    let plain = painted(&one, &book, w, h, None);
    let x = (0..w).find(|&x| (0..h).filter(|&y| plain[y * w + x] == chart::COLOURS[0]).count() > 100).unwrap() + 8;
    let told = painted(&one, &book, w, h, Some((x, h - 60)));
    assert!(told != plain);
    assert!(painted(&one, &book, w, h, Some((2, 2))) == plain && painted(&one, &book, w, h, Some((9999, 9999))) == plain);
}

fn any_book(dice: &mut Dice) -> Book {
    let mut book = Book::new("Sheet1", PLAIN);
    for _ in 0..dice.of(60) {
        let text = match dice.of(9) { 0 => "Name".into(), 1 => "2026-12-24".into(), 2 => "=1/0".into(), 3 => "-3".into(), 4 => "1e300".into(), 5 => "Название подлиннее".into(), 6 => "0".into(), _ => format!("{}", dice.of(2000) as f64 / 7.0) };
        let _ = book.enter(At { sheet: 0, column: dice.of(8) as u32, row: dice.of(12) as u32 }, &text);
    }
    book.compute();
    book
}
fn any_chart(dice: &mut Dice, book: &Book) -> Chart {
    let some = |dice: &mut Dice| (dice.of(3) == 0).then(|| dice.of(500) as f64 / 4.0 - 40.0);
    let text = |dice: &mut Dice| String::from(["", "", "Sales & <more>", "Продажи", "a \"b\" 'c'"][dice.of(5) as usize]);
    let mut chart = Chart { name: format!("Chart {}", dice.of(9)), kind: KINDS[dice.of(5) as usize].0, stack: STACKS[dice.of(3) as usize].0, title: text(dice), titles: [text(dice), text(dice)], hidden: dice.of(3) == 0, ..Chart::default() };
    let (column, row) = (dice.of(7) as u32, dice.of(10) as u32);
    let cells = Area { sheet: 0, columns: (column, column + dice.of(6) as u32), rows: (row, row + dice.of(12) as u32) };
    let table = if dice.of(2) == 0 { Table::guess(cells, book) } else { Table { cells, titled: dice.of(2) == 0, named: dice.of(2) == 0, by_rows: dice.of(2) == 0 } };
    if chart.show(table).is_err() { chart.show(Table { cells, titled: false, named: false, by_rows: false }).unwrap(); }
    let (from, step) = (some(dice), some(dice).filter(|step| *step > 0.0));
    chart.bounds = Bounds { from, to: some(dice).filter(|to| from.is_none_or(|from| *to > from)), step };
    if chart.kind == Kind::Bars { chart.upwards = dice.of(2) == 0; }
    if dice.of(3) == 0 { for series in &mut chart.series { series.colour = Some(dice.of(1 << 24) as u32); } }
    if dice.of(4) == 0 { chart.series[0].name = Named::Text("Its \"own\" & name".into()); }
    if dice.of(2) == 0 { chart.place.cell = Some((dice.of(12) as u32, dice.of(40) as u32)); }
    chart.place.offset = (dice.of(100) as f64 / 64.0, dice.of(100) as f64 / 64.0);
    chart
}

#[test]
fn any_chart_of_any_size() {
    let mut dice = Dice(17);
    for _ in 0..1500 {
        let book = any_book(&mut dice);
        let chart = any_chart(&mut dice, &book);
        let (w, h) = ([1, 7, 60, 200, 640, 1600][dice.of(6) as usize], [1, 9, 41, 150, 400, 1000][dice.of(6) as usize]);
        let pointer = (dice.of(2) == 0).then(|| (dice.of(w as u64 + 5) as usize, dice.of(h as u64 + 5) as usize));
        painted(&chart, &book, w, h, pointer);
        chart::text(&chart, &Data::of(&chart, &book), dice.of(100) as usize);
    }
}

fn part_of(bytes: &[u8], name: &str) -> Vec<u8> {
    let archive = zip::Archive::open(bytes, zip::Limits::PACKAGE).unwrap();
    let mut out = Vec::new();
    archive.read(&archive.find(name).unwrap_or_else(|| panic!("no {name}")), &mut |piece| { out.extend_from_slice(piece); true }).unwrap();
    out
}
fn charts(book: &Book) -> Vec<std::rc::Rc<Chart>> { book.sheets().iter().flat_map(|&sheet| book.sheet(sheet).unwrap().look.charts.clone()).collect() }
/// The same but for its number and its file's document.
fn same(a: &Chart, b: &Chart) {
    let plain = |chart: &Chart| Chart { id: 0, kept: None, place: Default::default(), ..chart.clone() };
    assert_eq!(plain(a), plain(b));
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3;
    assert!(a.place.cell == b.place.cell && near(a.place.offset, b.place.offset) && near(a.place.size, b.place.size), "{:?} {:?}", a.place, b.place);
}

#[test]
fn charts_of_libreoffice() {
    let bytes = std::fs::read("tests/data/calc/charts.ods").unwrap();
    let opened = ods::read(&bytes, PLAIN).unwrap();
    assert!(opened.left.is_empty(), "{:?}", opened.left);
    let all = charts(&opened.book);
    let table = |cells: &str| Some(Table { cells: area(cells), titled: true, named: true, by_rows: false });
    let is = |at: usize, name: &str, kind: Kind, stack: Stack, cells: &str| { assert_eq!((all[at].name.as_str(), all[at].kind, all[at].stack, all[at].table()), (name, kind, stack, table(cells)), "{:?}", all[at]); };
    assert_eq!(all.len(), 9);
    is(0, "Columns", Kind::Columns, Stack::Beside, "A1:D6");
    is(1, "Stacked", Kind::Columns, Stack::Sum, "A1:D6");
    is(2, "Share", Kind::Columns, Stack::Share, "A1:D6");
    is(3, "Bars", Kind::Bars, Stack::Beside, "A1:D6");
    is(4, "Lines", Kind::Lines, Stack::Beside, "A1:D6");
    is(5, "Pie", Kind::Pie, Stack::Beside, "A1:B6");
    is(6, "Points", Kind::Points, Stack::Beside, "G1:I21");
    is(7, "Areas", Kind::Lines, Stack::Beside, "A1:D6");
    is(8, "Bounds", Kind::Lines, Stack::Beside, "A1:D6");
    assert_eq!((all[0].title.as_str(), &all[0].titles[..], all[4].title.as_str()), ("Sales by month", &["Month".into(), "Thousands".into()][..], "Lines & more"));
    assert_eq!(all[8].bounds, Bounds { from: Some(-50.0), to: Some(250.0), step: Some(50.0) });
    assert!(all[3].upwards && !all[0].upwards, "its bars begin below");
    assert_eq!(all[0].series.iter().map(|series| series.colour).collect::<Vec<_>>(), [Some(0x004586), Some(0xFF420E), Some(0xFFD320)]);
    assert_eq!(all[7].kept.as_ref().unwrap().more, ["areas: they are shown as lines"]);
    assert!(all.iter().all(|chart| chart.kept.is_some() && chart.place.size.0 > 3.0 && chart.place.size.1 > 1.5));
    // Written again their documents are what they were, but for the numbers beside them.
    let again = ods::write(&opened.book, opened.at, None);
    let without = |document: Vec<u8>| { let text = String::from_utf8(document).unwrap(); match (text.find("<table:table "), text.rfind("</table:table>")) { (Some(from), Some(to)) => format!("{}{}", &text[..from], &text[to + 14..]), _ => text } };
    for (at, chart) in all.iter().enumerate() { assert_eq!(without(part_of(&bytes, &format!("{}/content.xml", chart.name))), without(part_of(&again, &format!("Object {}/content.xml", at + 1))), "{}", chart.name); assert_eq!(part_of(&bytes, &format!("{}/styles.xml", chart.name)), part_of(&again, &format!("Object {}/styles.xml", at + 1))); }
    let back = ods::read(&again, PLAIN).unwrap();
    assert!(back.left.is_empty(), "{:?}", back.left);
    for (a, b) in all.iter().zip(charts(&back.book)) { same(a, &b); assert_eq!(a.kept.as_ref().unwrap().addresses, b.kept.as_ref().unwrap().addresses); }
    // Two rows above and another name of the sheet: the documents say the new cells.
    let mut work = Work::new(opened.book);
    work.place = Place { cursor: At { sheet: 0, column: 0, row: 1 }, anchor: Some(At { sheet: 0, column: 0, row: 0 }), whole: Whole::No };
    work.shift(true, false).unwrap();
    work.rename_sheet("What's sold").unwrap();
    let moved = charts(&work.book);
    assert!(moved.iter().all(|chart| chart.kept.is_some()));
    let again = ods::write(&work.book, opened.at, None);
    let text = String::from_utf8(part_of(&again, "Object 1/content.xml")).unwrap();
    assert!(text.contains("chart:values-cell-range-address=\"'What''s sold'.B4:'What''s sold'.B8\"") && !text.contains("Sales."), "{}", &text[text.find("plot-area").unwrap()..][..900]);
    let back = ods::read(&again, PLAIN).unwrap();
    for (a, b) in moved.iter().zip(charts(&back.book)) { same(a, &b); }
    assert_eq!(charts(&back.book)[6].table().unwrap().cells, area("G3:I23"));
    // Changed here, a document of our own takes its place.
    let mut look = work.book.sheet(0).unwrap().look.clone();
    let mut own = (*look.charts[7]).clone();
    own.show(Table { cells: area("A3:C8"), titled: true, named: true, by_rows: false }).unwrap();
    assert!(own.kept.is_none());
    look.charts[7] = std::rc::Rc::new(own);
    work.book.set_look(0, look);
    assert!(String::from_utf8(part_of(&ods::write(&work.book, opened.at, None), "Object 8/content.xml")).unwrap().contains("chart:class=\"chart:line\""));
}

#[test]
fn our_charts_there_and_back() {
    let mut dice = Dice(23);
    for round in 0..300 {
        let mut book = any_book(&mut dice);
        if round % 3 == 0 { book.rename_sheet(0, "It's <mine>").unwrap(); }
        let second = book.add_sheet("Other").unwrap();
        for sheet in [0, second] {
            let mut look = book.sheet(sheet).unwrap().look.clone();
            for _ in 0..dice.of(4) { look.charts.push(std::rc::Rc::new(any_chart(&mut dice, &book))); }
            book.set_look(sheet, look);
        }
        let bytes = ods::write(&book, At { sheet: 0, column: 0, row: 0 }, None);
        let back = ods::read(&bytes, PLAIN).unwrap();
        assert!(back.left.is_empty(), "{:?}", back.left);
        // Those in a cell come by rows, after those in none.
        let order = |book: &Book| { let mut all = charts(book); all.sort_by_key(|chart| (chart.name.clone(), chart.title.clone(), chart.place.cell, (chart.place.offset.0 * 64.0 + 0.5) as u32, (chart.place.offset.1 * 64.0 + 0.5) as u32)); all };
        let (a, b) = (order(&book), order(&back.book));
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(&b) {
            let mut a = (**a).clone();
            // What a file says of the colours are those that were seen; one series with no name and no title needs no list.
            for (index, series) in a.series.iter_mut().enumerate() { series.colour = Some(series.colour.unwrap_or_else(|| chart::colour(index))); }
            a.legend = b.legend;
            assert!(b.legend || a.series.len() == 1);
            same(&a, b);
            assert!(b.kept.as_ref().unwrap().more.is_empty(), "{:?}", b.kept.as_ref().unwrap().more);
        }
        // And from there once more: byte for byte.
        let again = ods::write(&back.book, back.at, None);
        let twice = ods::write(&ods::read(&again, PLAIN).unwrap().book, back.at, None);
        assert!(again == twice);
    }
}

#[test]
fn what_is_not_shown_is_told() {
    let book = book(SALES);
    let framed = ods_charts::Framed { sheet: 0, object: "Object 1".into(), name: "One".into(), place: Default::default() };
    let document = |class: &str, plot: &str, more: &str| format!("<office:document-content><office:automatic-styles><style:style style:name=\"p\" style:family=\"chart\"><style:chart-properties {plot}/></style:style></office:automatic-styles><office:body><office:chart><chart:chart chart:class=\"chart:{class}\"><chart:plot-area chart:style-name=\"p\" table:cell-range-address=\"Sheet1.A1:Sheet1.B6\"><chart:axis chart:dimension=\"x\" chart:name=\"primary-x\"><chart:categories table:cell-range-address=\"Sheet1.A2:Sheet1.A6\"/></chart:axis>{more}</chart:plot-area></chart:chart></office:chart></office:body></office:document-content>");
    let series = "<chart:series chart:values-cell-range-address=\"Sheet1.B2:Sheet1.B6\" chart:label-cell-address=\"Sheet1.B1\"/>";
    let read = |text: &str| ods_charts::read(text.as_bytes(), None, &framed, &book);
    let more = |class: &str, plot: &str, with: &str| { let chart = read(&document(class, plot, with)).unwrap().unwrap(); (chart.kind, chart.kept.as_ref().unwrap().more.join("; ")) };
    assert_eq!(more("bar", "", series), (Kind::Columns, String::new()));
    assert_eq!(more("bar", "chart:vertical=\"true\"", series), (Kind::Bars, String::new()));
    // Without a word on hidden cells they are shown.
    for (says, hidden) in [("", true), ("chart:include-hidden-cells=\"true\"", true), ("chart:include-hidden-cells=\"false\"", false)] { assert_eq!(read(&document("bar", says, series)).unwrap().unwrap().hidden, hidden, "{says}"); }
    assert_eq!(more("bar", "chart:three-dimensional=\"true\"", series), (Kind::Columns, "three dimensions".into()));
    assert_eq!(more("bar", "chart:data-label-number=\"value\"", series), (Kind::Columns, "the values at its marks".into()));
    assert_eq!(more("radar", "", series), (Kind::Lines, "a net: it is shown as lines".into()));
    assert_eq!(more("ring", "", series), (Kind::Pie, "rings: the first is shown as a pie".into()));
    assert_eq!(more("line", "", &format!("<chart:axis chart:dimension=\"y\" chart:name=\"secondary-y\"/>{series}")), (Kind::Lines, "a second scale".into()));
    assert_eq!(more("scatter", "", &series.replace("/>", "><chart:domain table:cell-range-address=\"Sheet1.C2:Sheet1.C6\"/><chart:regression-curve/></chart:series>")), (Kind::Points, "trend lines and error bars".into()));
    assert_eq!(more("bar", "", &series.replace("/>", " chart:class=\"chart:line\"/>")).1, "series of other kinds beside the first");
    let refused = |text: &str| read(text).unwrap().unwrap_err();
    assert_eq!(refused(&document("bubble", "", series)), "charts of kinds calc has not");
    assert_eq!(refused(&document("bar", "", "")), "charts without cells of their own");
    assert_eq!(refused(&document("bar", "", &series.replace("Sheet1.B2:Sheet1.B6", "local-table.B2:local-table.B6"))), "charts with numbers of their own");
    assert_eq!(refused(&document("bar", "", &series.replace("Sheet1.B2:Sheet1.B6", "Sheet1.B2:Sheet1.B3 Sheet1.B5:Sheet1.B6"))), "charts of cells in several places");
    assert_eq!(refused(&document("bar", "", &series.replace("Sheet1.B2", "Gone.B2"))), "charts of cells in several places");
    assert!(read("<office:document-content><office:body><office:text/></office:body></office:document-content>").is_none(), "a text, no chart");
    // A series that is a name only.
    let chart = read(&document("bar", "", "<chart:series chart:values-cell-range-address=\"Sheet1.B2:Sheet1.B6\" loext:label-string=\"&quot;All &amp; sundry&quot;\"/>")).unwrap().unwrap();
    assert_eq!(chart.series, [Series { name: Named::Text("All & sundry".into()), values: area("B2:B6"), across: None, colour: None }]);
}

#[test]
fn damaged_charts_do_no_harm() {
    let bytes = std::fs::read("tests/data/calc/charts.ods").unwrap();
    let book = ods::read(&bytes, PLAIN).unwrap().book;
    let mut dice = Dice(5);
    let mut read = 0;
    for name in ["Columns", "Pie", "Points", "Bounds"] {
        let whole: Vec<u8> = part_of(&bytes, &format!("{name}/content.xml"));
        let framed = ods_charts::Framed { sheet: 0, object: name.into(), name: name.into(), place: Default::default() };
        for round in 0..1000 {
            let mut bytes = whole.clone();
            if round % 2 == 0 { for _ in 0..dice.of(12) { let at = dice.of(bytes.len() as u64) as usize; bytes[at] = b"<>/\"='0:.;["[dice.of(11) as usize]; } } else { let from = dice.of(bytes.len() as u64) as usize; let to = (from + dice.of(400) as usize).min(bytes.len()); bytes.drain(from..to); }
            if let Some(Ok(chart)) = ods_charts::read(&bytes, None, &framed, &book) {
                read += 1;
                painted(&chart, &book, 300, 200, None);
                chart::text(&chart, &Data::of(&chart, &book), 60);
                ods_charts::write(&chart, &book);
            }
        }
    }
    assert!(read > 500, "{read}");
}

// Pictures of a file's charts, to be looked at: LOOK is a directory, BOOK the file.
#[test]
#[ignore]
fn look() {
    let (dir, file) = (std::env::var("LOOK").unwrap(), std::env::var("BOOK").unwrap());
    let opened = ods::read(&std::fs::read(file).unwrap(), PLAIN).unwrap();
    println!("left {:?}", opened.left);
    for chart in charts(&opened.book) {
        let (w, h) = (640, 400);
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        for pixel in painted(&chart, &opened.book, w, h, None) { out.extend_from_slice(&pixel.to_be_bytes()[1..]); }
        std::fs::write(format!("{dir}/{}.ppm", chart.name), out).unwrap();
        println!("# {}: {:?}", chart.name, chart.kept.as_ref().map(|kept| &kept.more));
        for line in chart::text(&chart, &Data::of(&chart, &opened.book), 78) { println!("| {line}"); }
    }
}
