//! Host tests of `calc`'s charts (calc/src/chart.rs, plot.rs, ods_charts.rs, xlsx_charts.rs, 259-APP-0300, 0301): what of a table is shown, how a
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
    // Inside its cell.
    if chart.place.cell.is_some() { chart.place.offset = (chart.place.offset.0 * 0.4, chart.place.offset.1 * 0.13); }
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
        // As a workbook, and from there on.
        let bytes = xlsx::write(&book, At { sheet: 0, column: 0, row: 0 }, Default::default(), None);
        let back = xlsx::read(&bytes, PLAIN).unwrap();
        assert!(back.left.is_empty(), "{:?}", back.left);
        let (a, b) = (charts(&book), charts(&back.book));
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(&b) {
            let mut a = (**a).clone();
            for (index, series) in a.series.iter_mut().enumerate() { series.colour = if a.kind == Kind::Pie { None } else { Some(series.colour.unwrap_or_else(|| chart::colour(index))) }; }
            a.legend = b.legend;
            // What a chart of its kind has no place for.
            if matches!(a.kind, Kind::Points | Kind::Pie) { a.stack = Stack::Beside; }
            if a.kind == Kind::Pie { (a.titles, a.bounds) = Default::default(); }
            assert!(b.legend || a.series.len() == 1);
            same(&a, b);
            let kept = b.kept.as_ref().unwrap();
            assert!(kept.office && kept.every && kept.more.is_empty(), "{:?}", kept.more);
        }
        let again = xlsx::write(&back.book, back.at, Default::default(), None);
        let twice = xlsx::write(&xlsx::read(&again, PLAIN).unwrap().book, back.at, Default::default(), None);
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
    let more = |class: &str, plot: &str, with: &str| { let chart = read(&document(class, plot, with)).unwrap().unwrap().0; (chart.kind, chart.kept.as_ref().unwrap().more.join("; ")) };
    assert_eq!(more("bar", "", series), (Kind::Columns, String::new()));
    assert_eq!(more("bar", "chart:vertical=\"true\"", series), (Kind::Bars, String::new()));
    // Without a word on hidden cells they are shown.
    for (says, hidden) in [("", true), ("chart:include-hidden-cells=\"true\"", true), ("chart:include-hidden-cells=\"false\"", false)] { assert_eq!(read(&document("bar", says, series)).unwrap().unwrap().0.hidden, hidden, "{says}"); }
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
    let chart = read(&document("bar", "", "<chart:series chart:values-cell-range-address=\"Sheet1.B2:Sheet1.B6\" loext:label-string=\"&quot;All &amp; sundry&quot;\"/>")).unwrap().unwrap().0;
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
            if let Some(Ok((chart, _))) = ods_charts::read(&bytes, None, &framed, &book) {
                read += 1;
                painted(&chart, &book, 300, 200, None);
                chart::text(&chart, &Data::of(&chart, &book), 60);
                ods_charts::write(&chart, &book);
            }
        }
    }
    assert!(read > 500, "{read}");
}

/// A chart's document as Excel writes one, its spaces taken out: `plot` within the plot's area, `more` after it.
fn office(plot: &str, more: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><c:date1904 val=\"0\"/><c:chart><c:plotArea><c:layout/>{plot}</c:plotArea><c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart>{more}</c:chartSpace>")
}
/// A series of the second column with its numbers beside it, what it looks like, and what stands after that.
fn one(number: u32, column: &str, look: &str, rest: &str) -> String {
    let values = "<c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>7</c:v></c:pt></c:numCache>";
    format!("<c:ser><c:idx val=\"{number}\"/><c:order val=\"{number}\"/><c:tx><c:strRef><c:f>Sheet1!${column}$1</c:f><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>Old</c:v></c:pt></c:strCache></c:strRef></c:tx>{look}{rest}<c:cat><c:strRef><c:f>Sheet1!$A$2:$A$6</c:f><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>Old</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val><c:numRef><c:f>Sheet1!${column}$2:${column}$6</c:f>{values}</c:numRef></c:val></c:ser>")
}
const AXES: &str = "<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:catAx><c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/><c:max val=\"300\"/><c:min val=\"-50\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:majorGridlines/><c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:t>Thousands</a:t></a:r><a:r><a:t> &amp; more</a:t></a:r></a:p><a:p><a:r><a:t>a month</a:t></a:r></a:p></c:rich></c:tx></c:title><c:crossAx val=\"1\"/><c:majorUnit val=\"50\"/></c:valAx>";

#[test]
fn charts_as_excel_writes_them() {
    let mut book = book(SALES);
    book.name("Norths", Some(area("B2:B6"))).unwrap();
    let framed = ods_charts::Framed { sheet: 0, object: "xl/charts/chart1.xml".into(), name: "Chart 1".into(), place: Default::default() };
    let colours = xlsx_styles::Colours::new();
    let read = |text: &str| xlsx_charts::read(text.as_bytes(), vec![("chartStyle", b"<cs/>".to_vec())], &framed, &book, &colours);
    let axes = "<c:axId val=\"1\"/><c:axId val=\"2\"/>";
    let fill = |colour: &str| format!("<c:spPr><a:solidFill>{colour}</a:solidFill><a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"010203\"/></a:solidFill></a:ln></c:spPr>");
    let bars = |more: &str, rest: &str| office(&format!("<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>{}{}{more}{axes}</c:barChart>{AXES}{rest}", one(1, "C", &fill("<a:schemeClr val=\"accent2\"><a:lumMod val=\"50000\"/></a:schemeClr>"), ""), one(0, "B", &fill("<a:srgbClr val=\"AA5500\"><a:alpha val=\"50000\"/></a:srgbClr>"), "")), "");
    let (chart, lost) = read(&bars("", "")).unwrap().unwrap();
    assert!(lost.is_empty());
    assert_eq!((chart.kind, chart.stack, chart.table(), chart.bounds, chart.titles[1].as_str(), chart.title.as_str(), chart.hidden), (Kind::Columns, Stack::Beside, Some(Table { cells: area("A1:C6"), titled: true, named: true, by_rows: false }), Bounds { from: Some(-50.0), to: Some(300.0), step: Some(50.0) }, "Thousands & more a month", "", false));
    // By its order the second comes first; and a colour of the theme is made darker.
    assert_eq!(chart.series.iter().map(|series| series.colour).collect::<Vec<_>>(), [Some(0xAA5500), Some(0x632523)], "{:x?}", chart.series);
    let kept = chart.kept.as_ref().unwrap();
    assert!(kept.office && kept.every && kept.more.is_empty() && kept.parts.len() == 2 && kept.addresses.len() == 5);
    assert!(!String::from_utf8_lossy(&kept.parts[0].1).contains("Cache") && String::from_utf8_lossy(&kept.parts[0].1).contains("lumMod"), "the numbers its cells had are not kept");
    // As long as its cells are where they were, it is what it was.
    assert_eq!(xlsx_charts::write(&chart, &book, &book).unwrap(), kept.parts);
    let moved = chart.moved(area("A1:D6"), At { sheet: 0, column: 2, row: 9 });
    let parts = xlsx_charts::write(&moved, &book, &book).unwrap();
    let text = String::from_utf8(parts[0].1.clone()).unwrap();
    assert!(parts.len() == 2 && text.contains("<c:f>Sheet1!$C$11:$C$15</c:f>") && text.contains("<c:f>Sheet1!$E$10</c:f>") && text.contains("lumMod") && !text.contains("$B$"), "{text}");
    let more = |text: &str| { let (chart, _) = read(text).unwrap().unwrap(); (chart.kind, chart.kept.map_or(String::from("not kept"), |kept| kept.more.join("; "))) };
    let second = AXES.replace("val=\"1\"/>", "val=\"3\"/>").replace("val=\"2\"/>", "val=\"4\"/>");
    let line = format!("<c:lineChart><c:grouping val=\"standard\"/>{}<c:axId val=\"3\"/><c:axId val=\"4\"/></c:lineChart>{second}", one(2, "D", "", ""));
    assert_eq!(more(&bars("", &line)), (Kind::Columns, "series of other kinds beside the first; a second scale".into()));
    assert_eq!(more(&bars("", &line.replace("<c:delete val=\"0\"/>", "<c:delete val=\"1\"/>"))).1, "series of other kinds beside the first", "an axis nobody sees");
    assert_eq!(more(&bars("<c:dLbls><c:showLegendKey val=\"0\"/><c:showVal val=\"1\"/></c:dLbls>", "<c:dTable><c:showKeys val=\"1\"/></c:dTable>")).1, "the values at its marks; the table under it");
    assert_eq!(more(&bars("<c:dLbls><c:showLegendKey val=\"1\"/><c:showVal val=\"0\"/></c:dLbls>", "")).1, "");
    let kind = |kind: &str, rest: &str| office(&format!("<c:{kind}>{}{axes}</c:{kind}>{AXES}", one(0, "B", "", rest)), "");
    assert_eq!(more(&kind("bar3DChart", "")), (Kind::Columns, "three dimensions".into()));
    assert_eq!(more(&kind("areaChart", "<c:trendline><c:name>x</c:name><c:trendlineType val=\"linear\"/></c:trendline>")), (Kind::Lines, "areas: they are shown as lines; trend lines and error bars".into()));
    assert_eq!(more(&kind("radarChart", "")).0, Kind::Lines);
    assert_eq!(more(&kind("stockChart", "")).0, Kind::Lines);
    assert_eq!(more(&kind("doughnutChart", "<c:dPt><c:idx val=\"0\"/></c:dPt>")), (Kind::Pie, "rings: the first is shown as a pie".into()));
    assert_eq!(more(&kind("lineChart", "<c:dPt><c:idx val=\"0\"/></c:dPt>")), (Kind::Lines, "colours of single marks".into()));
    assert_eq!(more(&kind("barChart", "").replace("minMax", "maxMin")), (Kind::Columns, "a scale the other way round; its places the other way round".into()));
    // A picture in it: it is read, and not kept.
    let (chart, lost) = read(&bars("", "").replace("</c:chartSpace>", "<c:userShapes r:id=\"rId1\"/></c:chartSpace>")).unwrap().unwrap();
    assert!(chart.kept.is_none() && lost == ["pictures and shapes in charts"]);
    // Bars go up, unless the file says the other way round.
    let lying = |way: &str| read(&bars("", "").replacen("val=\"col\"", "val=\"bar\"", 1).replacen("minMax", way, 1)).unwrap().unwrap().0;
    assert!(lying("minMax").upwards && !lying("maxMin").upwards && lying("minMax").kind == Kind::Bars && lying("maxMin").kept.unwrap().more.is_empty());
    // Points: each has its own x in the file, and here they share what is the same.
    let point = |number: u32, x: &str, y: &str, look: &str| format!("<c:ser><c:idx val=\"{number}\"/><c:order val=\"{number}\"/>{look}<c:marker><c:symbol val=\"circle\"/><c:spPr><a:solidFill><a:srgbClr val=\"00FF0{number}\"/></a:solidFill></c:spPr></c:marker>{}<c:yVal><c:numRef><c:f>Sheet1!{y}</c:f></c:numRef></c:yVal></c:ser>", if x.is_empty() { String::new() } else { format!("<c:xVal><c:numRef><c:f>Sheet1!{x}</c:f></c:numRef></c:xVal>") });
    let points = |series: &str| read(&office(&format!("<c:scatterChart><c:scatterStyle val=\"lineMarker\"/>{series}{axes}</c:scatterChart>{}", AXES.replace("catAx", "valAx")), "")).unwrap().unwrap().0;
    let bare = "<c:spPr><a:ln w=\"28575\"><a:noFill/></a:ln></c:spPr>";
    let chart = points(&(point(0, "$B$2:$B$6", "$C$2:$C$6", bare) + &point(1, "$B$2:$B$6", "$D$2:$D$6", bare)));
    assert_eq!((chart.kind, chart.names, chart.series.iter().map(|series| (series.values, series.across, series.colour)).collect::<Vec<_>>()), (Kind::Points, Some(area("B2:B6")), vec![(area("C2:C6"), None, Some(0x00FF00)), (area("D2:D6"), None, Some(0x00FF01))]));
    assert!(chart.kept.as_ref().unwrap().more.is_empty() && chart.kept.as_ref().unwrap().every);
    let chart = points(&(point(0, "", "$C$2:$C$6", "") + &point(1, "$B$2:$B$6", "$D$2:$D$6", bare)));
    assert_eq!((chart.names, chart.series[0].across, chart.series[1].across), (None, None, Some(area("B2:B6"))), "the first has none: its places are counted");
    assert_eq!(chart.kept.as_ref().unwrap().more, ["lines between its points"]);
    // Titles, of a cell too: it stays one as long as the chart's cells do.
    let titled = bars("", "").replace("<c:plotArea>", "<c:title><c:tx><c:strRef><c:f>Sheet1!$A$1</c:f><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>From a cell</c:v></c:pt></c:strCache></c:strRef></c:tx></c:title><c:plotArea>");
    let chart = read(&titled).unwrap().unwrap().0;
    assert_eq!((chart.title.as_str(), &chart.kept.as_ref().unwrap().more[..], chart.kept.as_ref().unwrap().every), ("From a cell", &["a title taken from a cell: it is a text here".into()][..], false));
    assert_eq!(xlsx_charts::write(&chart, &book, &book).unwrap().len(), 2);
    let parts = xlsx_charts::write(&chart.moved(area("A1:D6"), At { sheet: 0, column: 2, row: 9 }), &book, &book).unwrap();
    assert!(parts.len() == 1 && String::from_utf8_lossy(&parts[0].1).contains("<a:t>From a cell</a:t>"), "moved, it is one of ours");
    // Names, and what is none of the book's cells.
    let of = |cells: &str| read(&bars("", "").replace("Sheet1!$B$2:$B$6", cells)).unwrap().map(|(chart, _)| chart.series[0].values);
    for name in ["Norths", "Sheet1!Norths", "[0]!Norths", "'Book 1.xlsx'!Norths", "Sheet1!$B$6:$B$2"] { assert_eq!(of(name), Ok(area("B2:B6")), "{name}"); }
    assert_eq!(of("(Sheet1!$B$2:$B$3,Sheet1!$B$5:$B$6)"), Err("charts of cells in several places"));
    assert_eq!(of("[1]Sheet1!$B$2:$B$6"), Err("charts of cells in other files"));
    assert_eq!(of("Sheet1!#REF!"), Err("charts whose cells are gone"));
    assert_eq!(read(&bars("", "").replace("<c:numRef><c:f>Sheet1!$B$2:$B$6</c:f>", "<c:numLit>").replace("</c:numRef></c:val></c:ser></c:barChart>", "</c:numLit></c:val></c:ser></c:barChart>")).unwrap().map(|_| ()), Err("charts with numbers of their own"));
    assert_eq!(read(&kind("bubbleChart", "")).unwrap().map(|_| ()), Err("charts of kinds calc has not"));
    assert_eq!(read(&office("", "")).unwrap().map(|_| ()), Err("charts of kinds calc has not"));
    assert!(read("<xdr:wsDr/>").is_none());
    // Damaged ones do no harm.
    let (whole, mut dice, mut seen) = (titled + &bars("", &line), Dice(9), 0);
    for round in 0..3000 {
        let mut text = whole.clone().into_bytes();
        if round % 2 == 0 { for _ in 0..dice.of(12) { let at = dice.of(text.len() as u64) as usize; text[at] = b"<>/\"='0:.;["[dice.of(11) as usize]; } } else { let from = dice.of(text.len() as u64) as usize; let to = (from + dice.of(400) as usize).min(text.len()); text.drain(from..to); }
        if let Some(Ok((chart, _))) = xlsx_charts::read(&text, Vec::new(), &framed, &book, &colours) {
            seen += 1;
            painted(&chart, &book, 300, 200, None);
            xlsx_charts::write(&chart, &book, &book);
            xlsx_charts::write(&chart.moved(area("A1:D6"), At { sheet: 0, column: 2, row: 9 }), &book, &book);
        }
    }
    assert!(seen > 500, "{seen}");
}

#[test]
fn where_a_drawing_puts_its_charts() {
    let mut work = Work::new(book(SALES));
    let relation = |id: &str, kind: &str, target: &str| xlsx::Relation { id: id.into(), kind: kind.into(), target: target.into() };
    let relations = [relation("rId1", "chart", "xl/charts/chart1.xml"), relation("rId2", "chartEx", "xl/charts/chartEx1.xml"), relation("rId3", "image", "xl/media/image1.png")];
    let corner = |name: &str, of: [i64; 4]| format!("<xdr:{name}><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:{name}>", of[0], of[1], of[2], of[3]);
    let frame = |id: &str| format!("<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"2\" name=\"Its &amp; name\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"5\" y=\"5\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData><c:chart r:id=\"{id}\"/></a:graphicData></a:graphic></xdr:graphicFrame>");
    let two = |from, to, what: &str| format!("<xdr:twoCellAnchor editAs=\"oneCell\">{}{}{what}<xdr:clientData/></xdr:twoCellAnchor>", corner("from", from), corner("to", to));
    let drawing = [
        two([4, 457_200, 8, 0], [11, 304_800, 22, 76_200], &frame("rId1")),
        format!("<xdr:oneCellAnchor>{}<xdr:ext cx=\"1828800\" cy=\"914400\"/>{}<xdr:clientData/></xdr:oneCellAnchor>", corner("from", [1, 0, 2, 0]), frame("rId1")),
        format!("<xdr:absoluteAnchor><xdr:pos x=\"914400\" y=\"457200\"/><xdr:ext cx=\"1828800\" cy=\"914400\"/>{}<xdr:clientData/></xdr:absoluteAnchor>", frame("rId1")),
        two([0, 0, 0, 0], [1, 0, 1, 0], "<xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"5\" name=\"Picture\"/></xdr:nvPicPr></xdr:pic>"),
        two([0, 0, 0, 0], [1, 0, 1, 0], &format!("<mc:AlternateContent><mc:Choice Requires=\"cx1\">{}</mc:Choice><mc:Fallback><xdr:sp/></mc:Fallback></mc:AlternateContent>", frame("rId2").replace("c:chart", "cx:chart"))),
    ].concat();
    let drawing = format!("<xdr:wsDr>{drawing}</xdr:wsDr>");
    let (all, newer, others) = xlsx_charts::placed(drawing.as_bytes(), &relations, 0, &work.book);
    assert_eq!((all.len(), newer, others), (3, 1, 1));
    assert!(all.iter().all(|one| one.name == "Its & name" && one.object == "xl/charts/chart1.xml"));
    let near = |place: chart::Place, cell, offset: (f64, f64), size: (f64, f64)| { let all = [(place.offset.0, offset.0), (place.offset.1, offset.1), (place.size.0, size.0), (place.size.1, size.1)]; assert!(place.cell == cell && all.iter().all(|(a, b)| (a - b).abs() < 1e-6), "{place:?}"); };
    // Seven columns of 64 dots and fourteen rows of 20.
    near(all[0].place, Some((4, 8)), (0.5, 0.0), (7.0 * 64.0 / 96.0 - 0.5 + 1.0 / 3.0, 14.0 * 20.0 / 96.0 + 1.0 / 12.0));
    near(all[1].place, Some((1, 2)), (0.0, 0.0), (2.0, 1.0));
    near(all[2].place, None, (1.0, 0.5), (2.0, 1.0));
    // A hidden column under it is no part of its width.
    work.relook("a column", |look| { look.widths.insert(5, 0); });
    near(xlsx_charts::placed(drawing.as_bytes(), &relations, 0, &work.book).0[0].place, Some((4, 8)), (0.5, 0.0), (6.0 * 64.0 / 96.0 - 0.5 + 1.0 / 3.0, 14.0 * 20.0 / 96.0 + 1.0 / 12.0));
    // One further from its cell than this is wide or high is written from the cell it is over.
    let look = &work.book.sheet(0).unwrap().look;
    let far = Chart { place: chart::Place { cell: Some((4, 8)), offset: (100.0 / 96.0, 45.0 / 96.0), size: (2.0, 1.0) }, ..Chart::default() };
    let written = xlsx_charts::drawing([&far].into_iter(), look);
    assert!(written.contains(&corner("from", [6, 36 * 9525, 10, 5 * 9525])), "{written}");
    let relations = [relation("rId1", "chart", "xl/charts/chart1.xml")];
    near(xlsx_charts::placed(written.as_bytes(), &relations, 0, &work.book).0[0].place, Some((6, 10)), (36.0 / 96.0, 5.0 / 96.0), (2.0, 1.0));
}

#[test]
fn from_one_kind_of_file_to_another() {
    // LibreOffice's charts as a workbook of ours: what goes with them alone is told, and nothing else is lost.
    let opened = ods::read(&std::fs::read("tests/data/calc/charts.ods").unwrap(), PLAIN).unwrap();
    let bytes = xlsx::write(&opened.book, opened.at, Default::default(), None);
    let back = xlsx::read(&bytes, PLAIN).unwrap();
    assert!(back.left.is_empty(), "{:?}", back.left);
    for (a, b) in charts(&opened.book).iter().zip(charts(&back.book)) {
        assert_eq!((&a.name, a.kind, a.stack, &a.title, &a.titles, a.bounds, a.names, a.hidden, a.upwards), (&b.name, b.kind, b.stack, &b.title, &b.titles, b.bounds, b.names, b.hidden, b.upwards));
        assert_eq!(a.series.iter().map(|series| (&series.name, series.values, series.across)).collect::<Vec<_>>(), b.series.iter().map(|series| (&series.name, series.values, series.across)).collect::<Vec<_>>());
        assert!((a.place.size.0 - b.place.size.0).abs() < 1e-3 && a.place.cell == b.place.cell);
    }
    // And the same, which LibreOffice made a workbook of.
    let theirs = xlsx::read(&std::fs::read("tests/data/calc/charts.xlsx").unwrap(), PLAIN).unwrap();
    assert!(theirs.left.is_empty(), "{:?}", theirs.left);
    let theirs = charts(&theirs.book);
    assert_eq!(theirs.len(), 9);
    for (a, b) in charts(&opened.book).iter().zip(&theirs) {
        assert_eq!((a.kind, a.stack, &a.title, &a.titles, a.bounds, a.names, a.upwards), (b.kind, b.stack, &b.title, &b.titles, b.bounds, b.names, b.upwards), "{}", a.name);
        assert_eq!(a.series.iter().map(|series| (&series.name, series.values, series.across)).collect::<Vec<_>>(), b.series.iter().map(|series| (&series.name, series.values, series.across)).collect::<Vec<_>>(), "{}", a.name);
        assert!((a.place.size.0 - b.place.size.0).abs() < 0.3 && (a.place.size.1 - b.place.size.1).abs() < 0.3, "{:?} {:?}", a.place, b.place);
    }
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
