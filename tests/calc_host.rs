//! Host tests of `calc`'s core (calc/src, 259-APP-0288): numbers and dates read and written, formats, formulas, every
//! function against its definition in OpenFormula (ODF 1.3 part 4), what is computed again after a change, circles, rows
//! and columns put in and taken out. The functions of real numbers are the host's here and `libm`'s in the program.
#![allow(dead_code)]
extern crate alloc;
#[path = "../calc/src/book.rs"]
mod book;
#[path = "../calc/src/column.rs"]
mod column;
#[path = "../calc/src/chart.rs"]
mod chart;
#[path = "../calc/src/face.rs"]
mod face;
#[path = "../calc/src/dates.rs"]
mod dates;
#[path = "../calc/src/eval.rs"]
mod eval;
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
#[path = "../calc/src/value.rs"]
mod value;
mod maths {
    macro_rules! of { ($($name:ident $method:ident),*) => { $(pub fn $name(x: f64) -> f64 { x.$method() })* } }
    of!(acos acos, asin asin, atan atan, ceil ceil, cos cos, exp exp, fabs abs, floor floor, log ln, log10 log10, log2 log2, round round, sin sin, sqrt sqrt, tan tan, trunc trunc);
    pub fn atan2(y: f64, x: f64) -> f64 { y.atan2(x) }
    pub fn fmod(x: f64, y: f64) -> f64 { x % y }
    pub fn pow(x: f64, y: f64) -> f64 { x.powf(y) }
}

use book::{Book, Content};
use format::{Colour, Format};
use formula::{column_name, read_range, Area, At, Shift, Wrong};
use value::{general, read, round, Error, Locale, Rounding, Value};

const PLAIN: Locale = Locale { comma: false, russian: false };
const RUSSIAN: Locale = Locale { comma: true, russian: true };

fn at(name: &str) -> At { let book = Book::new("Sheet1", PLAIN); read_range(name, At { sheet: 0, column: 0, row: 0 }, &book).unwrap().single().unwrap() }
fn area(name: &str) -> Area { let book = Book::new("Sheet1", PLAIN); read_range(name, At { sheet: 0, column: 0, row: 0 }, &book).unwrap() }
/// A book with these cells: `A1 5`, `B2 =A1*2`.
fn book(cells: &[(&str, &str)]) -> Book {
    let mut book = Book::new("Sheet1", PLAIN);
    for (cell, text) in cells { book.enter(at(cell), text).unwrap_or_else(|wrong| panic!("{cell} {text}: {wrong:?}")); }
    book.compute();
    book
}
fn say(value: &Value) -> String { match value { Value::Number(number) => general(*number, 12, PLAIN), Value::Text(text) => text.to_string(), Value::Logical(logical) => logical.to_string().to_uppercase(), Value::Error(error) => error.name().into(), Value::Empty => String::new() } }
fn cell(book: &Book, name: &str) -> String { say(book.value(at(name))) }
fn table(book: &mut Book, rows: &[(&str, &str)]) {
    for (formula, expected) in rows {
        let value = book.evaluate(formula, at("H20")).unwrap_or_else(|wrong| panic!("{formula}: {wrong:?}"));
        assert_eq!(say(&value), *expected, "{formula}");
    }
}

#[test]
fn the_day_the_clock_counts_from() { assert_eq!(dates::date(dates::YEAR_2000), (2000, 1, 1)); }

#[test]
fn numbers_are_read() {
    for (text, number) in [("5", 5.0), (" -2.5 ", -2.5), ("+3", 3.0), (".5", 0.5), ("7.", 7.0), ("1e3", 1000.0), ("2.5E-3", 0.0025), ("1,234,567.5", 1234567.5), ("12%", 0.12), ("12.5 %", 0.125), ("\u{2212}4", -4.0)] {
        assert_eq!(read(text, PLAIN), Some(number), "{text}");
    }
    for text in ["", "-", ".", "1,23", "1,2345", "12,34,567", "1e", "0x10", "5 apples", "1.2.3", "1e999", "%", "1 000", "nan", "inf"] { assert_eq!(read(text, PLAIN), None, "{text}"); }
    for (text, number) in [("1,5", 1.5), ("1 234 567,5", 1234567.5), ("1\u{A0}000", 1000.0), ("12,5%", 0.125)] { assert_eq!(read(text, RUSSIAN), Some(number), "{text}"); }
    for text in ["1.5", "1,234,567", "1 23"] { assert_eq!(read(text, RUSSIAN), None, "{text}"); }
}

#[test]
fn numbers_are_written_and_rounded() {
    for (number, text) in [(0.0, "0"), (-0.0, "0"), (0.1 + 0.2, "0.3"), (1.0 / 3.0, "0.333333333333333"), (1200000.0, "1200000"), (-2.5, "-2.5"), (1e15, "1E+15"), (123456789012345.0, "123456789012345"), (1.5e20, "1.5E+20"), (0.00001, "0.00001"), (0.0000012, "1.2E-06"), (5e-324, "4.94065645841247E-324"), (f64::MAX, "1.79769313486232E+308")] {
        assert_eq!(general(number, 15, PLAIN), text);
    }
    assert_eq!(general(1234.5678, 6, PLAIN), "1234.57");
    assert_eq!(general(999999.9, 6, PLAIN), "1000000");
    assert_eq!(general(99999999999999.9, 5, PLAIN), "100000000000000");
    assert_eq!(general(1.5, 15, RUSSIAN), "1,5");
    // As on paper, not as the double nearest to it.
    for (number, places, result) in [(2.675, 2, 2.68), (1.005, 2, 1.01), (-2.5, 0, -3.0), (0.5, 0, 1.0), (0.4999999999999, 0, 0.0), (1234.5, -2, 1200.0), (1250.0, -2, 1300.0), (55.0, -2, 100.0), (45.0, -2, 0.0), (5.0, -3, 0.0), (999.995, 2, 1000.0), (1e300, 2, 1e300), (0.05, 1, 0.1)] {
        assert_eq!(round(number, places, Rounding::Nearest), result, "{number} {places}");
    }
    assert_eq!(round(3.2, 0, Rounding::Away), 4.0);
    assert_eq!(round(-3.14159, 1, Rounding::Away), -3.2);
    assert_eq!(round(31415.92654, -2, Rounding::Away), 31500.0);
    assert_eq!(round(3.0, 0, Rounding::Away), 3.0);
    assert_eq!(round(7.0, -2, Rounding::Away), 100.0);
    assert_eq!(round(0.007, 1, Rounding::Away), 0.1);
    assert_eq!(round(-3.9, 0, Rounding::Zero), -3.0);
    assert_eq!(round(99.99, 1, Rounding::Zero), 99.9);
}

#[test]
fn days_are_counted() {
    for (date, number) in [((1899, 12, 30), 0), ((1899, 12, 31), 1), ((1900, 1, 1), 2), ((1900, 2, 28), 60), ((1900, 3, 1), 61), ((1970, 1, 1), 25569), ((2000, 2, 29), 36585), ((2026, 12, 24), 46380), ((1, 1, 1), dates::FIRST), ((9999, 12, 31), dates::LAST)] {
        assert_eq!(dates::day(date.0, date.1, date.2), Some(number), "{date:?}");
        assert_eq!(dates::date(number), date);
    }
    // Every day of four hundred years, against a calendar gone through day by day.
    let (mut y, mut m, mut d) = (1899, 12, 30);
    for number in 0..146_097 {
        assert_eq!(dates::date(number), (y, m, d));
        assert_eq!(dates::day(y, m, d), Some(number));
        assert_eq!(dates::weekday(number), (number + 5) % 7, "30 December 1899 was a Saturday");
        d += 1;
        if d > dates::month_length(y, m) { d = 1; m += 1; if m > 12 { m = 1; y += 1; } }
    }
    assert_eq!(dates::day(2026, 14, 1), dates::day(2027, 2, 1), "months go on into the next year");
    assert_eq!(dates::day(2026, 0, 31), dates::day(2025, 12, 31));
    assert_eq!(dates::day(2026, 3, 0), dates::day(2026, 2, 28));
    assert_eq!(dates::day(10_000, 1, 1), None);
    assert_eq!(dates::day(i64::MAX, 1, 1), None);
    // The weeks around New Year (ISO 8601).
    for (date, week) in [((2026, 1, 1), 1), ((2025, 12, 29), 1), ((2021, 1, 3), 53), ((2021, 1, 4), 1), ((2020, 12, 31), 53), ((2012, 3, 9), 10)] { assert_eq!(dates::iso_week(dates::day(date.0, date.1, date.2).unwrap()), week, "{date:?}"); }
}

#[test]
fn dates_are_read() {
    use dates::{read_date, Kind};
    let day = 46380.0;
    for text in ["2026-12-24", "24.12.2026", "12/24/2026", "24.12.26"] { assert_eq!(read_date(text, PLAIN), Some((day, Kind::Date)), "{text}"); }
    assert_eq!(read_date("24/12/2026", RUSSIAN), Some((day, Kind::Date)));
    assert_eq!(read_date("24.12.75", PLAIN).map(|(day, _)| dates::date(day as i64).0), Some(1975));
    assert_eq!(read_date("18:00", PLAIN), Some((0.75, Kind::Time)));
    assert_eq!(read_date("36:00:00", PLAIN), Some((1.5, Kind::Time)), "a length of time");
    assert_eq!(read_date("2026-12-24 06:00", PLAIN), Some((day + 0.25, Kind::Both)));
    assert_eq!(read_date("2026-12-24T12:00:00", PLAIN), Some((day + 0.5, Kind::Both)));
    for text in ["", "24.12", "2026-13-01", "30.02.2026", "24:61", "12:30:60", "1.2.3", "2026-12-24 ", "a.b.c", "12-24-2026", "1:2:3:4", "24.12.202", "2026-12-24 99"] {
        let expected = if text == "2026-12-24 " { Some((day, Kind::Date)) } else { None };
        assert_eq!(read_date(text, PLAIN), expected, "{text}");
    }
}

#[test]
fn formats_show_numbers() {
    let show = |format: &str, number: f64| Format::new(format).unwrap_or_else(|_| panic!("{format}")).show(&Value::Number(number), PLAIN).0;
    for (format, number, text) in [
        ("0", 1234.5, "1235"), ("0", -0.4, "0"), ("00000", 42.0, "00042"), ("0.00", 2.675, "2.68"), ("0.00", -1.0, "-1.00"), ("#.##", 0.5, ".5"), ("#.##", 3.0, "3."), ("0.0#", 3.0, "3.0"), ("0.0#", 3.14159, "3.14"),
        ("#,##0", 1234567.0, "1,234,567"), ("#,##0", 12.0, "12"), ("#,##0.00", 1234.567, "1,234.57"), ("#,##0", 999.6, "1,000"), ("#,###", 0.0, ""), ("0,000", 5.0, "0,005"), ("#,##0,", 1234567.0, "1,235"), ("0.0,,", 1234567.0, "1.2"),
        ("0%", 0.256, "26%"), ("0.0%", 0.256, "25.6%"), ("0.00E+00", 12345.0, "1.23E+04"), ("0.00E+00", 0.00012, "1.20E-04"), ("0.0E+0", 99.96, "1.0E+2"), ("##0.0E+0", 12345.0, "12.3E+3"), ("0E-0", 0.0, "0E0"),
        ("???.??", 1.5, "  1.5 "), ("$#,##0.00", 1234.5, "$1,234.50"), ("0 \"kg\"", 5.0, "5 kg"), ("0\\x", 5.0, "5x"), ("(0)", 5.0, "(5)"), ("[$€-407]0.00", 5.0, "€5.00"), ("0_)", 5.0, "5 "),
        ("000-00-0000", 123456789.0, "123-45-6789"), ("0;(0);\"none\"", 5.0, "5"), ("0;(0);\"none\"", -5.0, "(5)"), ("0;(0);\"none\"", 0.0, "none"), ("0;-0", -5.0, "-5"),
        ("[>=100]\"many\";[<0]\"less\";0", 100.0, "many"), ("[>=100]\"many\";[<0]\"less\";0", -1.0, "less"), ("[>=100]\"many\";[<0]\"less\";0", 7.0, "7"), ("General", 0.1, "0.1"), ("General\" m\"", 2.5, "2.5 m"), ("@", 5.0, "5"), ("\"yes\"", 1.0, "yes"),
        ("0\\ %", 0.25, "25 %"), ("[$EUR]\\ 0", 5.0, "EUR 5"), ("[$-409]0", 5.0, "5"),
        ("# ?/?", 1.75, "1 3/4"), ("# ?/?", 0.5, " 1/2"), ("# ?/?", -2.5, "-2 1/2"), ("# ?/?", 3.0, "3    "), ("# ?/?", 0.999, "1    "), ("# ?/?", 0.0, "0    "), ("# ??/??", 3.14159265, "3 14/99"), ("?/?", 1.5, "3/2"), ("# ?/8", 0.3, " 2/8"), ("# ??/100", 2.07, "2  7/100"), ("# ???/???", 0.142, "  71/500"), ("0 0/0", 0.25, "0 1/4"),
    ] { assert_eq!(show(format, number), text, "{format} of {number}"); }
    assert_eq!(Format::new("#,##0.00").unwrap().show(&Value::Number(1234567.891), RUSSIAN).0, "1\u{A0}234\u{A0}567,89");
    assert_eq!(Format::new("0;[Red]-0").unwrap().show(&Value::Number(-3.0), PLAIN), ("-3".into(), Some(Colour::Red)));
    assert_eq!(Format::new("0;0;0;\"<\"@\">\"").unwrap().show(&Value::text("abc"), PLAIN).0, "<abc>");
    assert_eq!(Format::new("0.00").unwrap().show(&Value::text("abc"), PLAIN).0, "abc");
    for wrong in ["\"open", "[Purple]0", "0;0;0;0;0", "0E+", "\\", "qqq", "[0", "_"] { assert!(Format::new(wrong).is_err(), "{wrong}"); }
}

#[test]
fn formats_show_dates() {
    let moment = 46380.0 + (14.0 * 3600.0 + 5.0 * 60.0 + 9.25) / 86_400.0;
    let show = |format: &str, number: f64, locale: Locale| Format::new(format).unwrap_or_else(|_| panic!("{format}")).show(&Value::Number(number), locale).0;
    for (format, text) in [
        ("yyyy-mm-dd", "2026-12-24"), ("d.m.yy", "24.12.26"), ("dddd, d mmmm yyyy", "Thursday, 24 December 2026"), ("ddd mmm", "Thu Dec"), ("mmmmm", "D"), ("hh:mm", "14:05"), ("h:mm:ss", "14:05:09"), ("h:mm AM/PM", "2:05 PM"),
        ("mm:ss", "05:09"), ("mm:ss.00", "05:09.25"), ("yyyy-mm-dd hh:mm", "2026-12-24 14:05"), ("[h]:mm", "1113134:05"), ("mm", "12"), ("h \"h\" m \"min\"", "14 h 5 min"), ("hh.mm", "14.05"), ("dd.mm.yy hh.mm.ss", "24.12.26 14.05.09"),
    ] { assert_eq!(show(format, moment, PLAIN), text, "{format}"); }
    assert_eq!(show("d mmmm yyyy", moment, RUSSIAN), "24 декабря 2026");
    assert_eq!(show("mmmm yyyy, dddd", moment, RUSSIAN), "декабрь 2026, четверг");
    assert_eq!(show("ss.0", 9.25 / 86_400.0, RUSSIAN), "09,3");
    assert_eq!(show("hh:mm:ss", 46380.999999, PLAIN), "00:00:00", "rounded up into the next day");
    assert_eq!(show("yyyy-mm-dd hh:mm:ss", 46380.999999, PLAIN), "2026-12-25 00:00:00");
    assert_eq!(show("[h]:mm:ss", 1.5, PLAIN), "36:00:00");
    assert_eq!(show("[mm]:ss", -0.0625, PLAIN), "-90:00");
    assert_eq!(show("yyyy", 1e9, PLAIN), "###");
}

#[test]
fn formulas_are_read_in_their_order() {
    let mut b = book(&[("A1", "2"), ("A2", "3"), ("B1", "text")]);
    table(&mut b, &[
        ("=1+2*3", "7"), ("=(1+2)*3", "9"), ("=-2^2", "4"), ("=2^3^2", "64"), ("=0-2^2", "-4"), ("=2^-1", "0.5"), ("=10-4-3", "3"), ("=100/10/5", "2"), ("=50%", "0.5"), ("=200*10%", "20"), ("=5%%", "0.0005"), ("=--3", "3"), ("=+-+3", "-3"),
        ("=1+2&3+4", "37"), ("=\"a\"&\"b\"=\"ab\"", "TRUE"), ("=1<2", "TRUE"), ("=2<=2", "TRUE"), ("=2<>2", "FALSE"), ("=3>=4", "FALSE"), ("=1=1=TRUE", "TRUE"), ("=\"a\"=\"A\"", "TRUE"), ("=\"a\"<\"B\"", "TRUE"), ("=1<\"a\"", "TRUE"), ("=\"z\"<FALSE", "TRUE"), ("=1=\"1\"", "FALSE"),
        ("=A1+A2", "5"), ("= A1 * ( A2 + 1 ) ", "8"), ("=a1&$b$1", "2text"), ("=Sheet1!A1", "2"), ("='Sheet1'!A1:A1", "2"), ("=C9", "0"), ("=C9=0", "TRUE"), ("=C9=\"\"", "TRUE"), ("=C9&\"x\"", "x"),
        ("=1/0", "#DIV/0!"), ("=0^0", "#NUM!"), ("=(-8)^0.5", "#NUM!"), ("=10^400", "#NUM!"), ("=\"a\"+1", "#VALUE!"), ("=\"5\"+1", "6"), ("=\"2026-12-24\"+1", "46381"), ("=TRUE+1", "2"), ("=nothing", "#NAME?"), ("=NOSUCH(1)", "#NAME?"), ("=#N/A", "#N/A"), ("=#REF!+1", "#REF!"),
        ("=1/3*3=1", "TRUE"), ("=0.1+0.2=0.3", "TRUE"), ("=0.3-0.1-0.2", "0"), ("=1.1-1=0.1", "TRUE"), ("=\"say \"\"hi\"\"\"", "say \"hi\""), ("=1e3+.5", "1000.5"), ("=TRUE", "TRUE"),
    ]);
    // What is wrong, and where.
    let mut wrong = |text: &str| b.evaluate(text, at("H20")).unwrap_err();
    for (text, place, why) in [("=1+", 2, "ends too early"), ("=(1+2", 0, "a ( without"), ("=1+2)", 3, "a ) without"), ("=1 2", 2, "an operator"), ("=*2", 0, "a value"), ("=SUM(1,2", 3, "a ( without"), ("=\"abc", 0, "a quote"), ("=Other!A1", 0, "no sheet"), ("=Sheet1!", 7, "a cell is expected"), ("=SIN()", 4, "more arguments"), ("=SIN(1,2)", 7, "fewer arguments"), ("=1 @ 2", 2, "an operator"), ("=@A1", 0, "no formula has"), ("=#NOPE", 0, "no error"), ("=SUM(1 2)", 6, "a comma or )")] {
        let Wrong { at, why: said } = wrong(text);
        assert!(at == place && said.contains(why), "{text}: {at} {said}");
    }
    assert!(wrong(&format!("={}1{}", "(".repeat(65), ")".repeat(65))).why.contains("too many parentheses"));
    assert!(b.evaluate(&format!("={}1{}", "(".repeat(60), ")".repeat(60)), at("H20")).is_ok());
    assert!(b.evaluate(&format!("={}1", "-".repeat(70)), at("H20")).is_err());
    assert!(b.evaluate(&format!("=1{}", "%".repeat(70)), at("H20")).is_err());
    assert_eq!(b.evaluate(&format!("=1{}", "+1".repeat(4000)), at("H20")), Ok(Value::Number(4001.0)), "a long sum is not deep");
    assert!(b.evaluate(&format!("=1{}", "+1".repeat(5000)), at("H20")).unwrap_err().why.contains("too long"));
}

#[test]
fn formulas_are_written_back() {
    let mut b = book(&[]);
    b.add_sheet("My sheet").unwrap();
    b.add_sheet("O'Neil").unwrap();
    for (typed, shown) in [("=a1+$b$2", "=A1+$B$2"), ("= sum( a1:b3 , 5 ) * 2", "=SUM(A1:B3,5)*2"), ("=((1))", "=((1))"), ("=-a1%", "=-A1%"), ("='My sheet'!C3", "='My sheet'!C3"), ("='O''Neil'!C:D", "='O''Neil'!C:D"), ("=sheet1!$2:3", "=Sheet1!$2:3"), ("=if(a1,,\"x\"\"y\")", "=IF(A1,,\"x\"\"y\")"), ("=nosuch(1;2)", "=NOSUCH(1,2)"), ("=concatenate(1,2)", "=CONCAT(1,2)"), ("=1.50+1e20+0.1", "=1.5+1E20+0.1"), ("=XFD1048576", "=XFD1048576"), ("=true<>FALSE()", "=TRUE<>FALSE()"), ("=log10(5)+LOG1", "=LOG10(5)+LOG1"), ("=Total_1.x", "=Total_1.x")] {
        b.enter(at("C5"), typed).unwrap();
        assert_eq!(b.typed_text(at("C5")), shown);
        b.enter(at("C5"), shown).unwrap();
        assert_eq!(b.typed_text(at("C5")), shown, "typed again it is the same");
    }
    // With a decimal comma the arguments are parted by semicolons.
    let mut b = Book::new("Лист1", RUSSIAN);
    b.enter(at("A1"), "=SUM(1,5;2)*Лист1!B1").unwrap();
    assert_eq!(b.typed_text(at("A1")), "=SUM(1,5;2)*Лист1!B1");
    b.compute();
    assert_eq!(b.enter(at("A2"), "=SUM(1.5;2)").unwrap_err().at, 6);
    assert_eq!([0, 25, 26, 701, 702, 16383].map(column_name), ["A", "Z", "AA", "ZZ", "AAA", "XFD"]);
}

#[test]
fn every_function() {
    let mut b = book(&[
        ("A1", "1"), ("A2", "2"), ("A3", "3"), ("A4", "4"), ("A5", "text"), ("A6", "TRUE"),
        // The examples of STDEV and of the others in other spreadsheets' own help.
        ("B1", "1345"), ("B2", "1301"), ("B3", "1368"), ("B4", "1322"), ("B5", "1310"), ("B6", "1370"), ("B7", "1318"), ("B8", "1350"), ("B9", "1303"), ("B10", "1299"),
        ("C1", "apple"), ("C2", "pear"), ("C3", "apricot"), ("C4", "plum"), ("D1", "10"), ("D2", "20"), ("D3", "30"), ("D4", "40"),
        ("E1", "-70000"), ("E2", "12000"), ("E3", "15000"), ("E4", "18000"), ("E5", "21000"), ("E6", "26000"),
        ("F1", "=1/0"), ("F2", "=NA()"), ("G1", "1"), ("G2", "3"), ("G3", "5"), ("G4", "5"), ("G5", "9"),
        ("K1", "a"), ("L1", "b"), ("M1", "c"), ("K2", "1"), ("L2", "2"), ("M2", "3"),
        ("O1", "7"), ("O2", "3.5"), ("O3", "3.5"), ("O4", "1"), ("O5", "2"),
        ("P1", "2012-11-22"), ("P2", "2012-12-04"), ("P3", "2013-01-21"),
    ]);
    let tests: &[(&str, &str)] = &[
        // Numbers.
        ("=ABS(-4)", "4"), ("=SIGN(-3)", "-1"), ("=SIGN(0)", "0"), ("=INT(-3.5)", "-4"), ("=INT(3.9)", "3"), ("=INT(0.3*10)", "3"), ("=TRUNC(-3.7)", "-3"), ("=TRUNC(3.14159,2)", "3.14"), ("=MOD(10,3)", "1"), ("=MOD(2,-3)", "-1"), ("=MOD(-10,3)", "2"), ("=MOD(0.3,0.1)", "0"), ("=MOD(0.9,0.3)", "0"), ("=MOD(5.5,2)", "1.5"), ("=MOD(5,0)", "#DIV/0!"), ("=MOD(1000000000000001,10)", "1"),
        ("=ROUND(2.675,2)", "2.68"), ("=ROUND(-1.5)", "-2"), ("=ROUND(1234,-2)", "1200"), ("=ROUNDUP(3.2)", "4"), ("=ROUNDUP(-3.14159,1)", "-3.2"), ("=ROUNDDOWN(76.9)", "76"), ("=ROUNDDOWN(-3.14159,3)", "-3.141"),
        ("=CEILING(2.4)", "3"), ("=CEILING(-2.4)", "-2"), ("=CEILING(-2.4,-2,1)", "-4"), ("=CEILING(1.3,0.5)", "1.5"), ("=CEILING(0.3,0.1)", "0.3"), ("=CEILING(5,-2)", "#NUM!"), ("=CEILING(-5,2)", "-4"), ("=FLOOR(-5,2)", "-6"), ("=FLOOR(5,-2)", "#NUM!"), ("=FLOOR(2.6)", "2"), ("=FLOOR(-2.4)", "-3"), ("=FLOOR(-2.4,-2,1)", "-2"), ("=FLOOR(1.7,0.5)", "1.5"),
        ("=SQRT(9)", "3"), ("=SQRT(-1)", "#NUM!"), ("=POWER(2,10)", "1024"), ("=EXP(0)", "1"), ("=LN(EXP(2))", "2"), ("=LN(0)", "#NUM!"), ("=LOG(1000)", "3"), ("=LOG(8,2)", "3"), ("=LOG(5,1)", "#DIV/0!"), ("=LOG10(0.01)", "-2"), ("=PI()", "3.14159265359"), ("=SIN(PI()/6)", "0.5"), ("=COS(0)", "1"), ("=TAN(PI()/4)", "1"), ("=ASIN(1)*2=PI()", "TRUE"), ("=ACOS(2)", "#NUM!"), ("=ATAN(1)*4=PI()", "TRUE"), ("=DEGREES(ATAN2(1,1))", "45"), ("=ATAN2(0,0)", "#DIV/0!"), ("=RADIANS(180)=PI()", "TRUE"),
        ("=FACT(5)", "120"), ("=FACT(0)", "1"), ("=FACT(171)", "#NUM!"), ("=COMBIN(5,3)", "10"), ("=COMBIN(49,6)", "13983816"), ("=COMBIN(3,4)", "#NUM!"), ("=AND(RAND()>=0,RAND()<1)", "TRUE"), ("=AND(RANDBETWEEN(3,5)>=3,RANDBETWEEN(3,5)<=5)", "TRUE"),
        // Many of them.
        ("=SUM(A1:A6)", "10"), ("=SUM(A1:A6,5,\"6\",TRUE)", "22"), ("=SUM(A:A)", "10"), ("=SUM(1:1)", "#DIV/0!"), ("=SUM(F1,1)", "#DIV/0!"), ("=SUM(0.1,0.1,0.1,0.1,0.1,0.1,0.1,0.1,0.1,0.1)=1", "TRUE"), ("=SUM(\"x\")", "#VALUE!"), ("=PRODUCT(A1:A6)", "24"), ("=PRODUCT(A5)", "0"), ("=SUMSQ(3,4)", "25"), ("=SUMPRODUCT(A1:A4,D1:D4)", "300"), ("=SUMPRODUCT(A1:A4,D1:D3)", "#VALUE!"),
        ("=MIN(A1:A6)", "1"), ("=MAX(A1:A6,7)", "7"), ("=MIN(A5)", "0"), ("=AVERAGE(A1:A6)", "2.5"), ("=AVERAGE(A5)", "#DIV/0!"), ("=MEDIAN(1,2,3,4,5,6)", "3.5"), ("=MEDIAN(5,1,3)", "3"), ("=MODE(5.6,4,4,3,2,4)", "4"), ("=MODE(1,1,2,2)", "1"), ("=MODE(1,2)", "#N/A"),
        ("=COUNT(A1:A6)", "4"), ("=COUNT(A1:A6,\"5\",\"x\",TRUE,F1)", "6"), ("=COUNTA(A1:A9)", "6"), ("=COUNTA(F1:F2,1)", "3"), ("=COUNTBLANK(A1:A10)", "4"),
        ("=STDEV(B1:B10)", "27.4639157198"), ("=STDEVP(B1:B10)", "26.0545581425"), ("=VAR(B1:B10)", "754.266666667"), ("=VARP(B1:B10)", "678.84"), ("=VAR(5)", "#DIV/0!"),
        ("=LARGE(O1:O5,2)", "3.5"), ("=SMALL(O1:O5,1)", "1"), ("=SMALL(O1:O5,6)", "#NUM!"), ("=RANK(3.5,O1:O5,1)", "3"), ("=RANK(7,O1:O5,1)", "5"), ("=RANK(7,O1:O5)", "1"), ("=RANK(8,O1:O5)", "#N/A"), ("=PERCENTILE(A1:A4,0.3)", "1.9"), ("=QUARTILE(G1:G5,1)", "3"), ("=QUARTILE(A1:A4,1)", "1.75"), ("=QUARTILE(A1:A4,5)", "#NUM!"),
        ("=SUBTOTAL(9,A1:A6)", "10"), ("=SUBTOTAL(101,A1:A4,D1:D4)", "13.75"), ("=SUBTOTAL(2,A1:A6)", "4"), ("=SUBTOTAL(3,A1:A9)", "6"), ("=SUBTOTAL(4,D1:D4)", "40"), ("=SUBTOTAL(5,D1:D4)", "10"), ("=SUBTOTAL(6,A1:A4)", "24"), ("=SUBTOTAL(7,B1:B10)", "27.4639157198"), ("=SUBTOTAL(8,B1:B10)", "26.0545581425"), ("=SUBTOTAL(10,B1:B10)", "754.266666667"), ("=SUBTOTAL(11,B1:B10)", "678.84"), ("=SUBTOTAL(1,A5)", "#DIV/0!"), ("=SUBTOTAL(9,F1:F2)", "#DIV/0!"), ("=SUBTOTAL(3,F1:F2)", "2"), ("=SUBTOTAL(12,A1)", "#VALUE!"), ("=SUBTOTAL(9,5)", "#VALUE!"),
        // Those that pass.
        ("=SUMIF(A1:A4,\">2\")", "7"), ("=SUMIF(C1:C4,\"ap*\",D1:D4)", "40"), ("=SUMIF(C1:C4,\"ap*\",D1)", "40"), ("=SUMIF(C1:C4,\"p???\",D1:D4)", "60"), ("=SUMIF(C1:C4,\"<>pear\",D1:D4)", "80"), ("=SUMIF(A1:A4,2)", "2"), ("=SUMIFS(D1:D4,A1:A4,\">1\",C1:C4,\"p*\")", "60"),
        ("=COUNTIF(A1:A6,\">=2\")", "3"), ("=COUNTIF(C1:C4,\"APPLE\")", "1"), ("=COUNTIF(A1:A6,\"<>\")", "6"), ("=COUNTIF(A1:A10,\"=\")", "4"), ("=COUNTIF(A1:A10,\"\")", "4"), ("=COUNTIF(A1:A10,\"<>2\")", "9"), ("=COUNTIF(A1:A10,0)", "0"), ("=COUNTIF(A1:A6,TRUE)", "1"), ("=COUNTIF(C1:C4,\">b\")", "2"), ("=COUNTIF(F1:F2,\"#N/A\")", "0"), ("=COUNTIFS(A1:A4,\">1\",D1:D4,\"<40\")", "2"), ("=COUNTIFS(A1:A2,1,D1:D3,1)", "#VALUE!"),
        ("=AVERAGEIF(A1:A4,\">2\")", "3.5"), ("=AVERAGEIF(A1:A4,\">9\")", "#DIV/0!"), ("=AVERAGEIFS(D1:D4,C1:C4,\"p*\")", "30"), ("=MAXIFS(D1:D4,C1:C4,\"a*\")", "30"), ("=MINIFS(D1:D4,C1:C4,\"p*\")", "20"),
        // Logic.
        ("=IF(1>2,\"yes\",\"no\")", "no"), ("=IF(1<2,\"yes\")", "yes"), ("=IF(1>2,\"yes\")", "FALSE"), ("=IF(1,,5)", "0"), ("=IF(1,2,1/0)", "2"), ("=IF(\"x\",1,2)", "#VALUE!"), ("=IFS(A1>1,\"a\",A2>1,\"b\")", "b"), ("=IFS(FALSE,1)", "#N/A"), ("=SWITCH(2,1,\"one\",2,\"two\",\"other\")", "two"), ("=SWITCH(9,1,\"one\",\"other\")", "other"), ("=SWITCH(9,1,\"one\")", "#N/A"),
        ("=AND(TRUE,1,A1:A4)", "TRUE"), ("=AND(TRUE,0)", "FALSE"), ("=AND(C1:C2)", "#VALUE!"), ("=OR(FALSE,0)", "FALSE"), ("=OR(A1:A6)", "TRUE"), ("=XOR(TRUE,TRUE,TRUE)", "TRUE"), ("=XOR(TRUE,TRUE)", "FALSE"), ("=NOT(0)", "TRUE"), ("=TRUE()", "TRUE"), ("=FALSE()", "FALSE"),
        ("=IFERROR(1/0,\"none\")", "none"), ("=IFERROR(5,1/0)", "5"), ("=IFERROR(F1,7)", "7"), ("=IFNA(NA(),1)", "1"), ("=IFNA(1/0,1)", "#DIV/0!"), ("=ISBLANK(A9)", "TRUE"), ("=ISBLANK(A1)", "FALSE"), ("=ISERROR(F1)", "TRUE"), ("=ISERROR(1)", "FALSE"), ("=ISNA(F2)", "TRUE"), ("=ISNA(F1)", "FALSE"), ("=ISNUMBER(A1)", "TRUE"), ("=ISNUMBER(\"1\")", "FALSE"), ("=ISTEXT(A5)", "TRUE"), ("=ISTEXT(A9)", "FALSE"), ("=ISLOGICAL(A6)", "TRUE"), ("=N(TRUE)", "1"), ("=N(\"x\")", "0"), ("=NA()", "#N/A"), ("=T(A5)", "text"), ("=T(A1)", ""),
        // Texts.
        ("=CONCAT(\"a\",1,TRUE,C1:C2)", "a1TRUEapplepear"), ("=CONCAT(K1:M2)", "abc123"), ("=TEXTJOIN(\", \",TRUE,A8:A9,C1:C2,\"\",\"x\")", "apple, pear, x"), ("=TEXTJOIN(\"-\",FALSE,A8:A9,\"x\")", "--x"), ("=LEFT(\"привет\",3)", "при"), ("=LEFT(\"abc\")", "a"), ("=LEFT(\"abc\",9)", "abc"), ("=LEFT(\"abc\",-1)", "#VALUE!"), ("=RIGHT(\"привет\",2)", "ет"), ("=RIGHT(\"abc\",0)", ""), ("=MID(\"abcdef\",2,3)", "bcd"), ("=MID(\"abc\",9,1)", ""), ("=MID(\"abc\",0,1)", "#VALUE!"), ("=LEN(\"привет\")", "6"), ("=LEN(12.5)", "4"),
        ("=UPPER(\"привет\")", "ПРИВЕТ"), ("=LOWER(\"ABC\")", "abc"), ("=PROPER(\"2-way street, o'neil\")", "2-Way Street, O'Neil"), ("=TRIM(\"  a   b \")", "a b"), ("=EXACT(\"a\",\"A\")", "FALSE"), ("=EXACT(\"a\",\"a\")", "TRUE"), ("=REPT(\"ab\",3)", "ababab"), ("=REPT(\"ab\",99999)", "#VALUE!"), ("=REPT(\"\",9999999999)", ""), ("=REPLACE(\"abcdef\",3,2,\"*\")", "ab*ef"), ("=REPLACE(\"abc\",2,0,\"-\")", "a-bc"), ("=SUBSTITUTE(\"a-b-c\",\"-\",\"+\")", "a+b+c"), ("=SUBSTITUTE(\"a-b-c\",\"-\",\"+\",2)", "a-b+c"), ("=SUBSTITUTE(\"abc\",\"\",\"x\")", "abc"), ("=SUBSTITUTE(\"abc\",\"a\",\"x\",0)", "#VALUE!"),
        ("=FIND(\"b\",\"abcb\")", "2"), ("=FIND(\"b\",\"abcb\",3)", "4"), ("=FIND(\"B\",\"abc\")", "#VALUE!"), ("=FIND(\"т\",\"привет\")", "6"), ("=SEARCH(\"B\",\"abc\")", "2"), ("=SEARCH(\"c?e\",\"abcde\")", "3"), ("=SEARCH(\"~?\",\"what?\")", "5"), ("=SEARCH(\"x\",\"abc\")", "#VALUE!"), ("=UNICODE(\"Я\")", "1071"), ("=UNICHAR(1071)", "Я"), ("=UNICHAR(0)", "#VALUE!"), ("=VALUE(\"12.5%\")", "0.125"), ("=VALUE(\"x\")", "#VALUE!"), ("=TEXT(1234.567,\"#,##0.00\")", "1,234.57"), ("=TEXT(46380,\"yyyy-mm-dd\")", "2026-12-24"), ("=TEXT(1,\"qqq\")", "#VALUE!"),
        // Looking up.
        ("=VLOOKUP(\"pear\",C1:D4,2,FALSE)", "20"), ("=VLOOKUP(\"PL*\",C1:D4,2,FALSE)", "40"), ("=VLOOKUP(3.5,A1:D4,4)", "30"), ("=VLOOKUP(0,A1:D4,4)", "#N/A"), ("=VLOOKUP(1,A1:D4,5)", "#REF!"), ("=VLOOKUP(\"x\",A1:D4,2)", "#N/A"), ("=HLOOKUP(\"b\",K1:M2,2,FALSE)", "2"), ("=HLOOKUP(\"bb\",K1:M2,2)", "2"),
        ("=INDEX(A1:D4,2,4)", "20"), ("=INDEX(D1:D4,3)", "30"), ("=INDEX(K2:M2,3)", "3"), ("=SUM(INDEX(A1:D4,0,4))", "100"), ("=INDEX(A1:D4,5,1)", "#REF!"), ("=MATCH(\"apricot\",C1:C4,0)", "3"), ("=MATCH(3.5,A1:A4)", "3"), ("=MATCH(5,G1:G5)", "4"), ("=MATCH(5,G1:G5,0)", "3"), ("=MATCH(0,A1:A4)", "#N/A"), ("=MATCH(3,O1:O5,-1)", "3"), ("=MATCH(\"c\",K1:M1,0)", "3"),
        ("=LOOKUP(2.5,A1:A4,D1:D4)", "20"), ("=LOOKUP(\"b\",K1:M2)", "2"), ("=LOOKUP(0,A1:A4,D1:D4)", "#N/A"), ("=XLOOKUP(\"pear\",C1:C4,D1:D4)", "20"), ("=XLOOKUP(\"kiwi\",C1:C4,D1:D4,\"none\")", "none"), ("=XLOOKUP(\"kiwi\",C1:C4,D1:D4)", "#N/A"), ("=XLOOKUP(2.5,A1:A4,D1:D4,,-1)", "20"), ("=XLOOKUP(2.5,A1:A4,D1:D4,,1)", "30"), ("=XLOOKUP(5,G1:G5,B1:B5,,0,-1)", "1322"), ("=XLOOKUP(\"p*\",C1:C4,D1:D4,,2)", "20"), ("=SUM(XLOOKUP(2,A1:A4,B1:D4))", "1321"), ("=CHOOSE(2,\"a\",\"b\")", "b"), ("=CHOOSE(3,\"a\",\"b\")", "#VALUE!"),
        ("=ROW()", "20"), ("=ROW(C7)", "7"), ("=COLUMN()", "8"), ("=COLUMN(C7)", "3"), ("=ROWS(A1:B5)", "5"), ("=COLUMNS(A1:B5)", "2"),
        // Days and times.
        ("=DATE(2026,12,24)", "46380"), ("=DATE(2026,14,1)-DATE(2027,2,1)", "0"), ("=DATE(26,1,1)=DATE(2026,1,1)", "TRUE"), ("=YEAR(\"2026-12-24\")", "2026"), ("=MONTH(46380)", "12"), ("=DAY(46380)", "24"), ("=HOUR(\"14:30\")", "14"), ("=MINUTE(0.1)", "24"), ("=SECOND(\"12:15:59\")", "59"), ("=TIME(12,0,0)", "0.5"), ("=TIME(0,90,0)*24", "1.5"), ("=TIMEVALUE(\"06:00\")", "0.25"), ("=DATEVALUE(\"2026-12-24 12:00\")", "46380"), ("=TODAY()", "0"), ("=NOW()", "0.25"),
        ("=DAYS(\"2026-12-31\",\"2026-12-24\")", "7"), ("=EDATE(DATE(2026,1,31),1)=DATE(2026,2,28)", "TRUE"), ("=EDATE(DATE(2026,1,15),-2)=DATE(2025,11,15)", "TRUE"), ("=EOMONTH(DATE(2024,1,5),1)=DATE(2024,2,29)", "TRUE"), ("=EOMONTH(DATE(2026,12,24),0)=DATE(2026,12,31)", "TRUE"),
        ("=DATEDIF(\"2001-06-01\",\"2002-08-15\",\"d\")", "440"), ("=DATEDIF(\"2001-06-01\",\"2002-08-15\",\"yd\")", "75"), ("=DATEDIF(\"2001-06-01\",\"2002-08-15\",\"m\")", "14"), ("=DATEDIF(\"2001-06-01\",\"2002-08-15\",\"y\")", "1"), ("=DATEDIF(\"2001-06-01\",\"2002-08-15\",\"ym\")", "2"), ("=DATEDIF(\"2001-06-20\",\"2002-08-15\",\"md\")", "26"), ("=DATEDIF(2,1,\"d\")", "#NUM!"),
        ("=WEEKDAY(\"2008-02-14\")", "5"), ("=WEEKDAY(\"2008-02-14\",2)", "4"), ("=WEEKDAY(\"2008-02-14\",3)", "3"), ("=WEEKDAY(\"2008-02-14\",12)", "3"), ("=WEEKDAY(1,9)", "#NUM!"), ("=WEEKNUM(\"2012-03-09\")", "10"), ("=WEEKNUM(\"2012-03-09\",2)", "11"), ("=WEEKNUM(\"2021-01-03\",21)", "53"), ("=ISOWEEKNUM(\"2012-03-09\")", "10"), ("=NETWORKDAYS(\"2012-10-01\",\"2013-03-01\")", "110"), ("=NETWORKDAYS(\"2012-10-01\",\"2013-03-01\",P1)", "109"), ("=NETWORKDAYS(\"2012-10-01\",\"2013-03-01\",P1:P3)", "107"),
        // Money.
        ("=ROUND(PMT(0.08/12,10,10000),2)", "-1037.03"), ("=ROUND(PMT(0.08/12,10,10000,0,1),2)", "-1030.16"), ("=PMT(0,10,1000)", "-100"), ("=ROUND(FV(0.06/12,10,-200,-500,1),2)", "2581.4"), ("=FV(0,10,-200)", "2000"), ("=ROUND(PV(0.08/12,12*20,500,,0),2)", "-59777.15"), ("=ROUND(NPER(0.12/12,-100,-1000,10000,1),4)", "59.6739"), ("=NPER(0,-100,1000)", "10"), ("=ROUND(RATE(4*12,-200,8000),6)", "0.007701"), ("=ROUND(NPV(0.1,-10000,3000,4200,6800),2)", "1188.44"), ("=ROUND(IRR(E1:E6),4)", "0.0866"), ("=ROUND(IRR(E1:E5),4)", "-0.0212"), ("=IRR(E2:E5)", "#NUM!"), ("=ABS(NPV(IRR(E1:E6),E1:E6))<0.000001", "TRUE"),
    ];
    b.refresh(0.25);
    table(&mut b, tests);
    for function in &functions::ALL { assert!(tests.iter().any(|(formula, _)| formula.contains(&format!("{}(", function.name))), "{} is not tested", function.name); }
    for pair in functions::ALL.windows(2) { assert!(pair[0].name < pair[1].name, "{}", pair[1].name); }
}

#[test]
fn a_change_reaches_only_what_depends_on_it() {
    let mut b = book(&[("A1", "1"), ("A2", "2"), ("B1", "=A1*10"), ("B2", "=A2*10"), ("C1", "=SUM(B1:B2)"), ("C2", "=B2+1"), ("D1", "=5")]);
    assert_eq!((cell(&b, "C1"), cell(&b, "C2")), ("30".into(), "21".into()));
    let after = |b: &mut Book, name: &str, text: &str| { let before = b.computed; b.enter(at(name), text).unwrap(); b.compute(); b.computed - before };
    assert_eq!(after(&mut b, "A1", "7"), 2, "B1 and C1 only");
    assert_eq!(cell(&b, "C1"), "90");
    assert_eq!(after(&mut b, "A2", "3"), 3);
    assert_eq!((cell(&b, "C1"), cell(&b, "C2")), ("100".into(), "31".into()));
    assert_eq!(after(&mut b, "Z9", "3"), 0);
    assert_eq!(after(&mut b, "B1", "1"), 1, "a formula replaced by a number");
    assert_eq!(after(&mut b, "A1", "9"), 0, "nothing depends on A1 any more");
    assert_eq!(cell(&b, "C1"), "31");
    b.enter(at("C1"), "").unwrap();
    assert_eq!(b.value(at("C1")), &Value::Empty);
    // A formula before what it needs, whole columns and rows, another sheet.
    let two = b.add_sheet("Two").unwrap();
    b.enter(at("E1"), "=SUM(Two!A:A)+SUM(Two!3:3)").unwrap();
    b.enter(At { sheet: two, column: 0, row: 99 }, "4").unwrap();
    b.enter(At { sheet: two, column: 5, row: 2 }, "=Sheet1!D1").unwrap();
    b.compute();
    assert_eq!(cell(&b, "E1"), "9");
    assert_eq!(after(&mut b, "D1", "6"), 2);
    assert_eq!(cell(&b, "E1"), "10");
    b.remove_sheet(two).unwrap();
    b.compute();
    assert_eq!((cell(&b, "E1"), b.typed_text(at("E1"))), ("#REF!".into(), "=SUM(#REF!)+SUM(#REF!)".into()));
}

#[test]
fn long_columns_and_deep_chains() {
    const ROWS: u32 = 100_000;
    let mut b = Book::new("Sheet1", PLAIN);
    b.loading = true;
    let place = |column: u32, row: u32| At { sheet: 0, column, row };
    for row in 0..ROWS {
        b.set(place(0, row), Content::Value(Value::Number(1.0)));
        b.enter(place(1, row), &if row == 0 { "=A1".to_string() } else { format!("=B{}+A{}", row, row + 1) }).unwrap();
        // Up the column: each is asked for by the one before it.
        b.enter(place(2, row), &if row + 1 == ROWS { "=1".to_string() } else { format!("=C{}+1", row + 2) }).unwrap();
    }
    b.enter(place(3, 0), "=SUM(B:C)").unwrap();
    b.compute();
    assert_eq!(b.computed, 2 * ROWS as u64 + 1, "each once");
    assert_eq!((cell(&b, "B100000"), cell(&b, "C1")), ("100000".into(), "100000".into()));
    assert_eq!(cell(&b, "D1"), "10000100000");
    let before = b.computed;
    b.enter(place(0, 0), "2").unwrap();
    b.compute();
    assert_eq!(b.computed - before, ROWS as u64 + 1);
    assert_eq!(cell(&b, "B100000"), "100001");
    let before = b.computed;
    b.enter(place(0, ROWS - 1), "2").unwrap();
    b.compute();
    assert_eq!(b.computed - before, 2);
}

/// Which cells are in a circle, against every path from each to each, whatever is changed after (259-APP-0295).
#[test]
fn circles_against_every_path() {
    const WIDE: u32 = 5;
    const HIGH: u32 = 6;
    let mut state = 29u64;
    let mut dice = |sides: u64| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; (state % sides) as u32 };
    let (mut circles, mut free) = (0, 0);
    for round in 0..800 {
        let mut book = Book::new("Sheet1", PLAIN);
        // What each cell looks at: a number at none.
        let mut looks: Vec<Vec<Area>> = vec![Vec::new(); (WIDE * HIGH) as usize];
        let place = |n: usize| At { sheet: 0, column: n as u32 % WIDE, row: n as u32 / WIDE };
        let (often, size) = (1 + dice(4), 1 + dice(3) as u64);
        for change in 0..WIDE * HIGH + 12 {
            let n = if change < WIDE * HIGH { change as usize } else { dice((WIDE * HIGH) as u64) as usize };
            looks[n] = if dice(5) < often { (0..=dice(2)).map(|_| { let (column, row) = (dice(WIDE as u64), dice(HIGH as u64)); Area { sheet: 0, columns: (column, (column + dice(size)).min(WIDE - 1)), rows: (row, (row + dice(size)).min(HIGH - 1)) } }).collect() } else { Vec::new() };
            let name = |column: u32, row: u32| format!("{}{}", column_name(column), row + 1);
            let ranges: Vec<String> = looks[n].iter().map(|area| format!("{}:{}", name(area.columns.0, area.rows.0), name(area.columns.1, area.rows.1))).collect();
            // COUNT waits for all its cells and passes over errors: what only looks at a circle has a number.
            book.enter(place(n), &if ranges.is_empty() { "1".into() } else { format!("=COUNT({})", ranges.join(",")) }).unwrap();
            if change + 1 < WIDE * HIGH { continue; }
            book.compute();
            let mut paths: Vec<Vec<bool>> = (0..looks.len()).map(|from| (0..looks.len()).map(|to| looks[from].iter().any(|area| area.has(place(to)))).collect()).collect();
            for by in 0..paths.len() { for from in 0..paths.len() { if paths[from][by] { for to in 0..paths.len() { paths[from][to] |= paths[by][to]; } } } }
            for n in 0..paths.len() {
                let value = book.value(place(n));
                assert_eq!(*value == Value::Error(Error::Circ), paths[n][n], "round {round}, change {change}, {}: {value:?} of {:?}", name(place(n).column, place(n).row), book.typed_text(place(n)));
                if paths[n][n] { circles += 1 } else { free += 1 }
            }
        }
    }
    assert!(circles > 50_000 && free > 50_000, "{circles} {free}");
}

#[test]
fn circles_are_found() {
    let mut b = book(&[("A1", "=A1+1"), ("B1", "=C1"), ("C1", "=D1"), ("D1", "=B1+1"), ("E1", "=B1*2"), ("F1", "=SUM(F1:F5)"), ("G1", "=IFERROR(B1,\"round\")"), ("H1", "1")]);
    for name in ["A1", "B1", "C1", "D1", "E1", "F1"] { assert_eq!(cell(&b, name), "#CIRC!", "{name}"); }
    assert_eq!(cell(&b, "G1"), "round");
    b.enter(at("D1"), "5").unwrap();
    b.compute();
    assert_eq!(["B1", "C1", "E1", "G1"].map(|name| cell(&b, name)), ["5", "5", "10", "5"], "the circle is open again");
    // A circle only in the part that is not asked for is none.
    b.enter(at("B2"), "=IF(H1=1,10,C2)").unwrap();
    b.enter(at("C2"), "=B2+1").unwrap();
    b.compute();
    assert_eq!((cell(&b, "B2"), cell(&b, "C2")), ("10".into(), "11".into()));
    b.enter(at("H1"), "2").unwrap();
    b.compute();
    assert_eq!((cell(&b, "B2"), cell(&b, "C2")), ("#CIRC!".into(), "#CIRC!".into()));
    // A long one.
    let mut b = Book::new("Sheet1", PLAIN);
    for row in 1..=50_000 { b.enter(At { sheet: 0, column: 0, row: row - 1 }, &format!("=A{}", row % 50_000 + 1)).unwrap(); }
    b.compute();
    assert!((0..50_000).all(|row| *b.value(At { sheet: 0, column: 0, row }) == Value::Error(Error::Circ)));
}

#[test]
fn copies_go_along() {
    let mut b = book(&[("A1", "1"), ("A2", "2"), ("A3", "3"), ("B1", "=A1*$A$1+A$2+$A1")]);
    b.copy(area("B1"), at("B2"));
    b.copy(area("B1:B2"), at("C2"));
    b.compute();
    assert_eq!(b.typed_text(at("B2")), "=A2*$A$1+A$2+$A2");
    assert_eq!((b.typed_text(at("C2")), b.typed_text(at("C3"))), ("=B2*$A$1+B$2+$A2".into(), "=B3*$A$1+B$2+$A3".into()));
    assert_eq!(cell(&b, "B2"), "6");
    b.enter(at("E5"), "=A1").unwrap();
    b.copy(area("E5"), at("E2"));
    b.compute();
    assert_eq!((cell(&b, "E2"), b.typed_text(at("E2"))), ("#REF!".into(), "=#REF!".into()), "above the first row");
    // Onto itself, a row lower, with how the cells are shown.
    b.enter(at("G1"), "15%").unwrap();
    b.enter(at("G2"), "x").unwrap();
    b.copy(area("G1:G3"), at("G2"));
    assert_eq!(["G1", "G2", "G3", "G4"].map(|name| b.shown(at(name)).0), ["15%", "15%", "x", ""]);
    b.clear(area("G1:G9"));
    assert_eq!((b.shown(at("G2")).0, b.style(at("G2")).format.to_string()), ("".into(), "General".into()));
}

#[test]
fn rows_and_columns_put_in_and_taken_out() {
    let cells = [("A1", "1"), ("A2", "2"), ("A3", "3"), ("A4", "4"), ("B1", "=SUM(A1:A4)"), ("B2", "=A3"), ("B4", "=$A$4+A1"), ("C1", "=SUM(A:A)"), ("C2", "=SUM(2:2)*0")];
    let rows = |at: u32, count: i32| Shift { sheet: 0, rows: true, at, count };
    let columns = |at: u32, count: i32| Shift { sheet: 0, rows: false, at, count };
    let mut b = book(&cells);
    b.shift(rows(2, 2)).unwrap();
    b.compute();
    assert_eq!(["B1", "B2", "B6", "C1", "C2"].map(|name| b.typed_text(at(name))), ["=SUM(A1:A6)", "=A5", "=$A$6+A1", "=SUM(A:A)", "=SUM(2:2)*0"]);
    assert_eq!(["B1", "B2", "B6", "A5", "A3"].map(|name| cell(&b, name)), ["10", "3", "5", "3", ""]);
    // Taken out again: all is as it was.
    b.shift(rows(2, -2)).unwrap();
    b.compute();
    for (name, text) in cells { assert_eq!(b.typed_text(at(name)), text, "{name}"); }
    // A row that is referred to.
    b.shift(rows(2, -1)).unwrap();
    b.compute();
    assert_eq!(["B1", "B2", "B3"].map(|name| b.typed_text(at(name))), ["=SUM(A1:A3)", "=#REF!", "=$A$3+A1"]);
    assert_eq!(cell(&b, "B1"), "7");
    b.shift(rows(0, -3)).unwrap();
    assert_eq!(b.sheet(0).unwrap().used(), (0, 0));
    let mut b = book(&cells);
    b.shift(columns(0, 1)).unwrap();
    b.compute();
    assert_eq!((b.typed_text(at("C1")), b.typed_text(at("D1")), cell(&b, "C1")), ("=SUM(B1:B4)".into(), "=SUM(B:B)".into(), "10".into()));
    b.shift(columns(1, -1)).unwrap();
    b.compute();
    assert_eq!((b.typed_text(at("B1")), b.typed_text(at("C1")), cell(&b, "B1")), ("=SUM(#REF!)".into(), "=SUM(#REF!)".into(), "#REF!".into()));
    // From another sheet, a name, and the end of the sheet.
    let mut b = book(&cells);
    let two = b.add_sheet("Two").unwrap();
    let far = At { sheet: two, column: 0, row: 0 };
    b.enter(far, "=Sheet1!A4+total").unwrap();
    b.name("Total", Some(area("B1"))).unwrap();
    b.shift(rows(0, 5)).unwrap();
    b.compute();
    assert_eq!((b.typed_text(far), say(b.value(far))), ("=Sheet1!A9+total".into(), "14".into()));
    assert_eq!(b.named("TOTAL"), Ok(area("B6")));
    b.shift(rows(5, -1)).unwrap();
    b.compute();
    assert_eq!(say(b.value(far)), "#REF!");
    b.enter(at("A1048576"), "1").unwrap();
    assert!(b.shift(rows(3, 1)).is_err());
    b.enter(at("D9"), "=A1048576").unwrap();
    assert!(b.shift(rows(1_048_575, -1)).is_ok());
    assert_eq!(b.typed_text(at("D9")), "=#REF!");
}

#[test]
fn formulas_put_in_rows_are_shared_again() {
    // Three thousand rows of one formula stay one tree on both sides of a row put in, so that they are looked up at once.
    let mut b = Book::new("Sheet1", PLAIN);
    for row in 1..=3000 { b.enter(At { sheet: 0, column: 1, row: row - 1 }, &format!("=A{row}*2")).unwrap(); }
    b.shift(Shift { sheet: 0, rows: true, at: 1500, count: 1 }).unwrap();
    let formula = |row: u32| b.cell(At { sheet: 0, column: 1, row }).unwrap().formula.clone().unwrap();
    assert!(alloc::rc::Rc::ptr_eq(&formula(0), &formula(1499)) && alloc::rc::Rc::ptr_eq(&formula(1501), &formula(3000)));
    assert_eq!(b.typed_text(at("B3001")), "=A3001*2");
}

#[test]
fn what_is_typed() {
    let mut b = Book::new("Sheet1", PLAIN);
    for (typed, value, shown, again) in [
        ("5", Value::Number(5.0), "5", "5"), ("0.1", Value::Number(0.1), "0.1", "0.1"), ("1,500", Value::Number(1500.0), "1500", "1500"), ("12%", Value::Number(0.12), "12%", "12%"), ("12.345%", Value::Number(0.12345), "12.35%", "12.345%"), ("2026-12-24", Value::Number(46380.0), "2026-12-24", "2026-12-24"), ("24.12.2026 06:00", Value::Number(46380.25), "2026-12-24 06:00", "2026-12-24 06:00"), ("14:30:15", Value::Number(52215.0 / 86400.0), "14:30:15", "14:30:15"), ("36:00", Value::Number(1.5), "36:00:00", "1899-12-31 12:00"),
        ("true", Value::Logical(true), "TRUE", "TRUE"), ("#n/a", Value::Error(Error::NA), "#N/A", "#N/A"), ("hello", Value::text("hello"), "hello", "hello"), ("'5", Value::text("5"), "5", "'5"), ("'=x", Value::text("=x"), "=x", "'=x"), ("''", Value::text("'"), "'", "''"), ("=", Value::text("="), "=", "'="), (" a", Value::text(" a"), " a", " a"),
    ] {
        b.clear(area("A1"));
        b.enter(at("A1"), typed).unwrap();
        assert_eq!((b.value(at("A1")), b.shown(at("A1")).0.as_str(), b.typed_text(at("A1")).as_str()), (&value, shown, again), "{typed}");
        b.enter(at("A1"), again).unwrap();
        assert_eq!(b.value(at("A1")), &value, "{typed} typed again");
    }
    // A cell for texts keeps what is typed; a format given stays.
    b.set_format(at("B1"), "@").unwrap();
    b.enter(at("B1"), "007").unwrap();
    assert_eq!((b.value(at("B1")), b.typed_text(at("B1"))), (&Value::text("007"), "007".into()));
    b.set_format(at("B2"), "0.00").unwrap();
    b.enter(at("B2"), "2026-12-24").unwrap();
    assert_eq!(b.shown(at("B2")).0, "46380.00");
    assert!(b.set_format(at("B2"), "[").is_err());
    // A formula shows its value as what it is made of.
    for (name, text) in [("C1", "2026-12-24"), ("C2", "2026-12-31"), ("C3", "=C1+7"), ("C4", "=C2-C1"), ("C5", "=TODAY()"), ("C6", "=MAX(C1:C2)"), ("C7", "=IF(1,C1,0)"), ("C8", "=C1*1")] { b.enter(at(name), text).unwrap(); }
    b.refresh(46380.5);
    assert_eq!(["C3", "C4", "C5", "C6", "C7", "C8"].map(|name| b.shown(at(name)).0), ["2026-12-31", "7", "2026-12-24", "2026-12-31", "2026-12-24", "46380"]);
    let mut b = Book::new("Лист1", RUSSIAN);
    b.enter(at("A1"), "24.12.2026").unwrap();
    b.enter(at("A2"), "1 234,5").unwrap();
    assert_eq!((b.shown(at("A1")).0, b.shown(at("A2")).0, b.typed_text(at("A2"))), ("24.12.2026".into(), "1234,5".into(), "1234,5".into()));
}

#[test]
fn sheets_and_names() {
    let mut b = book(&[("A1", "5")]);
    for name in ["", "a/b", "sheet1", "'x", &"x".repeat(32)] { assert!(b.add_sheet(name).is_err(), "{name}"); }
    let two = b.add_sheet("Two").unwrap();
    b.enter(At { sheet: two, column: 0, row: 0 }, "=Sheet1!A1").unwrap();
    b.rename_sheet(0, "First one").unwrap();
    b.rename_sheet(0, "first One").unwrap();
    assert_eq!(b.typed_text(At { sheet: two, column: 0, row: 0 }), "='first One'!A1");
    b.move_sheet(two, 0);
    assert_eq!(b.sheets(), [two, 0]);
    b.remove_sheet(0).unwrap();
    assert!(b.remove_sheet(two).is_err(), "the last one");
    let mut b = book(&[("A1", "5"), ("A2", "6"), ("B1", "=SUM(costs)")]);
    assert_eq!(cell(&b, "B1"), "#NAME?");
    for name in ["A1", "1x", "a b", "TRUE", ""] { assert!(b.name(name, Some(area("A1"))).is_err(), "{name}"); }
    b.name("Costs", Some(area("A1:A2"))).unwrap();
    b.compute();
    assert_eq!(cell(&b, "B1"), "11");
    b.enter(at("A2"), "7").unwrap();
    b.compute();
    assert_eq!(cell(&b, "B1"), "12");
    b.name("COSTS", None).unwrap();
    b.compute();
    assert_eq!(cell(&b, "B1"), "#NAME?");
}

/// A wide table whose formulas are all different: what depends on a change is found among them (259-APP-0295).
#[test]
fn wide_tables_are_computed_again() {
    const WIDE: u32 = 40;
    const HIGH: u32 = 90;
    const LONG: u32 = 4000;
    let mut state = 17u64;
    let mut dice = |sides: u64| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; (state % sides) as u32 };
    let mut b = Book::new("Sheet1", PLAIN);
    let two = b.add_sheet("Two").unwrap();
    b.name("rates", Some(area("B1:F3"))).unwrap();
    for row in 0..HIGH { for column in 0..WIDE {
        let name = |column: u32, row: u32, fixed: u32| format!("{}{}{}{}", if fixed & 1 != 0 { "$" } else { "" }, column_name(column), if fixed & 2 != 0 { "$" } else { "" }, row + 1);
        let n = row * WIDE + column;
        // Only what is before it in the table, so that there are no circles.
        let text = match dice(10) {
            _ if row < 3 || column == 0 => n.to_string(),
            0..=3 => format!("={}*1.01+{n}", name(column - 1, row, dice(4))),
            4 => format!("=SUM({}:{})+{n}", name(dice(column as u64), row, dice(4)), name(column - 1, row, dice(4))),
            5 => format!("=SUM({}:{})/{}", name(column, dice(row as u64), dice(4)), name(column, row - 1, dice(4)), n + 1),
            6 => format!("=Two!{}+{n}", name(dice(3), dice(400), dice(4))),
            7 => format!("=SUM(rates)*{}", dice(50)),
            8 => format!("=MAX($A$1:{})", name(column, row - 1, dice(4))),
            _ => dice(1000).to_string(),
        };
        b.enter(At { sheet: 0, column, row }, &text).unwrap();
    } }
    for row in 0..400 { b.enter(At { sheet: two, column: 0, row }, &row.to_string()).unwrap(); }
    b.compute();
    let all = |b: &Book| [0, two].iter().flat_map(|&sheet| b.held(book::all_of(sheet))).map(|(at, cell)| (at, cell.value)).collect::<Vec<_>>();
    for step in 0..60 {
        let to = if dice(4) == 0 { At { sheet: two, column: dice(3), row: dice(400) } } else { At { sheet: 0, column: dice(8), row: if dice(2) == 0 { dice(3) } else { dice(HIGH as u64) } } };
        b.enter(to, &dice(5000).to_string()).unwrap();
        let before = b.computed;
        b.compute();
        let (again, found) = (b.computed - before, all(&b));
        b.all_wait();
        b.compute();
        assert!(found == all(&b), "{step} {to:?}");
        assert!(again <= WIDE as u64 * HIGH as u64, "{again}");
    }
    // A long row, each cell made from the one before it: found one after another.
    let mut b = Book::new("Sheet1", PLAIN);
    b.enter(at("A1"), "1").unwrap();
    for column in 1..LONG { b.enter(At { sheet: 0, column, row: 0 }, &format!("={}1+1", column_name(column - 1))).unwrap(); }
    for start in 1..30 {
        b.enter(at("A1"), &start.to_string()).unwrap();
        b.compute();
        assert_eq!(*b.value(At { sheet: 0, column: LONG - 1, row: 0 }), Value::Number((LONG - 1 + start) as f64));
    }
}

/// Changes at random: what is computed again is what a book computed from the start has.
#[test]
fn computed_again_is_as_computed_from_the_start() {
    let mut state = 7u64;
    let mut dice = |sides: u64| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state % sides };
    let mut b = Book::new("Sheet1", PLAIN);
    let two = b.add_sheet("Two").unwrap();
    let mut errors = 0;
    for step in 0..4000 {
        let place = |dice: &mut dyn FnMut(u64) -> u64| At { sheet: if dice(4) == 0 { two } else { 0 }, column: dice(5) as u32, row: dice(8) as u32 };
        let to = place(&mut dice);
        let name = |at: At, fixed: u64| format!("{}{}{}{}{}", if at.sheet == two { "Two!" } else { "Sheet1!" }, if fixed & 1 != 0 { "$" } else { "" }, column_name(at.column), if fixed & 2 != 0 { "$" } else { "" }, at.row + 1);
        match dice(12) {
            0..=3 => { let number = dice(100); b.enter(to, &number.to_string()).unwrap(); }
            4..=6 => { let (from, end) = (place(&mut dice), dice(4)); let first = name(from, dice(4)); let last = At { sheet: from.sheet, column: from.column + (end & 1) as u32, row: from.row + (end >> 1) as u32 }; let last = name(last, dice(4)); b.enter(to, &format!("=SUM({first}:{})", last.split('!').nth(1).unwrap())).unwrap(); }
            7 | 8 => { let (one, other) = (place(&mut dice), place(&mut dice)); let text = format!("=IF({}>50,{},{}+1)", name(one, dice(4)), name(other, 0), name(one, 0)); b.enter(to, &text).unwrap(); }
            9 => { let from = place(&mut dice); b.copy(Area { sheet: from.sheet, columns: (from.column, from.column + 1), rows: (from.row, from.row + 2) }, to); }
            10 => { let shift = Shift { sheet: to.sheet, rows: dice(2) == 0, at: dice(6) as u32, count: if dice(2) == 0 { 1 } else { -1 } }; b.shift(shift).unwrap(); }
            _ => b.enter(to, "").unwrap(),
        }
        b.compute();
        if step % 10 != 0 { continue; }
        // The same cells typed into a new book.
        let mut fresh = Book::new("Sheet1", PLAIN);
        fresh.add_sheet("Two").unwrap();
        for &sheet in &[0, two] { for column in 0..12 { for row in 0..30 { let at = At { sheet, column, row }; if b.cell(at).is_some() { fresh.enter(at, &b.typed_text(at)).unwrap(); } } } }
        fresh.compute();
        for &sheet in &[0, two] { for column in 0..12 { for row in 0..30 {
            let at = At { sheet, column, row };
            let (one, other) = (b.value(at), fresh.value(at));
            errors += matches!(one, Value::Error(_)) as u32;
            assert!(one == other, "{step} {at:?} {}: {one:?} {other:?}", b.typed_text(at));
        } } }
    }
    assert!(errors > 100, "circles and lost references were among them: {errors}");
}

/// Any text is a formula or is refused with a place in it.
#[test]
fn any_text_is_read_or_refused() {
    let parts = ["=", "(", ")", "+", "-", "*", "/", "^", "&", "<", ">", "%", "\"", "'", "!", ":", "$", ",", ";", "#", ".", "1", "0", "A1", "B2", "XFD", "SUM(", "IF(", "Sheet1", "TRUE", "E", "e5", " ", "ж", "#N/A", "{", "1048577", "\u{2212}"];
    let mut state = 99u64;
    let mut dice = |sides: usize| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state as usize % sides };
    let mut b = book(&[("A1", "2"), ("B2", "3")]);
    let mut good = 0;
    for _ in 0..200_000 {
        let text: String = (0..1 + dice(9)).map(|_| parts[dice(parts.len())]).collect();
        match b.enter(at("D4"), &format!("={text}")) {
            Ok(()) => { good += 1; let shown = b.typed_text(at("D4")); b.enter(at("D4"), &shown).unwrap_or_else(|wrong| panic!("{text} became {shown}: {wrong:?}")); assert_eq!(b.typed_text(at("D4")), shown, "{text}"); b.compute(); }
            Err(wrong) => assert!(wrong.at <= text.chars().count() + 1, "{text}: {wrong:?}"),
        }
        for format in [&text[..]] { if let Ok(format) = Format::new(format) { for number in [0.0, -1.5, 46380.6, 1e300, 1e-300] { format.show(&Value::Number(number), PLAIN); } } }
    }
    assert!(good > 5000, "{good}");
}

// --- Formats by conditions (259-APP-0296) ---

use rules::{Axis, Bar, Dresser, Has, Kind, Known, Mark, Paint, Rule, Span, Test};
use std::rc::Rc;

fn dressed<T>(book: &Book, cells: &str, get: impl Fn(rules::Dress) -> T) -> Vec<T> {
    let (cells, mut known) = (area(cells), Known::default());
    let mut dresser = Dresser::new(book, cells, 1, &mut known);
    (cells.rows.0..=cells.rows.1).map(|row| get(dresser.at(At { sheet: 0, column: cells.columns.0, row }))).collect()
}
fn formula(text: &str, first: &str, book: &Book) -> Rc<formula::Formula> { Rc::new(formula::Formula::new(text, at(first), book, PLAIN).unwrap()) }
fn ruled(book: &mut Book, rules: Vec<(&str, Kind)>) {
    let rules = rules.into_iter().map(|(cells, kind)| Rc::new(Rule { areas: cells.split(' ').map(area).collect(), kind })).collect();
    book.set_look(0, book::Look { rules, ..Default::default() });
}
fn when(test: Test) -> Kind { Kind::When(test, Rc::new(Paint { bold: Some(true), ..Paint::default() })) }

/// Which cells each condition goes for, as in LibreOffice 24.2.7 but where the documents say otherwise.
#[test]
fn conditions_tell_cells_apart() {
    use formula::Operator as O;
    let mut book = book(&[("A1", "5"), ("A2", "-2"), ("A3", "2.5"), ("A4", "Alpha"), ("A5", "alphabet"), ("A7", "5"), ("A8", "=1/0"), ("A9", "TRUE"), ("A10", "10"), ("B1", "5"), ("B2", "al"), ("B3", "=1/0")]);
    // A text and a number are in no order; an empty cell is 0 or no text, and a truth value 1 or 0.
    let mut check = |test: Test, goes: &str| {
        ruled(&mut book, vec![("A1:A10", when(test.clone()))]);
        let rows: Vec<String> = dressed(&book, "A1:A10", |dress| dress.paint.is_some()).iter().enumerate().filter(|(_, goes)| **goes).map(|(row, _)| (row + 1).to_string()).collect();
        assert_eq!(rows.join(" "), goes, "{test:?}");
    };
    let plain = Book::new("Sheet1", PLAIN);
    let f = |text: &str| formula(text, "A1", &plain);
    for (operator, value, goes) in [
        (O::Same, "5", "1 7"), (O::Same, "$B$1", "1 7"), (O::Same, "\"ALPHA\"", "4"), (O::Other, "5", "2 3 4 5 6 9 10"), (O::More, "2.5", "1 7 10"), (O::MoreOrSame, "2.5", "1 3 7 10"), (O::Less, "2.5", "2 6 9"), (O::LessOrSame, "B1", "1 6"), (O::More, "\"alpha\"", "5"),
        (O::Same, "$B$3", ""),
    ] { check(Test::Compare(operator, f(value)), goes); }
    check(Test::Between(true, f("-2"), f("5")), "1 2 3 6 7 9");
    check(Test::Between(true, f("5"), f("-2")), "1 2 3 6 7 9");
    check(Test::Between(false, f("-2"), f("5")), "10");
    for (value, goes) in [("A1>2", "1 3 4 5 7 9 10"), ("$A1=$A$1", "1 7"), ("ISTEXT(A1)", "4 5"), ("A1", "1 2 3 7 9 10"), ("A2=5", "6"), ("ROW()=3", "3")] { check(Test::Formula(f(value)), goes); }
    for (has, value, goes) in [(Has::Within, "\"PH\"", "4 5"), (Has::Not, "$B$2", "1 2 3 6 7 9 10"), (Has::Begins, "$B$2", "4 5"), (Has::Ends, "\"bet\"", "5"), (Has::Within, "\"5\"", "1 3 7"), (Has::Within, "$B$3", "")] { check(Test::Text(has, f(value)), goes); }
    check(Test::Repeated(true), "1 7");
    check(Test::Repeated(false), "2 3 4 5 9 10");
    for (largest, share, count, goes) in [(true, false, "1", "10"), (true, false, "2", "1 7 10"), (false, false, "2", "2 9"), (true, true, "40", "1 7 10"), (false, true, "17", "2"), (false, true, "16", ""), (true, false, "0", ""), (false, false, "99", "1 2 3 7 9 10"), (true, false, "\"x\"", "")] { check(Test::Among { largest, share, count: f(count) }, goes); }
    for (above, same, goes) in [(true, false, "1 7 10"), (false, false, "2 3 9"), (true, true, "1 7 10"), (false, true, "2 3 9")] { check(Test::Average { above, same }, goes); }
    check(Test::Error(true), "8");
    check(Test::Error(false), "1 2 3 4 5 6 7 9 10");

    // Days: 2026-12-24 is a Thursday, and weeks begin on Sundays.
    let mut book = Book::new("Sheet1", PLAIN);
    let days = ["2025-12-24", "2026-11-30", "2026-12-13", "2026-12-17", "2026-12-18", "2026-12-19", "2026-12-20", "2026-12-23", "2026-12-24 18:30", "2026-12-25", "2026-12-26", "2026-12-27", "2027-01-02", "2027-01-03", "2027-01-31", "2027-02-01", "text"];
    for (row, day) in days.iter().enumerate() { book.enter(at(&format!("A{}", row + 1)), day).unwrap(); }
    book.refresh(46380.75);
    book.compute();
    for (span, goes) in [
        (Span::Yesterday, "8"), (Span::Today, "9"), (Span::Tomorrow, "10"), (Span::Last7, "5 6 7 8 9"), (Span::LastWeek, "3 4 5 6"), (Span::ThisWeek, "7 8 9 10 11"), (Span::NextWeek, "12 13"), (Span::LastMonth, "2"), (Span::ThisMonth, "3 4 5 6 7 8 9 10 11 12"), (Span::NextMonth, "13 14 15"),
        (Span::LastYear, "1"), (Span::ThisYear, "2 3 4 5 6 7 8 9 10 11 12"), (Span::NextYear, "13 14 15 16"),
    ] {
        ruled(&mut book, vec![("A1:A18", when(Test::Day(span)))]);
        let rows: Vec<String> = dressed(&book, "A1:A18", |dress| dress.paint.is_some()).iter().enumerate().filter(|(_, goes)| **goes).map(|(row, _)| (row + 1).to_string()).collect();
        assert_eq!(rows.join(" "), goes, "{span:?}");
    }
}

/// Of the rules for a cell the first that goes gives its look, one of the others a colour, a bar and a sign.
#[test]
fn colours_bars_and_signs() {
    let mut book = book(&[("A1", "-10"), ("A2", "0"), ("A3", "10"), ("A4", "30"), ("A5", "text"), ("B1", "20")]);
    let paint = |name: &str| Rc::new(Paint { name: name.into(), ..Paint::default() });
    let f = |text: &str| formula(text, "A1", &Book::new("Sheet1", PLAIN));
    let more = |value: &str, name: &str| Kind::When(Test::Compare(formula::Operator::More, f(value)), paint(name));
    ruled(&mut book, vec![("A2:A9", more("5", "first")), ("A1:A9", more("-20", "second")), ("A1:A9", Kind::Scale(vec![(Mark::Least, 0), (Mark::Most, 0x28282F)])), ("A1:A9", Kind::Signs { set: "3Arrows".into(), marks: vec![Mark::Percent(0.0), Mark::Number(5.0), Mark::Formula(f("$B$1"))], alone: false, reversed: false })]);
    assert_eq!(dressed(&book, "A1:A6", |dress| dress.paint.map_or(String::new(), |paint| paint.name.to_string())), ["second", "second", "first", "first", "", "second"]);
    assert_eq!(dressed(&book, "A1:A6", |dress| dress.ground), [Some(0), Some(0x0A0A0B), Some(0x141417), Some(0x28282F), None, None]);
    assert_eq!(dressed(&book, "A1:A6", |dress| dress.sign.map(|(sign, _)| sign)), [Some('▼'), Some('▼'), Some('►'), Some('▲'), None, None]);
    // Three colours, and marks that are formulas and shares of 100.
    let grey = |ground: Option<u32>| ground.map(|ground| ground & 0xFF);
    for (marks, colours) in [
        (vec![(Mark::Least, 0), (Mark::Percentile(50.0), 100), (Mark::Most, 200)], [Some(0), Some(66), Some(120), Some(200)]),
        (vec![(Mark::Number(0.0), 10), (Mark::Formula(f("$B$1")), 210)], [Some(10), Some(10), Some(110), Some(210)]),
        (vec![(Mark::Percent(50.0), 0), (Mark::Percent(100.0), 200)], [Some(0), Some(0), Some(0), Some(200)]),
        // One that goes down is of no colour.
        (vec![(Mark::Most, 0), (Mark::Least, 200)], [None; 4]),
    ] {
        ruled(&mut book, vec![("A1:A5", Kind::Scale(marks.clone()))]);
        assert_eq!(dressed(&book, "A1:A4", |dress| grey(dress.ground)), colours, "{marks:?}");
    }
    // Bars from 0 to both sides, from the middle, and from the left.
    let bar = |axis: Axis| Bar { from: Mark::Least, to: Mark::Most, ink: 1, below: 2, shortest: 0.0, longest: 1.0, axis, alone: true, kept: Vec::new() };
    for (kind, bars) in [
        (bar(Axis::Zero), [Some((0.0, 0.25, 2)), None, Some((0.25, 0.5, 1)), Some((0.25, 1.0, 1))]),
        (bar(Axis::Middle), [Some((0.5 - 1.0 / 6.0, 0.5, 2)), None, Some((0.5, 0.5 + 1.0 / 6.0, 1)), Some((0.5, 1.0, 1))]),
        (Bar { shortest: 0.1, longest: 0.9, ..bar(Axis::None) }, [Some((0.0, 0.1, 2)), Some((0.0, 0.3, 1)), Some((0.0, 0.5, 1)), Some((0.0, 0.9, 1))]),
        (Bar { from: Mark::Number(0.0), to: Mark::Number(20.0), ..bar(Axis::Zero) }, [None, None, Some((0.0, 0.5, 1)), Some((0.0, 1.0, 1))]),
    ] {
        ruled(&mut book, vec![("A1:A5", Kind::Bar(kind.clone()))]);
        let round = |(from, to, ink): (f64, f64, u32)| ((from * 1e9).round(), (to * 1e9).round(), ink);
        assert_eq!(dressed(&book, "A1:A4", |dress| dress.bar.filter(|(from, to, _)| from < to).map(round)), bars.map(|bar| bar.map(round)), "{kind:?}");
        assert_eq!(dressed(&book, "A3:A5", |dress| dress.alone), [true, true, false]);
    }
}

/// Areas put apart and joined have the places they had, each once.
#[test]
fn areas_are_put_apart() {
    let mut state = 11u64;
    let mut dice = |sides: u32| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; (state >> 9) as u32 % sides };
    for _ in 0..3000 {
        let areas: Vec<Area> = (0..1 + dice(7)).map(|_| { let (column, row) = (dice(9), dice(9)); Area { sheet: 0, columns: (column, column + dice(5)), rows: (row, row + dice(5)) } }).collect();
        let parts = rules::apart(areas.clone());
        for column in 0..14 { for row in 0..14 {
            let at = At { sheet: 0, column, row };
            assert_eq!(parts.iter().filter(|area| area.has(at)).count(), areas.iter().any(|area| area.has(at)) as usize, "{areas:?} {parts:?}");
        } }
        assert!(rules::apart(parts.clone()).len() <= parts.len());
    }
}

#[test]
fn a_column_is_as_a_map_of_its_rows() {
    use column::{Column, MOST};
    use std::collections::BTreeMap;
    let cell = |n: u32| book::Cell { value: Value::Number(n as f64), formula: None, style: 0, state: book::State::Done };
    let same = |column: &Column, map: &BTreeMap<u32, u32>, what: &str| {
        column.check();
        assert!(column.iter().map(|(&row, cell)| (row, cell.value.clone())).eq(map.iter().map(|(&row, &n)| (row, Value::Number(n as f64)))), "{what}");
        assert_eq!((column.len(), column.last(), column.is_empty()), (map.len(), map.keys().next_back().copied(), map.is_empty()), "{what}");
    };
    let mut lot = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |below: u32| { lot ^= lot << 13; lot ^= lot >> 7; lot ^= lot << 17; (lot >> 20) as u32 % below };
    for round in 0..12 {
        let (mut column, mut map) = (Column::new(), BTreeMap::new());
        for step in 0..60 {
            let (from, many) = (next(60_000), [1, 40, 3000, 20_000][next(4) as usize]);
            match next(9) {
                0 | 1 => for row in from..from + many { column.insert(row, cell(step)); map.insert(row, step); },
                2 => for row in (from..from + many).rev() { column.insert(row, cell(step)); map.insert(row, step); },
                3 => for _ in 0..many { let row = next(80_000); column.insert(row, cell(step)); map.insert(row, step); },
                4 => for row in from..from + many { column.remove(row); map.remove(&row); },
                5 => for row in (from..from + many).rev() { column.remove(row); map.remove(&row); },
                6 => { column.shift(from, many as i32); map = map.into_iter().map(|(row, n)| (if row >= from { row + many } else { row }, n)).collect(); }
                7 => { column.shift(from, -(many as i32)); map = map.into_iter().filter(|(row, _)| !(from..from + many).contains(row)).map(|(row, n)| (if row >= from { row - many } else { row }, n)).collect(); }
                _ => { for (_, cell) in column.range_mut(from..=from + many) { cell.value = Value::Number(step as f64 + 100.0); } for (_, n) in map.range_mut(from..=from + many) { *n = step + 100; } }
            }
            same(&column, &map, &format!("round {round}, step {step}"));
            for _ in 0..20 {
                let (from, to) = (next(90_000), next(90_000));
                if from <= to { assert!(column.range(from..=to).map(|(row, _)| row).eq(map.range(from..=to).map(|(row, _)| row))); assert!(column.range(from..=to).rev().map(|(row, _)| row).eq(map.range(from..=to).rev().map(|(row, _)| row))); }
                assert_eq!((column.get(from).is_some(), column.get_mut(from).is_some()), (map.contains_key(&from), map.contains_key(&from)));
            }
        }
    }
    // Rows one after another fill their parts, at the end of a column and in a gap of it.
    let mut column = Column::new();
    for row in 0..100_000 { column.insert(row, cell(0)); }
    assert_eq!(column.parts(), 100_000usize.div_ceil(MOST));
    column.shift(50_000, 100_000);
    for row in 50_000..150_000 { column.insert(row, cell(1)); }
    assert!(column.len() == 200_000 && column.parts() <= 200_000usize.div_ceil(MOST) + 2, "{} parts", column.parts());
    for row in (0..200_000).rev() { column.remove(row); }
    assert!(column.is_empty() && column.last().is_none() && column.range(0..=9).next().is_none());
}
