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
#[path = "../calc/src/dates.rs"]
mod dates;
#[path = "../libmind/src/deflate.rs"]
mod deflate;
#[path = "../calc/src/eval.rs"]
mod eval;
#[path = "../calc/src/format.rs"]
mod format;
#[path = "../calc/src/formula.rs"]
mod formula;
#[path = "../calc/src/functions.rs"]
mod functions;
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

use book::Book;
use format::Format;
use formula::{Area, At, Formula, Way};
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
    for what in ["notes", "merged cells", "charts, pictures and shapes", "cells with fonts, colours, borders or places of their own", "formulas calc cannot read, kept as their values", "values of formulas with functions calc has not"] { assert!(left.iter().any(|(other, _)| *other == what), "{what}: {left:?}"); }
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
    book.name("area", Some(Area { sheet: 0, columns: (1, 1), rows: (0, 2) })).unwrap();
    let look = book::Look { widths: [(0, 22), (1, 0), (5, 7), (6, 7)].into(), hidden: [2, 11, 12, 13, 30].into(), frozen: (1, 2) };
    book.set_look(0, look);
    book.refresh(46380.5);
    book.compute();
    book
}

fn same_books(a: &Book, b: &Book) {
    let sheets = |book: &Book| book.sheets().iter().map(|&sheet| (book.sheet(sheet).unwrap().name.clone(), book.sheet(sheet).unwrap().look.clone(), book.sheet(sheet).unwrap().used())).collect::<Vec<_>>();
    assert_eq!(sheets(a), sheets(b));
    for (&one, &other) in a.sheets().iter().zip(b.sheets()) {
        for (cell, held) in a.held(book::all_of(one)) {
            let place = At { sheet: other, ..cell };
            assert_eq!((a.typed_text(cell), &held.value, &*a.style(cell).format), (b.typed_text(place), b.value(place), &*b.style(place).format), "{cell:?}");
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
    let whole = std::fs::read("tests/data/calc/libreoffice.ods").unwrap();
    for cut in (0..whole.len()).step_by(997) { assert!(ods::read(&whole[..cut], PLAIN).is_err()); }
    // The document itself damaged, in a whole archive.
    let archive_in = zip::Archive::open(&whole, zip::Limits::PACKAGE).unwrap();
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
