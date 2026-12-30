//! `calc` without a screen (259-APP-0298): what a script asks of a book, and the book as a file of another kind.
//!
//! The word `--line` is what runs a program here without a screen (`REQUEST_LINE`). The file comes before it, as the
//! launcher lends the directory of the first word.
use crate::book::Book;
use crate::chart::{self, Data};
use crate::charting;
use crate::chooser::{join, parent, same};
use crate::charset::{self, Charset};
use crate::csv::{self, Manner, Reading};
use crate::files::{self, Kind};
use crate::formula::{read_range, At};
use crate::value::{Error, Locale, Value};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// What is asked of the book.
#[derive(Clone, Debug, PartialEq)]
pub enum What { /** Values of cells, ranges, names and formulas. */ Values(Vec<String>), /** The names of its sheets. */ Sheets, /** A sheet as text, printed. */ Print(Manner), /** The names of the sheets' charts, and one of them as bars of text. */ Charts, Chart(String), /** The book in a file of its own, of the kind its name says. */ Save(String, Kind) }
#[derive(Clone, Debug, PartialEq)]
pub struct Job { pub file: String, /** The sheet for what names none; the first one otherwise. */ pub sheet: Option<String>, pub what: What, /** What is said of a text. */ pub reading: Reading }

pub const USAGE: &str = "calc FILE --line [--sheet NAME] [--separator tab|semicolon|comma|bar|space|SIGN] [--encoding NAME] [--decimal point|comma] [--dates month|day] CELL | RANGE | NAME | \"=FORMULA\" … | --sheets | --charts | --chart NAME | --to csv | --to tsv | --to FILE";

/// The words of a line: those in double quotes keep their spaces, a sheet's name in single ones too, and what begins with
/// `=` goes on to the end.
fn words(line: &str) -> Result<Vec<String>, &'static str> {
    let mut words = Vec::new();
    let mut left = line.trim_start();
    while let Some(first) = left.chars().next() {
        let mut word = String::new();
        if first == '=' { words.push(String::from(left.trim_end())); break; }
        if first == '"' {
            left = &left[1..];
            loop {
                let Some(at) = left.find('"') else { return Err("a \" is not closed") };
                word += &left[..at];
                left = &left[at + 1..];
                match left.strip_prefix('"') { Some(rest) => { word.push('"'); left = rest; } None => break }
            }
        } else {
            let mut within = false;
            let end = left.find(|c: char| { if c == '\'' { within = !within; } c.is_whitespace() && !within }).unwrap_or(left.len());
            if within { return Err("a ' is not closed"); }
            word += &left[..end];
            left = &left[end..];
        }
        words.push(word);
        left = left.trim_start();
    }
    Ok(words)
}

/// What the arguments ask for; None without `--line`: the program has a screen then.
pub fn read(arguments: &str) -> Option<Result<Job, String>> {
    let at = arguments.match_indices("--line").map(|(at, _)| at).find(|&at| arguments[..at].chars().next_back().is_none_or(char::is_whitespace) && arguments[at + 6..].chars().next().is_none_or(char::is_whitespace))?;
    Some(asked(arguments[..at].trim(), &arguments[at + 6..]))
}

fn asked(file: &str, line: &str) -> Result<Job, String> {
    let usage = |why: &str| Err(format!("{} (usage: {})", why, USAGE));
    if file.is_empty() || file.ends_with('/') { return usage("the file comes before --line"); }
    let words = match words(line) { Ok(words) => words, Err(why) => return usage(why) };
    let (mut sheet, mut what, mut values, mut reading) = (None, None, Vec::new(), Reading::default());
    let mut words = words.into_iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--sheet" => match words.next() { Some(name) if sheet.is_none() => sheet = Some(name), _ => return usage("--sheet takes one name") },
            "--separator" => match words.next().as_deref().and_then(sign) { Some(sign) if reading.separator.is_none() => reading.separator = Some(sign), _ => return usage("--separator takes tab, semicolon, comma, bar, space or one sign") },
            "--encoding" => match words.next().as_deref().and_then(Charset::declared) { Some(charset) if reading.charset.is_none() => reading.charset = Some(charset), _ => return usage(&format!("--encoding takes one of {}", charset::ALL.map(Charset::name).join(", "))) },
            "--decimal" => match words.next().as_deref() { Some(word @ ("point" | "comma")) if reading.comma.is_none() => reading.comma = Some(word == "comma"), _ => return usage("--decimal takes point or comma") },
            "--dates" => match words.next().as_deref() { Some(word @ ("month" | "day")) if reading.day_first.is_none() => reading.day_first = Some(word == "day"), _ => return usage("--dates takes what comes first in 1/2/2026: month or day") },
            "--sheets" if what.is_none() => what = Some(What::Sheets),
            "--charts" if what.is_none() => what = Some(What::Charts),
            "--chart" if what.is_none() => match words.next() { Some(name) => what = Some(What::Chart(name)), None => return usage("--chart takes a chart's name or title") },
            "--to" if what.is_none() => {
                let Some(to) = words.next() else { return usage("--to takes csv, tsv or a file") };
                let manner = Manner { returns: false, ..Manner::of(Locale::default()) };
                what = Some(if to.eq_ignore_ascii_case("csv") { What::Print(manner) } else if to.eq_ignore_ascii_case("tsv") { What::Print(Manner { separator: '\t', ..manner }) } else {
                    let Some(kind) = files::kind_of(&to, Locale::default()) else { return usage("the file's name after --to ends with .ods, .xlsx, .csv or .tsv") };
                    // A bare name is beside the file, which is as far as the program reaches.
                    let dir = parent(file);
                    let to = if to.contains(':') || !dir.is_empty() && !dir.ends_with(':') && to.get(..dir.len()).is_some_and(|start| same(start, dir)) && to[dir.len()..].starts_with('/') { to } else { join(dir, &to) };
                    if same(&to, file) { return usage("--to takes another file than the one that is read"); }
                    What::Save(to, kind)
                });
            }
            option if option.starts_with("--") => return usage(&format!("{} is not known, or not with the rest", option)),
            _ => values.push(word),
        }
    }
    let what = match (what, values.is_empty()) { (Some(what), true) => what, (None, false) => What::Values(values), (Some(_), false) => return usage("values go without --to and --sheets"), (None, true) => return usage("nothing is asked for") };
    Ok(Job { file: String::from(file), sheet, what, reading })
}

// A separator by its name, for a shell to whom some of them say something, or itself.
fn sign(word: &str) -> Option<char> {
    Some(match word { "tab" => '\t', "semicolon" => ';', "comma" => ',', "bar" => '|', "space" => ' ', _ => { let mut signs = word.chars(); let sign = signs.next().filter(|sign| *sign != '"')?; if signs.next().is_some() { return None; } sign } })
}

/// The sheet a job is for.
pub fn sheet_of(book: &Book, name: Option<&str>) -> Result<u32, String> {
    let Some(name) = name else { return Ok(book.sheets()[0]) };
    let alike = |other: &str| other.chars().flat_map(char::to_lowercase).eq(name.chars().flat_map(char::to_lowercase));
    book.sheets().iter().copied().find(|&sheet| book.sheet(sheet).is_some_and(|held| alike(&held.name))).ok_or_else(|| format!("there is no sheet {}", name))
}

/// The charts, one on a line: the sheet, the name, the kind and the title.
pub fn charts(book: &Book, only: Option<u32>) -> String {
    let mut text = String::new();
    for sheet in book.sheets().iter().filter(|&&sheet| only.is_none_or(|only| only == sheet)).filter_map(|&sheet| book.sheet(sheet)) {
        for chart in &sheet.look.charts { text += &[&sheet.name, &chart.name, charting::kind(chart), &chart.title].map(|word| word.replace(['\t', '\n'], " ")).join("\t"); text.push('\n'); }
    }
    text
}
/// A chart as bars of text, by its name or its title.
pub fn chart(book: &Book, only: Option<u32>, name: &str) -> Result<String, String> {
    let sheets = book.sheets().iter().filter(|&&sheet| only.is_none_or(|only| only == sheet));
    let charts: Vec<_> = sheets.filter_map(|&sheet| book.sheet(sheet)).flat_map(|sheet| &sheet.look.charts).collect();
    let found = charts.iter().find(|chart| chart.name.eq_ignore_ascii_case(name)).or_else(|| charts.iter().find(|chart| chart.title.to_lowercase() == name.to_lowercase())).ok_or_else(|| format!("there is no chart {}", name))?;
    Ok(chart::text(found, &Data::of(found, book), 78).join("\n") + "\n")
}
/// The names of the sheets, a line each.
pub fn sheets(book: &Book) -> String { book.sheets().iter().filter_map(|&sheet| book.sheet(sheet)).fold(String::new(), |all, sheet| all + &sheet.name + "\n") }

/// What each of `asked` is, a line for each row of cells with tabs between them; and whether an error is among them.
pub fn values(book: &mut Book, sheet: u32, asked: &[String]) -> Result<(String, bool), String> {
    let (mut text, mut failed) = (String::new(), false);
    let at = At { sheet, column: 0, row: 0 };
    let mut add = |text: &mut String, value: &Value, is_date| {
        failed |= matches!(value, Value::Error(_));
        text.extend(csv::plain(value, is_date, Locale::default()).chars().map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c }));
    };
    for asked in asked {
        if asked.starts_with('=') {
            let (value, is_date) = book.answer(asked, at).map_err(|wrong| format!("{}: {}, at sign {}", asked, wrong.why, wrong.at + 1))?;
            add(&mut text, &value, is_date);
            text.push('\n');
            continue;
        }
        let area = match read_range(asked, at, book) {
            Some(area) => area,
            None => match book.named(asked) { Ok(area) => area, Err(Error::Name) => return Err(format!("{} is no cell, range or name", asked)), Err(error) => return Err(format!("{} names nothing: {}", asked, error.name())) },
        };
        let used = book.sheet(area.sheet).map_or((0, 0), |sheet| sheet.used());
        // Up to the last cells there are, and one line at least.
        let (last_column, last_row) = (area.columns.1.min(used.0.max(area.columns.0 + 1) - 1), area.rows.1.min(used.1.max(area.rows.0 + 1) - 1));
        for row in area.rows.0..=last_row {
            for column in area.columns.0..=last_column {
                if column > area.columns.0 { text.push('\t'); }
                let at = At { sheet: area.sheet, column, row };
                add(&mut text, book.value(at), book.style(at).is_date());
            }
            text.push('\n');
        }
    }
    Ok((text, failed))
}
