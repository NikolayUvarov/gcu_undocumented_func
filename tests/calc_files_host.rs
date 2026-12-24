//! Host tests of `calc`'s files (calc/src/ods.rs, number_styles.rs, csv.rs, 259-APP-0291): a file LibreOffice made
//! (tests/data/calc/libreoffice.ods, by LibreOffice 24.2.7 from a workbook of our own), our own files read again, formats and
//! formulas there and back, damaged files, and tables in plain text.
#![allow(dead_code)]
extern crate alloc;
#[path = "../calc/src/book.rs"]
mod book;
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
#[path = "../calc/src/value.rs"]
mod value;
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

use book::{Book, Filter, Test};
use face::{Face, Side};
use format::Format;
use formula::{Area, At, Formula, Way, COLUMNS, ROWS};
use lines::Lines;
use value::{Error, Locale, Value};

const PLAIN: Locale = Locale { comma: false, russian: false };
const COMMA: Locale = Locale { comma: true, russian: true };
fn at(name: &str) -> At { on(0, name) }
fn on(sheet: u32, name: &str) -> At {
    let letters = name.chars().take_while(|c| c.is_ascii_alphabetic()).count();
    let column = name[..letters].bytes().fold(0, |n, b| n * 26 + (b - b'A') as u32 + 1) - 1;
    At { sheet, column, row: name[letters..].parse::<u32>().unwrap() - 1 }
}

fn there_and_back(line: &str) -> String {
    let mut text = String::new();
    number_styles::write(&Format::new(line).unwrap(), "N7", &mut text);
    read_style(&text, "N7").unwrap_or_else(|| panic!("{line}: {text}"))
}
fn read_style(text: &str, name: &str) -> Option<String> {
    let mut styles = number_styles::Styles::default();
    let mut reader = xml::Reader::new(text.as_bytes());
    while let Some(event) = reader.next() {
        match event {
            xml::Event::Start(tag) => assert!(styles.start(&tag), "{text}"),
            xml::Event::End(name) => styles.end(name),
            xml::Event::Text(said) => { let mut out = String::new(); xml::unescape(std::str::from_utf8(said).unwrap(), &mut out); styles.text(&out); }
            xml::Event::Data(_) => {}
        }
    }
    styles.format(name)
}

#[test]
fn formats_go_there_and_back() {
    let formats = ["General", "0", "0.00", "#,##0", "#,##0.00", "0%", "0.00%", "0.00E+00", "##0.0E+0", "$#,##0.00", "#,##0.00 €", "yyyy-mm-dd", "dd.mm.yyyy", "dd.mm.yy hh:mm", "d mmmm yyyy", "dddd, d mmmm", "ddd d mmm yy", "hh:mm", "hh:mm:ss", "h:mm AM/PM", "[h]:mm:ss", "[mm]:ss", "mm:ss.00", "@",
        "#,##0.00;[Red]-#,##0.00", "0.0\" kg\"", "[Blue][>=100]0;[Red][<0]-0;0.0", "0,", "#,##0,,", "0000", "0.##", "0.0?", "# ?0", "0;-0;\"zero\"", "0;-0;\"zero\";\"text \"@", "\"Q\"0", "0;(0)", "\"<&>\"0\" \\\"", "000\"-\"00\"-\"00", "[Green]0.0", "\"no number\"", "0.00;-0.00;"];
    let values = [Value::Number(1234.5678), Value::Number(-0.5), Value::Number(0.0), Value::Number(46380.77), Value::Number(-98765.4321), Value::Number(150.0), Value::Number(0.123456), Value::text("some"), Value::Logical(true)];
    for line in formats {
        let back = there_and_back(line);
        for locale in [PLAIN, COMMA] {
            let (was, is) = (Format::new(line).unwrap(), Format::new(&back).unwrap());
            for value in &values { assert_eq!(was.show(value, locale), is.show(value, locale), "{line} came back as {back}: {value:?}"); }
        }
        // Once more changes nothing.
        assert_eq!(there_and_back(&back), back, "{line}");
    }
    // Those most used come back as they were.
    for line in ["General", "0", "0.00", "#,##0.00", "0%", "yyyy-mm-dd", "dd.mm.yyyy", "[h]:mm:ss", "0.00E+00", "$#,##0.00", "#,##0.00;[Red]-#,##0.00"] { assert_eq!(there_and_back(line), line); }
    assert_eq!(read_style(r#"<number:number-style style:name="N1"><number:fraction number:min-integer-digits="0"/></number:number-style>"#, "N1"), None);
}

#[test]
fn formulas_go_there_and_back() {
    let mut book = Book::new("Main", PLAIN);
    book.add_sheet("My sheet").unwrap();
    book.add_sheet("O'Neil").unwrap();
    let place = at("C5");
    for (typed, file) in [
        ("A1", "[.A1]"), ("$A$1+A$2-$A3", "[.$A$1]+[.A$2]-[.$A3]"), ("SUM(A1:B2,'My sheet'!C3)", "SUM([.A1:.B2];[$'My sheet'.C3])"), ("SUM(B:B)+SUM($2:3)", "SUM([.B:.B])+SUM([.$2:.3])"), ("'O''Neil'!A1:B2", "[$'O''Neil'.A1:.B2]"),
        ("IF(A1=\"a \"\"b\"\"\",TRUE,FALSE)", "IF([.A1]=\"a \"\"b\"\"\";TRUE();FALSE())"), ("IF(A1,,5)", "IF([.A1];;5)"), ("-2^2%", "-2^2%"), ("(1+2.5)*3", "(1+2.5)*3"), ("A1&\" x\"", "[.A1]&\" x\""), ("total*2", "total*2"), ("#REF!+1", "#REF!+1"), ("1/0<>#N/A", "1/0<>#N/A"),
        ("CONCAT(\"a\",1)", "COM.MICROSOFT.CONCAT(\"a\";1)"), ("XLOOKUP(1,A1:A2,B1:B2)", "COM.MICROSOFT.XLOOKUP(1;[.A1:.A2];[.B1:.B2])"), ("TODAY()", "TODAY()"), ("FOO(1)", "FOO(1)"), ("PI()", "PI()"),
    ] {
        let formula = Formula::new(typed, place, &book, PLAIN).unwrap_or_else(|wrong| panic!("{typed}: {wrong:?}"));
        assert_eq!(formula.written(place, &book, Way::File), file);
        let back = Formula::read(file, place, &book, Way::File).unwrap_or_else(|wrong| panic!("{file}: {wrong:?}"));
        assert_eq!(back, formula, "{file}");
        assert_eq!(back.text(place, &book, PLAIN), typed);
    }
    // As others write them.
    for (file, typed) in [("SUM([.A1:.B2])", "SUM(A1:B2)"), ("SUM([Main.A1:Main.B2])", "SUM(Main!A1:B2)"), ("[$Main.$A$1:$Main.$B$2]", "Main!$A$1:$B$2"), ("SUM([.A1:.XFD1])", "SUM(1:1)"), ("SUM([.B1:.B1048576])", "SUM(B:B)"), ("[.#REF!]", "#REF!"), ("SUM([$Main.A#REF!])", "SUM(#REF!)"), ("_xlfn.STDEV.S([.A1:.A2])", "STDEV(A1:A2)"), ("COM.MICROSOFT.CEILING(2.5;1)", "CEILING(2.5,1)")] {
        let formula = Formula::read(file, place, &book, Way::File).unwrap_or_else(|wrong| panic!("{file}: {wrong:?}"));
        assert_eq!(formula.text(place, &book, PLAIN), typed, "{file}");
    }
    for wrong in ["[.A1", "[A1]", "[.]", "[Nowhere.A1]", "SUM([.A1],[.A2])", "[.A1:]", "A1:B2", "[.A]", "[]", "[.A1:.B]", "[$Main.A1:$'My sheet'.B2]", "[.A99999999]"] { assert!(Formula::read(wrong, place, &book, Way::File).is_err(), "{wrong}"); }
}

#[test]
fn a_file_of_libreoffice() {
    let bytes = std::fs::read("tests/data/calc/libreoffice.ods").unwrap();
    assert!(ods::is(&bytes));
    let ods::Opened { mut book, left, at: cursor } = ods::read(&bytes, PLAIN).unwrap();
    assert_eq!(book.sheets().iter().map(|&sheet| book.sheet(sheet).unwrap().name.as_str()).collect::<Vec<_>>(), ["Main", "Other", "Second sheet"]);
    assert_eq!(cursor, at("A1"));
    let typed = |book: &Book, name: &str| book.typed_text(at(name));
    let shown = |book: &Book, name: &str| book.shown(at(name)).0;
    assert_eq!((typed(&book, "A2").as_str(), typed(&book, "B2").as_str(), typed(&book, "D2").as_str(), shown(&book, "D2").as_str()), ("Tea", "2.5", "=B2*C2", "10"));
    assert_eq!((shown(&book, "E2").as_str(), shown(&book, "E3").as_str(), shown(&book, "E4").as_str()), ("2026-12-24", "2026-12-30 18:30:00", "18:30:00"));
    assert_eq!(*book.value(at("A4")), Value::text("  two  spaces\nand a line"));
    assert_eq!(typed(&book, "C4"), "TRUE");
    // The formats: column B has each as it was given to LibreOffice, whose own line for it may be another.
    let (mut other, mut same) = (Vec::new(), 0);
    for row in 9..39 {
        let cell = At { sheet: 0, column: 0, row };
        let given = typed(&book, &format!("B{}", row + 1));
        let given = given.strip_prefix('\'').unwrap_or(&given).to_string();
        let expected = Format::new(&given).unwrap().show(book.value(cell), PLAIN).0;
        if book.shown(cell).0 == expected { same += 1; } else { other.push((given, book.style(cell).format.to_string(), book.shown(cell).0, expected)); }
    }
    assert_eq!((same, other), (30, vec![]));
    // The formulas: column E has each as it was given.
    let mut others = Vec::new();
    for row in 50..85 {
        let (is, given) = (typed(&book, &format!("D{row}")), typed(&book, &format!("E{row}")));
        let given = given.trim_start_matches('\'').to_string();
        if is != given { others.push((is, given)); }
    }
    // A union and an intersection of areas have no place in calc's formulas: their values stay, and it is told.
    assert_eq!(others.iter().map(|(is, given)| (is.as_str(), given.as_str())).collect::<Vec<_>>(), [("=1.5E300*1", "=1.5E+300*1"), ("=STDEV(B2:B3)", "=STDEV.S(B2:B3)"), ("9.75", "=SUM((A1:A2,B2:B3))"), ("7.25", "=B2:B3 B3:B4")]);
    for (row, value) in [(50, Value::text("a1")), (52, Value::Number(7.25)), (54, Value::Number(2.0)), (55, Value::text("Tea,Coffee")), (59, Value::Number(7.0)), (60, Value::Error(Error::Div0)), (61, Value::Error(Error::Ref)), (63, Value::Number(19.75))] { assert_eq!(*book.value(at(&format!("D{row}"))), value, "D{row}"); }
    let look = &book.sheet(0).unwrap().look;
    assert_eq!((look.width(0), look.width(2), look.hidden.iter().copied().collect::<Vec<_>>()), (22, 0, vec![6]));
    assert_eq!(book.named("total"), Ok(Area { sheet: 0, columns: (3, 3), rows: (1, 2) }));
    // Said, not passed over.
    for what in ["notes", "merged cells", "charts, pictures and shapes", "formulas calc cannot read, kept as their values", "values of formulas with functions calc has not"] { assert!(left.iter().any(|(other, _)| *other == what), "{what}: {left:?}"); }
    book.compute();
}

fn sample(locale: Locale) -> Book {
    let mut book = Book::new("Main", locale);
    book.add_sheet("Лист № 2").unwrap();
    for (cell, text) in [("A1", "Item"), ("A2", " lead  and trail "), ("A3", "a\tb\nc"), ("A4", "<&\"'>"), ("B1", "1234.5"), ("B2", "0.1"), ("B3", "-1e-7"), ("B4", "=SUM(B1:B3)"), ("B5", "=B4*2"), ("C1", "2026-12-24"), ("C2", "18:30"), ("C3", "2026-12-24 07:05:09"), ("C4", "49:10:05"), ("D1", "12.5%"), ("D2", "TRUE"), ("D3", "#N/A"), ("D4", "=1/0"), ("D5", "=A1&\"!\""), ("E9", "=NOTHING(1)"), ("H20", "'007"), ("H21", "='Лист № 2'!B2*2"), ("H22", "=SUM(area)"), ("H23", "=1/3")] {
        let text = if locale.comma { match cell { "B1" => "1234,5", "B2" => "0,1", "B3" => "-1e-7", "D1" => "12,5%", _ => text } } else { text };
        book.enter(at(cell), text).unwrap_or_else(|wrong| panic!("{cell} {text}: {wrong:?}"));
    }
    book.enter(on(1, "B2"), "21").unwrap();
    book.set_format(at("B1"), "#,##0.00;[Red]-#,##0.00").unwrap();
    book.set_format(at("F2"), "0.000").unwrap(); // nothing in it
    for (cell, face) in [("A1", Face { bold: true, side: Side::Middle, ..Face::default() }), ("B1", Face { ink: Some(0xC00000), ground: Some(0xFFF2CC), ..Face::default() }), ("B2", Face { slanted: true, side: Side::Left, ..Face::default() }), ("F3", Face { ground: Some(0), side: Side::Right, ..Face::default() })] { look(&mut book, at(cell), face); }
    book.name("area", Some(Area { sheet: 0, columns: (1, 1), rows: (0, 2) })).unwrap();
    let look = book::Look { widths: [(0, 22), (1, 0), (5, 7), (6, 7)].into(), hidden: [2, 11, 12, 13, 30].into(), frozen: (1, 2), ..Default::default() };
    book.set_look(0, look);
    book.refresh(46380.5);
    book.compute();
    book
}

fn look(book: &mut Book, at: At, face: Face) {
    let style = book.cell(at).map_or(0, |cell| cell.style);
    let style = book.with_face(style, face).unwrap();
    let cell = book.cell(at).cloned().unwrap_or(book::Cell { value: Value::Empty, formula: None, style, state: book::State::Done });
    book.put(&[Area::cell(at)], vec![(at, book::Cell { style, ..cell })]);
}

// What is kept of the usual cell is said of every style in a file of ours: more of it may be there.
fn rules_shown(book: &Book, sheet: u32) -> rules::Rules {
    let kind = |kind: &rules::Kind| if let rules::Kind::When(test, paint) = kind { rules::Kind::When(test.clone(), rules::Paint { kept: Default::default(), ..(**paint).clone() }.into()) } else { kind.clone() };
    book.sheet(sheet).unwrap().look.rules.iter().map(|rule| rules::Rule { areas: rule.areas.clone(), kind: kind(&rule.kind) }.into()).collect()
}
fn same_books(a: &Book, b: &Book) {
    let sheets = |book: &Book| book.sheets().iter().map(|&sheet| (book.sheet(sheet).unwrap().name.clone(), book::Look { columns: Lines::NONE, rows: Lines::NONE, rules: rules_shown(book, sheet), ..book.sheet(sheet).unwrap().look.clone() }, book.sheet(sheet).unwrap().used())).collect::<Vec<_>>();
    // Their styles may have other numbers.
    let lines = |book: &Book| book.sheets().iter().map(|&sheet| { let look = &book.sheet(sheet).unwrap().look; [&look.columns, &look.rows].map(|lines| lines.runs().iter().map(|&(first, last, style)| { let style = &book.styles()[style as usize]; (first, last, style.format.to_string(), style.face.clone()) }).collect::<Vec<_>>()) }).collect::<Vec<_>>();
    assert_eq!(lines(a), lines(b));
    assert_eq!(sheets(a), sheets(b));
    assert_eq!((a.face(0), &a.usual), (b.face(0), &b.usual));
    for (&one, &other) in a.sheets().iter().zip(b.sheets()) {
        for (cell, held) in a.held(book::all_of(one)) {
            let place = At { sheet: other, ..cell };
            assert_eq!((a.typed_text(cell), &held.value, &*a.style(cell).format, &a.style(cell).face), (b.typed_text(place), b.value(place), &*b.style(place).format, &b.style(place).face), "{cell:?}");
        }
        assert_eq!(a.held(book::all_of(one)).len(), b.held(book::all_of(other)).len());
    }
    assert_eq!(a.names().map(|(name, area)| (name.to_string(), area)).collect::<Vec<_>>(), b.names().map(|(name, area)| (name.to_string(), area)).collect::<Vec<_>>());
}

#[test]
fn our_file_is_read_as_the_same_book() {
    for locale in [PLAIN, COMMA] {
        let book = sample(locale);
        let bytes = ods::write(&book, on(1, "C7"), Some(((2026, 12, 24), 47_000)));
        if let Ok(directory) = std::env::var("MIND_WRITE") { std::fs::write(format!("{directory}/ours-{}.ods", locale.russian), &bytes).unwrap(); }
        // The kind of the file is where a reader of its first bytes looks for it.
        assert_eq!(&bytes[30..38], b"mimetype");
        assert_eq!(&bytes[38..38 + ods::KIND.len()], ods::KIND.as_bytes());
        let opened = ods::read(&bytes, locale).unwrap();
        assert_eq!(opened.left, [("values of formulas with functions calc has not", 1)]);
        assert_eq!(opened.at, on(1, "C7"));
        same_books(&book, &opened.book);
        // Written and read again, it is the same file but for its styles' numbers, which are given as they are met.
        let again = ods::write(&opened.book, opened.at, Some(((2026, 12, 24), 47_000)));
        let third = ods::read(&again, locale).unwrap();
        assert!(ods::write(&third.book, third.at, Some(((2026, 12, 24), 47_000))) == again);
    }
    let empty = Book::new("One", PLAIN);
    same_books(&empty, &ods::read(&ods::write(&empty, at("A1"), None), PLAIN).unwrap().book);
}

/// Whole columns and rows with looks (259-APP-0294), any of them, in a file of ours and back; and what is noted of a file
/// whose empty places have too many looks of their own.
#[test]
fn looks_of_lines_there_and_back() {
    let mut state = 5u64;
    let mut dice = |sides: u64| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; (state % sides) as u32 };
    let mut rows_to_the_end = 0;
    for round in 0..300 {
        let mut book = Book::new("One", PLAIN);
        book.add_sheet("Two").unwrap();
        let faces = [Face { bold: true, ..Face::default() }, Face { ground: Some(0xFFFF00), ..Face::default() }, Face { ink: Some(0xC00000), side: Side::Right, ..Face::default() }];
        let mut styles: Vec<u16> = faces.into_iter().map(|face| book.with_face(0, face).unwrap()).collect();
        styles.push(book.with_format(styles[1], "0.00").unwrap());
        styles.push(0);
        for sheet in [0, 1] {
            let mut look = book::Look::default();
            for _ in 0..dice(4) { let first = [dice(12), dice(12), COLUMNS - 1 - dice(3)][dice(3) as usize]; look.columns.set((first, [first + dice(3), COLUMNS - 1][(dice(6) == 0) as usize].min(COLUMNS - 1)), Some(styles[dice(4) as usize])); }
            for _ in 0..dice(4) { let first = [dice(20), dice(20), 5000, ROWS - 1 - dice(3)][dice(4) as usize]; let style = styles[dice(5) as usize]; if style == 0 && look.columns.is_empty() { continue; } look.rows.set((first, [first + dice(3), ROWS - 1][(dice(6) == 0) as usize].min(ROWS - 1)), Some(style)); }
            if dice(3) == 0 { look.widths.insert(dice(14), 1 + dice(30) as u16); look.hidden.insert(dice(24)); }
            rows_to_the_end += look.rows.used() / ROWS;
            // Where rows begin to be others, found without a look at each.
            let filtered: Vec<u32> = (0..40).filter(|_| dice(4) == 0).collect();
            let look_too = book::Look { hidden: (0..40).filter(|_| dice(3) == 0).collect(), filtered: book::Rows::of(filtered.into_iter()), ..look.clone() };
            let how = |row: u32| (look_too.filtered.has(row), look_too.filtered.has(row) || look_too.hidden.contains(&row), look_too.rows.at(row));
            for row in 0..50 { assert!((row + 1..60).find(|&other| how(other) != how(row)).map_or(look_too.alike(row) >= 60, |other| look_too.alike(row) == other), "{row} {look_too:?}"); }
            book.set_look(sheet, look);
            for _ in 0..dice(12) {
                let at = At { sheet, column: dice(14), row: dice(24) };
                if dice(3) > 0 { book.enter(at, ["7", "word", "=1+1"][dice(3) as usize]).unwrap(); }
                book.set_style(at, styles[dice(5) as usize]);
            }
        }
        book.compute();
        let bytes = ods::write(&book, at("A1"), None);
        let opened = ods::read(&bytes, PLAIN).unwrap();
        assert!(opened.left.is_empty(), "{round}: {:?}", opened.left);
        // A row that looks as usual may come back as cells that do: each place is what it was.
        for sheet in [0, 1] { for column in (0..18).chain(COLUMNS - 5..COLUMNS) { for row in (0..28).chain(4998..5006).chain(ROWS - 5..ROWS) {
            let at = At { sheet, column, row };
            let (was, is) = (book.style(at), opened.book.style(at));
            assert_eq!((&*was.format, &was.face, book.typed_text(at)), (&*is.format, &is.face, opened.book.typed_text(at)), "{round}: {at:?}");
        } } }
        assert!(opened.book.cells() < book.cells() + 14 * 24 * 2, "{round}: {} of {}", opened.book.cells(), book.cells());
        assert!(ods::write(&opened.book, at("A1"), None).len() < 2 * bytes.len());
    }
    assert!(rows_to_the_end > 10);

    // Coloured places without anything in them, as others write them: a few are cells, those to the end a row's look, and
    // that too many are left out is said. Each: how many before them, how many, in how many rows, the cells and rows.
    let sheet = |before: u32, columns: u32, rows: u32| {
        let first = if before > 0 { format!("<table:table-cell table:number-columns-repeated=\"{before}\"/>") } else { String::new() };
        let cells = format!("{first}<table:table-cell table:style-name=\"ce1\" table:number-columns-repeated=\"{columns}\"/>");
        let style = "<office:automatic-styles><style:style style:name=\"ce1\" style:family=\"table-cell\" style:parent-style-name=\"Default\"><style:table-cell-properties fo:background-color=\"#ffff00\"/></style:style></office:automatic-styles>";
        archive(&format!("<office:document-content>{style}<office:body><office:spreadsheet><table:table table:name=\"One\"><table:table-row table:number-rows-repeated=\"{rows}\">{cells}</table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"))
    };
    for (before, columns, rows, cells, lined) in [(1, 30, 300, 9000, 0), (1, 30, 400, 0, 0), (1, COLUMNS - 1, 100, 100, 100), (1, COLUMNS - 1, 9000, 9000, 9000), (1, COLUMNS - 1, 20_000, 0, 0), (0, COLUMNS, ROWS, 0, ROWS), (5000, 2, 20_000, 0, 0)] {
        let opened = ods::read(&sheet(before, columns, rows), PLAIN).unwrap();
        assert_eq!((opened.book.cells(), opened.book.sheet(0).unwrap().look.rows.used()), (cells, lined), "{before} {columns} {rows}");
        assert_eq!(opened.left, if cells == 0 && lined == 0 { vec![("looks of many empty cells", 1)] } else { vec![] }, "{before} {columns} {rows}");
        let ground = |at: At| opened.book.style(at).face.ground;
        if lined > 0 || cells > 0 { assert_eq!((ground(at("AC2")), ground(At { sheet: 0, column: 0, row: 1 })), (Some(0xFFFF00), (before == 0).then_some(0xFFFF00))); }
    }
}

/// Cells that look in many ways (259-APP-0293), made in LibreOffice: what is shown of them, what is kept, what is told.
#[test]
fn looks_of_libreoffice() {
    let ods::Opened { book, left, at: cursor } = ods::read(&std::fs::read("tests/data/calc/looks.ods").unwrap(), PLAIN).unwrap();
    for (cell, look) in [
        ("A1", "bold"), ("A2", "italic"), ("A3", "right"), ("A4", "in the middle"), ("A5", "left"), ("B1", "red"), ("B2", "on light yellow"), ("B3", "white on blue"), ("B4", ""), ("C1", ""), ("D1", "bold, black"), ("D2", "bold"), ("D4", "on green"), ("D5", ""),
        ("F2", "on light blue"), ("A8", "on light green"),
    ] { assert_eq!(book.style(at(cell)).face.in_words(), look, "{cell}"); }
    assert_eq!((book.shown(at("D2")).0.as_str(), book.face(0)), ("1234.50", &Face::default()));
    let lines = |cell: &str| cell_styles::borders(&book.style(at(cell)).face, &book.usual);
    assert_eq!([lines("B3"), lines("B4"), lines("B5")], [(false, false), (true, true), (true, false)]);
    assert_eq!(cell_styles::kept_in_words(book.styles().iter().map(|style| &style.face)), ["fonts and sizes of letters", "lines above, below and across cells", "lines under, over and through texts", "texts over several lines of a cell", "turned texts", "texts high or in the middle of a row"]);
    assert!(left.is_empty() && !book.sheet(0).unwrap().look.rules.is_empty(), "{left:?}");
    // Written, it has all of it still.
    let bytes = ods::write(&book, cursor, None);
    if let Ok(directory) = std::env::var("MIND_WRITE") { std::fs::write(format!("{directory}/looks.ods"), &bytes).unwrap(); }
    let again = ods::read(&bytes, PLAIN).unwrap();
    assert!(again.left.is_empty(), "{:?}", again.left);
    same_books(&book, &again.book);

    // Usual cells that are bold, blue and of another font: others are what they are by their difference from these.
    let ods::Opened { mut book, left, .. } = ods::read(&std::fs::read("tests/data/calc/usual.ods").unwrap(), PLAIN).unwrap();
    assert!(left.is_empty(), "{left:?}");
    for (cell, look) in [("A1", "bold, blue"), ("A2", "blue"), ("A3", "bold, bright red"), ("A4", "bold"), ("C9", "bold, blue")] { assert_eq!(book.style(at(cell)).face.in_words(), look, "{cell}"); }
    assert!(book.usual.iter().any(|(_, value)| value.contains("DejaVu Serif")) && book.style(at("A2")).face.kept.is_empty() && book.style(at("A3")).face.kept.len() == 1);
    look(&mut book, at("B1"), Face { ground: Some(0xFFFF00), ink: None, bold: false, ..Face::default() });
    book.enter(at("B1"), "3").unwrap();
    let bytes = ods::write(&book, cursor, None);
    if let Ok(directory) = std::env::var("MIND_WRITE") { std::fs::write(format!("{directory}/usual.ods"), &bytes).unwrap(); }
    same_books(&book, &ods::read(&bytes, PLAIN).unwrap().book);
}

/// What a style says, from the style itself or those it is made from.
#[test]
fn looks_by_their_attributes() {
    let read = |styles: &str| {
        let content = format!("<office:automatic-styles><style:font-face style:name=\"F1\" svg:font-family=\"&apos;Some Serif&apos;\" style:font-pitch=\"variable\"/>{styles}</office:automatic-styles><table:table table:name=\"a\"><table:table-row><table:table-cell table:style-name=\"x\" office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table>");
        let opened = ods::read(&archive(&content), PLAIN).unwrap();
        (opened.book.style(at("A1")).face.clone(), opened.left)
    };
    let style = |name: &str, parent: &str, inside: &str| format!("<style:style style:name=\"{name}\" style:family=\"table-cell\" style:parent-style-name=\"{parent}\">{inside}</style:style>");
    let one = |inside: &str| read(&style("x", "", inside)).0;
    for (inside, words) in [
        ("<style:text-properties fo:font-weight=\"600\" fo:font-style=\"oblique\"/>", "bold, italic"), ("<style:text-properties fo:font-weight=\"500\" fo:font-style=\"normal\"/>", ""), ("<style:text-properties fo:color=\"#C00000\" fo:background-color=\"#ffff00\"/>", "red"),
        ("<style:table-cell-properties fo:background-color=\"#12zz00\"/>", ""), ("<style:table-cell-properties fo:background-color=\"transparent\"/>", ""), ("<style:table-cell-properties fo:background-color=\"#123456\"/>", "on #123456"), ("<style:text-properties fo:color=\"#ф0000\"/>", ""),
        ("<style:paragraph-properties fo:text-align=\"right\"/>", "right"), ("<style:table-cell-properties style:text-align-source=\"value-type\"/><style:paragraph-properties fo:text-align=\"right\"/>", ""), ("<style:paragraph-properties fo:text-align=\"justify\"/>", ""),
        ("<style:text-properties fo:color=\"#c00000\" style:use-window-font-color=\"true\"/>", ""),
    ] { assert_eq!(one(inside).in_words(), words, "{inside}"); }
    // From the style it is made from, unless it says another thing, also by a word for all sides at once.
    let parent = style("p", "Default", "<style:table-cell-properties fo:border-left=\"1pt solid #000000\" fo:background-color=\"#ffff00\" fo:wrap-option=\"wrap\"/><style:text-properties style:font-name=\"F1\" fo:color=\"#ff0000\" fo:font-weight=\"bold\"/>");
    let of = |inside: &str| read(&(parent.clone() + &style("x", "p", inside))).0;
    let kept = |face: &Face| face.kept.iter().map(|(_, value)| value.to_string()).collect::<Vec<_>>();
    assert_eq!((of("").in_words().as_str(), kept(&of(""))), ("bold, bright red on yellow", vec!["1pt solid #000000".into(), "wrap".into(), "'Some Serif'".into(), "variable".into()]));
    let other = of("<style:table-cell-properties fo:border=\"none\" fo:wrap-option=\"no-wrap\"/><style:text-properties style:use-window-font-color=\"true\" fo:font-weight=\"normal\"/>");
    assert_eq!((other.in_words().as_str(), kept(&other)), ("on yellow", vec!["'Some Serif'".into(), "variable".into()]));
    // Styles made from one another in a circle, or from none there is; a value too long for what it is.
    assert_eq!(read(&(style("x", "y", "<style:text-properties fo:font-weight=\"bold\"/>") + &style("y", "x", ""))).0.in_words(), "bold");
    assert_eq!(read(&style("x", "nowhere", "")).0, Face::default());
    assert_eq!(one(&format!("<style:table-cell-properties fo:border=\"{}\"/>", "1".repeat(300))), Face::default());
}

// --- Formats by conditions (259-APP-0296) ---

use rules::{Axis, Bar, Dresser, Has, Kind, Known, Mark, Paint, Rule, Span};
use std::rc::Rc;

/// Every kind of rule LibreOffice has: read from its file, seen as it shows them, and there again in ours.
#[test]
fn conditions_of_libreoffice() {
    let opened = ods::read(&std::fs::read("tests/data/calc/rules.ods").unwrap(), PLAIN).unwrap();
    assert!(opened.left.is_empty(), "{:?}", opened.left);
    let mut book = opened.book;
    book.refresh(46380.5);
    book.compute();
    let bytes = ods::write(&book, opened.at, None);
    if let Ok(directory) = std::env::var("MIND_WRITE") { std::fs::write(format!("{directory}/rules.ods"), &bytes).unwrap(); }
    let again = ods::read(&bytes, PLAIN).unwrap();
    assert!(again.left.is_empty(), "{:?}", again.left);
    let mut again = again.book;
    again.refresh(46380.5);
    again.compute();
    same_books(&book, &again);
    for (one, other) in book.sheet(0).unwrap().look.rules.iter().zip(&again.sheet(0).unwrap().look.rules) { if let (Kind::When(_, one), Kind::When(_, other)) = (&one.kind, &other.kind) { assert!(one.kept.iter().all(|kept| other.kept.contains(kept)), "{one:?} {other:?}"); } }
    for book in [&book, &again] {
        let rules = &book.sheet(0).unwrap().look.rules;
        assert_eq!((rules.len(), rules.iter().filter(|rule| matches!(&rule.kind, Kind::When(..))).count()), (41, 36));
        assert_eq!(rules[0].areas, [Area { sheet: 0, columns: (0, 0), rows: (0, 9) }, Area { sheet: 0, columns: (4, 4), rows: (0, 9) }]);
        assert_eq!(rules[40].areas, [Area { sheet: 0, columns: (10, 10), rows: (0, ROWS - 1) }]);
        let mut known = Known::default();
        let mut dresser = Dresser::new(book, book::all_of(0), 1, &mut known);
        let mut column = |column: u32| (0..10).map(|row| {
            let dress = dresser.at(At { sheet: 0, column, row });
            let mut words = dress.paint.map_or(String::new(), |paint| paint.over(&Face::default()).in_words());
            if let Some(ground) = dress.ground { words += &format!("{ground:06x}"); }
            if let Some((from, to, _)) = dress.bar { words += &format!("{:.0}-{:.0}", from * 100.0, to * 100.0); }
            if let Some((sign, _)) = dress.sign { words.push(sign); }
            words + if dress.alone { " alone" } else { "" }
        }).collect::<Vec<_>>().join("; ");
        let (yellow, green) = ("black on yellow", "black on light green");
        assert_eq!(column(0), format!("italic, black; {yellow}; {yellow}; {yellow}; italic, black; bold, red; bold, red; bold, red; bold, red; italic, black"));
        assert_eq!(column(1), format!("{yellow}; {green}; {yellow}; italic, black; {green}; {green}; bold, red; italic, black; bold, red; {green}"));
        assert_eq!(column(2), [yellow; 10].join("; "));
        assert_eq!(column(3), [green; 10].join("; "));
        assert_eq!(column(5), "f8696b; f98971; fbaa77; fdca7d; ffeb84; d8df81; b1d47f; 8ac97d; 63be7b; ffeb84");
        assert_eq!(column(6), "ffffff; f0f8f2; d6eedc; bce3c6; a3d8b1; 89cd9b; 6fc385; 63be7b; 63be7b; a3d8b1");
        assert_eq!(column(7), "0-10; 0-20; 0-30; 0-40; 0-50; 0-60; 0-70; 0-80; 0-90; 0-50");
        assert_eq!(column(8), "▼; ▼; ▼; ►; ►; ►; ▲; ▲; ▲; ►");
        assert_eq!(column(9), "▼ alone; ► alone; ► alone; ► alone; ► alone; ► alone; ► alone; ▲ alone; ▲ alone; ► alone");
        assert_eq!(column(10), [""; 10].join("; "));
    }
}

struct Lot(u64);
impl Lot {
    fn next(&mut self, below: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as usize % below }
    fn of<T: Clone>(&mut self, from: &[T]) -> T { from[self.next(from.len())].clone() }
}
fn any_rule(lot: &mut Lot, sheet: u32, book: &Book) -> Rule {
    use formula::Operator as O;
    let mut areas = Vec::new();
    for _ in 0..1 + lot.next(3) { let (column, row) = (lot.next(6) as u32, lot.next(9) as u32); areas.push(Area { sheet, columns: (column, column + lot.next(4) as u32), rows: (row, if lot.next(6) == 0 { ROWS - 1 } else { row + lot.next(9) as u32 }) }); }
    let areas = rules::apart(areas);
    let first = Rule { areas: areas.clone(), kind: Kind::Scale(Vec::new()) }.first();
    let formula = |lot: &mut Lot| { let text = lot.of(&["5", "-2.5", "\"a \"\"b\"\", (c)\"", "\"\"", "[.$H$1]", "[.A1]", "[.$A1]+[.A$2]", "TRUE()", "SUM([.$A$1:.$F$14];2)", "[$'Лист, (№ 2)'.B2]", "MOD([.A1];2)=1"]); Rc::new(Formula::read(text, first, book, Way::File).unwrap()) };
    let mark = |lot: &mut Lot| { let number = lot.next(200) as f64 / 2.0; match lot.next(8) { 0 => Mark::Least, 1 => Mark::Most, 2 => Mark::LeastOr0, 3 => Mark::MostOr0, 4 => Mark::Number(number - 50.0), 5 => Mark::Percent(number), 6 => Mark::Percentile(number), _ => Mark::Formula(formula(lot)) } };
    let kind = match lot.next(6) {
        0 => { let count = 2 + lot.next(2); Kind::Scale((0..count).map(|_| (mark(lot), lot.next(1 << 24) as u32)).collect()) }
        1 => Kind::Bar(Bar { from: mark(lot), to: mark(lot), ink: lot.next(1 << 24) as u32, below: lot.next(1 << 24) as u32, shortest: lot.next(50) as f64 / 100.0, longest: (50 + lot.next(50)) as f64 / 100.0, axis: lot.of(&[Axis::Zero, Axis::Middle, Axis::None]), alone: lot.next(2) == 0, kept: if lot.next(2) == 0 { vec![("gradient", "false".into())] } else { vec![] } }),
        2 => { let (set, count) = lot.of(&[("3Arrows", 3), ("4TrafficLights", 4), ("5Quarters", 5)]); Kind::Signs { set: set.into(), marks: (0..count).map(|_| mark(lot)).collect(), alone: lot.next(2) == 0 } }
        _ => {
            let test = match lot.next(8) {
                0 | 1 => rules::Test::Compare(lot.of(&[O::Same, O::Other, O::Less, O::LessOrSame, O::More, O::MoreOrSame]), formula(lot)),
                2 => rules::Test::Between(lot.next(2) == 0, formula(lot), formula(lot)), 3 => rules::Test::Formula(formula(lot)), 4 => rules::Test::Text(lot.of(&[Has::Within, Has::Not, Has::Begins, Has::Ends]), formula(lot)),
                5 => rules::Test::Among { largest: lot.next(2) == 0, share: lot.next(2) == 0, count: formula(lot) },
                6 => match lot.next(3) { 0 => rules::Test::Repeated(lot.next(2) == 0), 1 => rules::Test::Average { above: lot.next(2) == 0, same: lot.next(2) == 0 }, _ => rules::Test::Error(lot.next(2) == 0) },
                _ => rules::Test::Day(lot.of(&[Span::Yesterday, Span::Today, Span::Tomorrow, Span::Last7, Span::LastWeek, Span::ThisWeek, Span::NextWeek, Span::LastMonth, Span::ThisMonth, Span::NextMonth, Span::LastYear, Span::ThisYear, Span::NextYear])),
            };
            Kind::When(test, Rc::new(Paint {
                name: lot.of(&["Condition 1", "Condition 2", "Моё \"<&>\"", "a_b"]).into(), bold: lot.of(&[None, Some(true), Some(false)]), slanted: lot.of(&[None, Some(true), Some(false)]), side: lot.of(&[None, None, Some(Side::Left), Some(Side::Middle), Some(Side::Usual)]),
                ink: lot.of(&[None, Some(Some(0x123456)), Some(None)]), ground: lot.of(&[None, Some(Some(0xFFFF00)), Some(None)]), format: lot.of(&[None, None, Some("0.00".into()), Some("yyyy-mm-dd".into()), Some("#,##0.0;[Red]-0".into())]), kept: Default::default(),
            }))
        }
    };
    Rule { areas, kind }
}

/// Any rules at all in a file of ours and back.
#[test]
fn conditions_there_and_back() {
    let mut lot = Lot(0x9E3779B97F4A7C15);
    let rules = |book: &Book| book.sheets().iter().map(|&sheet| book.sheet(sheet).unwrap().look.rules.iter().map(|rule| {
        // Two looks under one name get names of their own.
        let kind = if let Kind::When(test, paint) = &rule.kind { Kind::When(test.clone(), Rc::new(Paint { name: "".into(), ..(**paint).clone() })) } else { rule.kind.clone() };
        (rule.areas.clone(), kind)
    }).collect::<Vec<_>>()).collect::<Vec<_>>();
    for round in 0..300 {
        let mut book = Book::new("Main", if round % 2 == 0 { PLAIN } else { COMMA });
        book.add_sheet("Лист, (№ 2)").unwrap();
        book.enter(at("A1"), "3").unwrap();
        for sheet in 0..2 { let all = (0..lot.next(7)).map(|_| Rc::new(any_rule(&mut lot, sheet, &book))).collect(); book.set_look(sheet, book::Look { rules: all, ..Default::default() }); }
        let opened = ods::read(&ods::write(&book, at("A1"), None), book.locale).unwrap();
        assert!(opened.left.is_empty(), "{:?}", opened.left);
        assert_eq!(rules(&book), rules(&opened.book), "round {round}");
        // Their names stay from then on.
        let third = ods::read(&ods::write(&opened.book, at("A1"), None), book.locale).unwrap();
        for sheet in 0..2 { assert_eq!(opened.book.sheet(sheet).unwrap().look.rules, third.book.sheet(sheet).unwrap().look.rules); }
    }
}

/// Conditions of a file that has only ODF's own, and those that cannot be read.
#[test]
fn conditions_by_their_words() {
    let read = |maps: &str, more: &str| {
        let content = format!("<office:automatic-styles><style:style style:name=\"x\" style:family=\"table-cell\">{maps}</style:style><style:style style:name=\"red_5f_one\" style:display-name=\"red_one\" style:family=\"table-cell\"><style:text-properties fo:color=\"#c00000\"/></style:style></office:automatic-styles><table:table table:name=\"a\"><table:table-row table:number-rows-repeated=\"3\"><table:table-cell table:style-name=\"x\" office:value-type=\"float\" office:value=\"7\"/><table:table-cell/><table:table-cell table:style-name=\"x\"/></table:table-row>{more}</table:table><table:table table:name=\"b\"/>");
        let opened = ods::read(&archive(&content), PLAIN).unwrap();
        let rules: Vec<(Vec<Area>, rules::Test, Face)> = opened.book.sheet(0).unwrap().look.rules.iter().map(|rule| match &rule.kind { Kind::When(test, paint) => (rule.areas.clone(), test.clone(), paint.over(&Face::default())), other => panic!("{other:?}") }).collect();
        (rules, opened.left)
    };
    let map = |condition: &str, base: &str| format!("<style:map style:condition=\"{condition}\" style:apply-style-name=\"red_5f_one\"{base}/>");
    let book = Book::new("a", PLAIN);
    let f = |text: &str| Rc::new(Formula::read(text, at("A1"), &book, Way::File).unwrap());
    let places = vec![Area { sheet: 0, columns: (0, 0), rows: (0, 2) }, Area { sheet: 0, columns: (2, 2), rows: (0, 2) }];
    for (words, test) in [
        ("cell-content()&gt;5", rules::Test::Compare(formula::Operator::More, f("5"))), ("cell-content() != [.B1]", rules::Test::Compare(formula::Operator::Other, f("[.B1]"))), ("cell-content-is-between(1,[.B1])", rules::Test::Between(true, f("1"), f("[.B1]"))),
        ("cell-content-is-not-between(1;2,3)", rules::Test::Between(false, f("1"), f("3"))), ("is-true-formula(MOD([.A1];2)=1)", rules::Test::Formula(f("MOD([.A1];2)=1"))),
    ] {
        let (rules, left) = read(&map(words, " style:base-cell-address=\"a.A1\""), "");
        if words.contains("1;2") { assert!(rules.is_empty() && left == [("formats by conditions", 1)], "{words} {rules:?} {left:?}"); continue; }
        assert_eq!((rules, left), (vec![(places.clone(), test, Face { ink: Some(0xC00000), ..Face::default() })], vec![]), "{words}");
    }
    // Where LibreOffice's own are there too, these are what goes.
    let own = |inside: &str| format!("<calcext:conditional-formats><calcext:conditional-format calcext:target-range-address=\"a.B2:a.C3\">{inside}</calcext:conditional-format></calcext:conditional-formats>");
    let (rules, left) = read(&map("cell-content()&gt;5", ""), &own("<calcext:condition calcext:apply-style-name=\"red_one\" calcext:value=\"=1\" calcext:base-cell-address=\"a.B2\"/>"));
    assert_eq!((rules.len(), rules[0].0[0], rules[0].2.ink, left.is_empty()), (1, Area { sheet: 0, columns: (1, 2), rows: (1, 2) }, Some(0xC00000), true));
    // What says nothing that can be understood is told of, and the others stay.
    let odd = ["<calcext:condition calcext:apply-style-name=\"red_one\" calcext:value=\"smells-of(1)\"/>", "<calcext:date-is calcext:style=\"red_one\" calcext:date=\"some-day\"/>", "<calcext:color-scale/>", "<calcext:color-scale><calcext:color-scale-entry calcext:type=\"minimum\"/></calcext:color-scale>",
        "<calcext:data-bar><calcext:formatting-entry calcext:type=\"number\" calcext:value=\"many\"/><calcext:formatting-entry calcext:type=\"maximum\"/></calcext:data-bar>", "<calcext:icon-set/>", "<calcext:condition calcext:apply-style-name=\"red_one\" calcext:value=\"&gt;1+\"/>"];
    let (rules, left) = read("", &own(&(odd.concat() + "<calcext:condition calcext:apply-style-name=\"nowhere\" calcext:value=\"duplicate\"/>")));
    assert_eq!((rules, left), (vec![(vec![Area { sheet: 0, columns: (1, 2), rows: (1, 2) }], rules::Test::Repeated(true), Face::default())], vec![("formats by conditions", odd.len())]));
    for address in ["b.A1", "a.A1:b.C3", "", "nowhere.A1", "a.A0", "a.A1 b.A1"] {
        let (rules, left) = read("", &own("<calcext:condition calcext:apply-style-name=\"red_one\" calcext:value=\"duplicate\"/>").replace("a.B2:a.C3", address));
        assert!(rules.is_empty() && left == [("formats by conditions", 1)], "{address} {rules:?} {left:?}");
    }
}

/// Filters (259-APP-0292) in a file: ours come back as they were, and LibreOffice's are read where `calc` can say the same.
#[test]
fn filters_in_files() {
    let table = |locale: Locale| {
        let mut book = Book::new("One", locale);
        book.add_sheet("Two").unwrap();
        let comma = |text: &str| if locale.comma { text.replace('.', ",") } else { text.into() };
        for sheet in 0..2 {
            for (row, line) in [["Name", "Price", "Day"], ["Tea", "1.5", "2026-12-24"], ["Milk*", "2.25", "2026-12-25"], ["Bread & <jam>", "3", "2026-12-26"], ["", "4", "2026-12-27"]].iter().enumerate() {
                for (column, text) in line.iter().enumerate() { book.enter(At { sheet, column: column as u32 + 1, row: row as u32 + 2 }, &if column == 1 { comma(text) } else { text.to_string() }).unwrap(); }
            }
        }
        book.compute();
        book
    };
    let area = |sheet| Area { sheet, columns: (1, 3), rows: (2, 6) };
    let set = |book: &mut Book, sheet: u32, tests: &[(u32, Test)]| {
        book.sheet_mut(sheet).unwrap().look.filter = Some(Filter { columns: area(sheet).columns, rows: area(sheet).rows, tests: tests.iter().cloned().collect() });
        book.sift(sheet);
    };
    let among = |texts: &[&str]| Test::Among(texts.iter().map(|text| text.to_string()).collect());
    let when = |any: bool, tests: &[&str]| Test::Where { tests: tests.iter().map(|text| text.to_string()).collect(), any };
    let hidden = |book: &Book, sheet: u32| book.sheet(sheet).unwrap().look.filtered.runs().to_vec();
    for locale in [PLAIN, COMMA] {
        for (tests, rows) in [
            (vec![(1, among(&["Tea", "Milk*", ""]))], vec![(5, 5)]),
            (vec![(1, among(&["Bread & <jam>"])), (2, among(&["1.5", "3"]))], vec![(3, 4), (6, 6)]),
            (vec![(1, when(true, &["T*", "milk~*"]))], vec![(5, 6)]),
            (vec![(1, when(false, &["<>*ea*", "<>"])), (2, when(false, &[">2", "<=3"]))], vec![(3, 3), (5, 6)]),
            (vec![(1, when(true, &["=", "?ea"])), (3, when(false, &[">2026-12-24"]))], vec![(3, 5)]),
            (vec![(2, when(true, &["1.5", ">3.5"])), (3, when(true, &["<2026-12-25", "2026-12-26"]))], vec![(4, 6)]),
            (vec![(1, when(false, &["<>*b", "*a?"]))], vec![(3, 6)]),
            (vec![(1, when(true, &["~~T*a?~*", "<>*(a.b)\\?c*"])), (2, when(true, &["<>", "="])), (3, when(true, &["tea", "a.b"]))], vec![(3, 6)]),
            (vec![(1, when(false, &["tea"]))], vec![(4, 6)]),
            (vec![(1, when(false, &["<>"]))], vec![(6, 6)]),
            (vec![], vec![]),
        ] {
            let mut book = table(locale);
            set(&mut book, 0, &tests);
            set(&mut book, 1, &[(1, among(&["Tea"]))]);
            assert_eq!(hidden(&book, 0), rows, "{tests:?}");
            book.sheet_mut(0).unwrap().look.hidden.insert(9);
            let bytes = ods::write(&book, at("A1"), None);
            let opened = ods::read(&bytes, locale).unwrap();
            assert_eq!(opened.left, []);
            same_books(&book, &opened.book);
        }
    }
    // LibreOffice's own, made by `filter.py` in 24.2: the values are as its user saw them.
    let row = |visible: bool, cells: &str| format!("<table:table-row{}>{cells}</table:table-row>", if visible { "" } else { " table:visibility=\"filter\"" });
    let sheet = |name: &str, hidden: &[usize]| {
        let mut out = format!("<table:table table:name=\"{name}\">");
        for (index, (text, number)) in [("Name", None), ("Tea", Some(1.5)), ("Milk", Some(2.25)), ("Bread", Some(3.0)), ("Tea", Some(4.0))].iter().enumerate() {
            let number = number.map_or("<table:table-cell office:value-type=\"string\"><text:p>Price</text:p></table:table-cell>".into(), |number: f64| format!("<table:table-cell office:value-type=\"float\" office:value=\"{number}\"/>"));
            out += &row(!hidden.contains(&index), &format!("<table:table-cell office:value-type=\"string\"><text:p>{text}</text:p></table:table-cell>{number}"));
        }
        out + "</table:table>"
    };
    let read = |attributes: &str, inner: &str, rows: &[usize]| {
        let content = format!("<office:spreadsheet>{}<table:database-ranges><table:database-range table:name=\"sorted\" table:target-range-address=\"One.A1:One.B2\"/><table:database-range table:name=\"__Anonymous_Sheet_DB__0\" table:target-range-address=\"One.A1:One.B5\" {attributes}>{inner}</table:database-range></table:database-ranges></office:spreadsheet>", sheet("One", rows));
        ods::read(&archive(&content), PLAIN).unwrap()
    };
    let one = |rest: &str| format!("<table:filter-condition table:field-number=\"0\" {rest}/>");
    let price = |rest: &str| format!("<table:filter-condition table:field-number=\"1\" table:data-type=\"number\" {rest}/>");
    let and = |inner: &str| format!("<table:filter><table:filter-and>{inner}</table:filter-and></table:filter>");
    let or = |inner: &str| format!("<table:filter><table:filter-or>{inner}</table:filter-or></table:filter>");
    for (inner, tests, rows) in [
        (and("<table:filter-condition table:value=\"Tea\" table:operator=\"=\" table:field-number=\"0\"><table:filter-set-item table:value=\"Tea\"/><table:filter-set-item table:value=\"Milk\"/></table:filter-condition>"), vec![(0, among(&["Tea", "Milk"]))], vec![3]),
        ("<table:filter><table:filter-condition table:value=\"2,25\" table:operator=\"=\" table:field-number=\"1\"/></table:filter>".into(), vec![(1, among(&["2.25"]))], vec![1, 3, 4]),
        (and(&(price("table:value=\"2\" table:operator=\"&gt;\"") + &price("table:value=\"3\" table:operator=\"&lt;=\""))), vec![(1, when(false, &[">2", "<=3"]))], vec![1, 4]),
        (or(&(one("table:value=\"ea\" table:operator=\"contains\"") + &one("table:value=\"ilk\" table:operator=\"ends-with\""))), vec![(0, when(true, &["*ea*", "*ilk"]))], vec![]),
        (or(&(one("table:value=\"Tea\" table:operator=\"=\"") + &one("table:value=\"Milk\" table:operator=\"=\""))), vec![(0, among(&["Tea", "Milk"]))], vec![3]),
        (or(&(one("table:value=\"Tea\" table:operator=\"=\"") + &one("table:value=\"M\" table:operator=\"begins-with\""))), vec![(0, when(true, &["Tea", "M*"]))], vec![3]),
        (and(&(one("table:value=\"\" table:data-type=\"number\" table:operator=\"!empty\"") + &price("table:value=\"4\" table:operator=\"!=\""))), vec![(0, when(false, &["<>"])), (1, when(false, &["<>4"]))], vec![4]),
        // Two columns with either of two conditions, as ODF would have it and as LibreOffice reads it.
        (and(&format!("<table:filter-or>{}{}</table:filter-or><table:filter-or>{}{}</table:filter-or>", one("table:value=\"T\" table:operator=\"begins\""), one("table:value=\"k\" table:operator=\"ends\""), price("table:value=\"2\" table:operator=\"&lt;\""), price("table:value=\"3\" table:operator=\"&gt;\""))), vec![(0, when(true, &["T*", "*k"])), (1, when(true, &["<2", ">3"]))], vec![2, 3]),
        (or(&["T", "M"].iter().flat_map(|name| ["1.5", "4"].map(|number| format!("<table:filter-and>{}{}</table:filter-and>", price(&format!("table:value=\"{number}\" table:operator=\"=\"")), one(&format!("table:value=\"^{name}.*$\" table:operator=\"match\""))))).collect::<String>()), vec![(0, when(true, &["T*", "M*"])), (1, when(true, &["1.5", "4"]))], vec![2, 3]),
        (String::new(), vec![], vec![]),
    ] {
        let opened = read("table:display-filter-buttons=\"true\"", &inner, &rows);
        assert_eq!(opened.left, [("areas of data", 1)], "{inner}");
        let look = &opened.book.sheet(0).unwrap().look;
        assert_eq!(look.filter, Some(Filter { columns: (0, 1), rows: (0, 4), tests: tests.into_iter().collect() }), "{inner}");
        // Applied here it hides the same rows.
        let mut book = opened.book;
        let filtered = hidden(&book, 0);
        book.sift(0);
        assert_eq!(filtered.iter().flat_map(|&(first, last)| first as usize..=last as usize).collect::<Vec<_>>(), rows);
        assert_eq!(hidden(&book, 0), filtered, "{inner}");
    }
    for (attributes, inner) in [
        ("", or(&(one("table:value=\"Tea\" table:operator=\"=\"") + &price("table:value=\"4\" table:operator=\"&gt;\"")))),
        ("", and(&one("table:value=\"2\" table:operator=\"top values\""))),
        ("", and(&one("table:value=\"T.*\" table:operator=\"match\""))),
        ("", and(&(one("table:value=\"a\" table:operator=\"contains\"") + &one("table:value=\"e\" table:operator=\"contains\"") + &one("table:value=\"i\" table:operator=\"contains\"")))),
        ("", and(&"<table:filter-or>".repeat(40))),
        // Three of the four ways of two and two.
        ("", or(&[("T", 1), ("T", 4), ("M", 4)].map(|(name, number)| format!("<table:filter-and>{}{}</table:filter-and>", price(&format!("table:value=\"{number}\" table:operator=\"=\"")), one(&format!("table:value=\"{name}\" table:operator=\"begins-with\"")))).concat())),
        ("", and(&one("table:value=\"Tea\" table:operator=\"=\" table:case-sensitive=\"true\""))),
        ("", and("<table:filter-condition table:field-number=\"9\" table:operator=\"empty\"/>")),
        ("table:contains-header=\"false\"", and(&one("table:value=\"Tea\" table:operator=\"=\""))),
    ] {
        let opened = read(attributes, &inner, &[2, 3]);
        assert!(opened.left.contains(&("filters of other kinds: the rows they hide are hidden", 1)), "{inner}: {:?}", opened.left);
        let look = &opened.book.sheet(0).unwrap().look;
        assert_eq!((look.filter.is_none(), look.filtered.is_empty(), &look.hidden), (true, true, &[2, 3].into()), "{inner}");
    }
}

/// Four sheets with a filter each, made in LibreOffice 24.2 over UNO.
#[test]
fn filters_of_libreoffice() {
    let mut opened = ods::read(&std::fs::read("tests/data/calc/filters.ods").unwrap(), PLAIN).unwrap();
    // The last one has conditions that would need more than two in a column.
    assert_eq!(opened.left, [("filters of other kinds: the rows they hide are hidden", 1)]);
    for (sheet, tests, rows) in [
        (0, vec![(0, Test::Among(["Tea", "Milk"].map(String::from).into()))], vec![(3, 3), (5, 5)]),
        (1, vec![(1, Test::Where { tests: vec![">2".into(), "<=4".into()], any: false })], vec![(1, 1), (5, 5)]),
        (2, vec![(0, Test::Where { tests: vec!["T*".into(), "<>".into()], any: false }), (1, Test::Where { tests: vec!["<>4".into()], any: false })], vec![(2, 5)]),
    ] {
        for _ in 0..2 {
            let look = &opened.book.sheet(sheet).unwrap().look;
            assert_eq!((look.filter.as_ref().unwrap(), look.filtered.runs()), (&Filter { columns: (0, 2), rows: (0, 5), tests: tests.iter().cloned().collect() }, &rows[..]));
            // Applied here, it leaves out the same rows.
            opened.book.sift(sheet);
        }
    }
    assert_eq!(opened.book.sheet(3).unwrap().look, book::Look::default());
}

fn archive(content: &str) -> Vec<u8> {
    let mut out = deflate::Archive::new(None);
    out.file("content.xml", true);
    out.write(content.as_bytes());
    out.finish()
}

/// A document of many megabytes is read a part at a time, cut after rows: never in a table in a cell, nor where a comment or
/// a text only looks like a row's end, and a formula knows the sheets that come after it.
#[test]
fn a_long_document_is_read_in_parts() {
    let row = |cells: &str| format!("<table:table-row>{cells}</table:table-row>");
    let number = |n: usize| format!("<table:table-cell office:value-type=\"float\" office:value=\"{n}\"><text:p>{n}</text:p></table:table-cell>");
    let inner = format!("<table:table-cell office:value-type=\"string\"><text:p>outer</text:p><table:table table:name=\"inside\">{}{}</table:table></table:table-cell>", row(&number(1)), row(&number(2)));
    let sly = "<!-- </table:table-row></table:table><table:table table:name=\"no\"> --><table:table-cell office:value-type=\"string\"><text:p><![CDATA[</table:table-row>]]></text:p></table:table-cell>";
    let mut content = String::from("<office:document-content><office:body><office:spreadsheet><table:tracked-changes><table:table table:name=\"old\"/></table:tracked-changes>");
    const ROWS: usize = 30_000;
    for sheet in 0..3 {
        content += &format!("<table:table table:name='S{sheet}>'><table:table-column table:number-columns-repeated=\"3\"/><table:table-row-group>");
        for n in 0..ROWS {
            content += &row(&match n % 1000 { 7 => format!("{}{inner}", number(n)), 8 => format!("{}{sly}", number(n)), 9 => format!("{}<table:table-cell table:formula=\"of:=[$'S2>'.A{}]+1\"/>", number(n), n + 1), _ => number(n + sheet) });
        }
        content += "</table:table-row-group></table:table><table:table table:name='empty' />";
    }
    content += "</office:spreadsheet></office:body></office:document-content>";
    assert!(content.len() > 9 << 20, "{}", content.len());
    let opened = ods::read(&archive(&content), PLAIN).unwrap();
    let book = &opened.book;
    assert_eq!(book.sheets().iter().map(|&sheet| book.sheet(sheet).unwrap().name.clone()).collect::<Vec<_>>().len(), 6);
    for (sheet, order) in [(0, 0), (1, 2), (2, 4)] {
        let cell = |column, row| book.value(At { sheet: order, column, row }).clone();
        for n in 0..ROWS as u32 {
            assert_eq!(cell(0, n), Value::Number(if matches!(n % 1000, 7..=9) { n } else { n + sheet } as f64), "sheet {sheet}, row {n}");
            let more = match n % 1000 { 7 => Value::text("outer"), 8 => Value::text("</table:table-row>"), 9 => Value::Number(n as f64 + 1.0), _ => Value::Empty };
            assert_eq!(cell(1, n), more, "sheet {sheet}, row {n}");
        }
        assert_eq!(cell(0, ROWS as u32), Value::Empty);
    }
    assert!(opened.left.contains(&("tables in cells", 90)), "{:?}", opened.left);
}

#[test]
fn damaged_files_do_no_harm() {
    for name in ["libreoffice", "looks", "rules"] { damaged(&std::fs::read(format!("tests/data/calc/{name}.ods")).unwrap()); }
}
fn damaged(whole: &[u8]) {
    for cut in (0..whole.len()).step_by(997) { assert!(ods::read(&whole[..cut], PLAIN).is_err()); }
    // The document itself damaged, in a whole archive.
    let archive_in = zip::Archive::open(whole, zip::Limits::PACKAGE).unwrap();
    let mut content = Vec::new();
    archive_in.read(&archive_in.find("content.xml").unwrap(), &mut |piece| { content.extend_from_slice(piece); true }).unwrap();
    let content = String::from_utf8(content).unwrap();
    let mut state = 7u64;
    let mut next = |below: usize| { state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (state >> 33) as usize % below };
    let ascii: String = content.chars().map(|c| if c.is_ascii() { c } else { '?' }).collect();
    for _ in 0..60 {
        let mut bytes = ascii.clone().into_bytes();
        for _ in 0..next(40) { let at = next(bytes.len()); bytes[at] = b"<>/\"='0:.;["[next(11)]; }
        let from = next(bytes.len());
        let to = (from + next(300)).min(bytes.len());
        bytes.drain(from..to);
        let _ = ods::read(&archive(&String::from_utf8(bytes).unwrap()), PLAIN);
    }
}

#[test]
fn files_that_are_none() {
    for (content, why) in [
        ("", "the file has no sheets"),
        ("<table:table table:name=\"a\"><table:table-row table:number-rows-repeated=\"1048576\"><table:table-cell table:number-columns-repeated=\"16384\" office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table>", "the file has more cells than calc takes"),
        (&"<table:table table:name=\"a\"/>".repeat(1001), "the file has more sheets than calc takes"),
    ] { assert_eq!(ods::read(&archive(content), PLAIN).err(), Some(why)); }
    assert_eq!(ods::read(b"PK\x03\x04", PLAIN).err(), Some("this is no whole .ods file"));
    let mut out = deflate::Archive::new(None);
    out.file("word/document.xml", true);
    assert_eq!(ods::read(&out.finish(), PLAIN).err(), Some("this is no .ods file"));
    // Two sheets of one name, one without any, and a sheet inside a cell.
    let odd = ods::read(&archive("<table:table table:name=\"a\"><table:table-row><table:table-cell><table:table table:name=\"in\"><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"3\"/></table:table-row></table:table></table:table-cell><table:table-cell office:value-type=\"float\" office:value=\"4\"/></table:table-row></table:table><table:table table:name=\"A\"/><table:table/>"), PLAIN).unwrap();
    assert_eq!(odd.book.sheets().iter().map(|&sheet| odd.book.sheet(sheet).unwrap().name.clone()).collect::<Vec<_>>(), ["a", "A_", "_"]);
    assert_eq!(*odd.book.value(at("B1")), Value::Number(4.0));
}

#[test]
fn tables_in_plain_text() {
    let read = |text: &str, locale| csv::read(text.as_bytes(), "t", locale).unwrap();
    let row = |book: &Book, row: u32| (0..6).map(|column| book.typed_text(At { sheet: 0, column, row })).collect::<Vec<_>>();
    let opened = read("Name,Price,Code\r\n\"Tea, green\",2.5,007\r\n\"two \"\"quotes\"\"\nand a line\",-1e3,+79990001122\r\n=1+1,12%,2026-12-24\r\n", PLAIN);
    assert_eq!(opened.manner, csv::Manner { separator: ',', comma: false, mark: false, returns: true });
    assert_eq!(row(&opened.book, 1), ["Tea, green", "2.5", "'007", "", "", ""]);
    assert_eq!(row(&opened.book, 2)[..3], ["two \"quotes\"\nand a line", "-1000", "'+79990001122"]);
    // No formula comes from a table: it is what somebody else wrote.
    assert_eq!(row(&opened.book, 3)[..3], ["'=1+1", "12%", "2026-12-24"]);
    // Written again it has the same, but for how a number is written.
    let again = csv::write(&opened.book, 0, opened.manner);
    assert_eq!(String::from_utf8(again.clone()).unwrap(), "Name,Price,Code\r\n\"Tea, green\",2.5,007\r\n\"two \"\"quotes\"\"\nand a line\",-1000,+79990001122\r\n=1+1,0.12,2026-12-24\r\n");
    same_books_but_formats(&opened.book, &csv::read(&again, "t", PLAIN).unwrap().book);

    // Excel in Russian: Windows-1251, semicolons, commas in numbers.
    let bytes: Vec<u8> = "Имя;Цена;Когда\r\nЧай;2,5;24.12.2026\r\nКофе;1 250,75;01.02.2027 10:30\r\n".chars().map(|c| match c { 'А'..='я' => (c as u32 - 0x410 + 0xC0) as u8, c => c as u8 }).collect();
    let opened = csv::read(&bytes, "t", COMMA).unwrap();
    assert_eq!((opened.manner.separator, opened.manner.comma, opened.charset), (';', true, charset::Charset::Windows1251));
    assert_eq!(row(&opened.book, 1)[..3], ["Чай", "2,5", "24.12.2026"]);
    assert_eq!(*opened.book.value(at("B3")), Value::Number(1250.75));
    assert_eq!(opened.book.shown(at("C3")).0, "01.02.2027 10:30");
    assert_eq!(String::from_utf8(csv::write(&opened.book, 0, opened.manner)).unwrap(), "Имя;Цена;Когда\r\nЧай;2,5;2026-12-24\r\nКофе;1250,75;2027-02-01 10:30\r\n");
    // Its numbers are seen to have commas whatever the user's are.
    assert_eq!(*read("a;b\n1,5;2,25\n", PLAIN).book.value(at("B2")), Value::Number(2.25));
    assert_eq!(*read("a;b\n1.5;2.25\n", COMMA).book.value(at("B2")), Value::Number(2.25));

    // Tabs, bars, a mark, no end of the last line, an empty last cell, Excel's own line.
    assert_eq!(read("a\tb\tc\n1\t2,5\t3\n", PLAIN).manner.separator, '\t');
    assert_eq!(read("a|b|c\n1|2|3", PLAIN).manner.separator, '|');
    for line in ["Tea;1,5\nMilk;2,25\n", "1,5;2,5;3,5\n4,5;5,5;6,5\n", "1,5;2,5"] { let table = read(line, PLAIN); assert_eq!((table.manner.separator, table.manner.comma, table.book.typed_text(at("B1"))), (';', true, if line.starts_with('T') { "1.5" } else { "2.5" }.to_string()), "{line}"); }
    let marked = read("\u{FEFF}a,b\n1,\n", PLAIN);
    assert_eq!((marked.manner, row(&marked.book, 0)[0].as_str()), (csv::Manner { separator: ',', comma: false, mark: true, returns: false }, "a"));
    assert!(csv::write(&marked.book, 0, marked.manner).starts_with(b"\xEF\xBB\xBFa,b\n1\n"));
    let named = read("sep=;\r\na,b;c\r\n", PLAIN);
    assert_eq!((named.manner.separator, row(&named.book, 0)[..2].to_vec()), (';', vec!["a,b".to_string(), "c".to_string()]));
    let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("Чай;1\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    assert_eq!(csv::read(&utf16, "t", PLAIN).unwrap().book.typed_text(at("A1")), "Чай");
    for odd in ["", "\n", "\"", "\"a", "\"a\"b\n", ",", "\r", "a,\"b\"\"", "sep="] { let _ = read(odd, PLAIN); }
    assert_eq!(row(&read("\"a\"b,c", PLAIN).book, 0)[..2], ["ab", "c"]);
    // An error, a truth, a long number, a time.
    let kinds = read("#N/A,true,12345678901234567890,18:30:05,1.5e3,-,- 5\n", PLAIN);
    assert_eq!((0..6).map(|column| kinds.book.value(At { sheet: 0, column, row: 0 }).clone()).collect::<Vec<_>>(), [Value::Error(Error::NA), Value::Logical(true), Value::text("12345678901234567890"), Value::Number((18.0 * 3600.0 + 30.0 * 60.0 + 5.0) / 86400.0), Value::Number(1500.0), Value::text("-")]);
}
fn same_books_but_formats(a: &Book, b: &Book) { for (cell, held) in a.held(book::all_of(0)) { assert_eq!(&held.value, b.value(cell), "{cell:?}"); } }

/// How long a large file takes: `cargo test`'s `--ignored --nocapture`.
#[test]
#[ignore]
fn how_fast() {
    let mut book = Book::new("Main", PLAIN);
    book.loading = true;
    for row in 0..100_000 {
        for (column, text) in [format!("item {row}"), format!("{}.25", row * 7 % 1000), format!("{}", row % 13), format!("=B{0}*C{0}", row + 1), "2026-12-24".to_string()].iter().enumerate() { book.enter(At { sheet: 0, column: column as u32, row }, text).unwrap(); }
    }
    book.compute();
    let clock = std::time::Instant::now();
    let bytes = ods::write(&book, at("A1"), None);
    println!("written: {} bytes in {:?}", bytes.len(), clock.elapsed());
    let clock = std::time::Instant::now();
    let opened = ods::read(&bytes, PLAIN).unwrap();
    println!("read: {} cells in {:?}", opened.book.cells(), clock.elapsed());
    let clock = std::time::Instant::now();
    let text = csv::write(&book, 0, csv::Manner::of(PLAIN));
    println!("csv written: {} bytes in {:?}", text.len(), clock.elapsed());
    let clock = std::time::Instant::now();
    let opened = csv::read(&text, "t", PLAIN).unwrap();
    println!("csv read: {} cells in {:?}", opened.book.cells(), clock.elapsed());
}
