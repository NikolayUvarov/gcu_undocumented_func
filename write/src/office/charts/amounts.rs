//! Numbers as the formats of a workbook write them (ISO/IEC 29500-1, 18.8.31), as far as charts need it (000-APP-0413).
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::outline::floor;

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Saturday", "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday"];

/// A number without a format: ten digits at most, and no end that says nothing.
pub fn plain(value: f64) -> String {
    let size = value.abs();
    if size == 0.0 || !value.is_finite() { return "0".into(); }
    if !(1e-9..1e15).contains(&size) { return format!("{value:.2e}").replace('e', "E"); }
    let (mut before, mut one) = (1, 10.0); while one <= size { before += 1; one *= 10.0; }
    let (mut small, mut one) = (0, 1.0); while one > size { small += 1; one /= 10.0; }
    let places = if small > 0 { (9 + small).min(18) } else { 10usize.saturating_sub(before) };
    let text = format!("{value:.places$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    if text.trim_start_matches('-').chars().all(|c| matches!(c, '0' | '.')) { "0".into() } else { text.into() }
}

#[derive(Debug, PartialEq)]
enum Piece { Text(String), General, Digits(String), Times(char, usize), Noon, Share }

// The parts of one way of writing, and for which numbers it is, if it says so.
type Way = (Option<(String, f64)>, Vec<Piece>);
fn ways(says: &str) -> Vec<Way> {
    let mut all: Vec<Way> = alloc::vec![(None, Vec::new())];
    let mut signs = says.chars().peekable();
    fn text(way: &mut Way, c: char) { if let Some(Piece::Text(text)) = way.1.last_mut() { text.push(c); } else { way.1.push(Piece::Text(String::from(c))); } }
    while let Some(c) = signs.next() {
        if c == ';' { all.push((None, Vec::new())); continue; }
        let Some(way) = all.last_mut() else { break };
        match c {
            '"' => for c in signs.by_ref().take_while(|c| *c != '"') { text(way, c); },
            '\\' => if let Some(c) = signs.next() { text(way, c); },
            '_' => { signs.next(); text(way, ' '); }
            '*' => { signs.next(); }
            '[' => {
                let inner: String = signs.by_ref().take_while(|c| *c != ']').collect();
                if let Some(money) = inner.strip_prefix('$') { for c in money.split('-').next().unwrap_or("").chars() { text(way, c); } }
                else if inner.starts_with(['<', '>', '=']) { let sign = inner.trim_start_matches(['<', '>', '=']); way.0 = sign.trim().parse().ok().map(|n| (inner[..inner.len() - sign.len()].into(), n)); }
                else if matches!(inner.as_str(), "h" | "hh" | "m" | "mm" | "s" | "ss") { way.1.push(Piece::Times(inner.chars().next().unwrap_or('h'), inner.len())); }
            }
            '0' | '#' | '?' | '.' | ',' | 'E' | 'e' => match way.1.last_mut() {
                // So many digits after a power of ten, and a sign before them.
                Some(Piece::Digits(digits)) => { digits.push(c); if matches!(c, 'E' | 'e') { if let Some(sign) = signs.next_if(|c| matches!(c, '+' | '-')) { digits.push(sign); } } }
                _ if matches!(c, '0' | '#' | '?') || c == '.' && signs.peek().is_some_and(|c| matches!(c, '0' | '#')) => way.1.push(Piece::Digits(String::from(c))),
                _ => text(way, c),
            },
            'G' | 'g' if signs.clone().take(6).collect::<String>().eq_ignore_ascii_case("eneral") => { for _ in 0..6 { signs.next(); } way.1.push(Piece::General); }
            'A' | 'a' if signs.clone().take(4).collect::<String>().eq_ignore_ascii_case("m/pm") => { for _ in 0..4 { signs.next(); } way.1.push(Piece::Noon); }
            'y' | 'Y' | 'm' | 'M' | 'd' | 'D' | 'h' | 'H' | 's' | 'S' => {
                let c = c.to_ascii_lowercase();
                let mut count = 1; while signs.next_if(|other| other.to_ascii_lowercase() == c).is_some() { count += 1; }
                way.1.push(Piece::Times(c, count));
            }
            '@' => way.1.push(Piece::General),
            '%' => way.1.push(Piece::Share),
            _ => text(way, c),
        }
    }
    all
}

/// A day of a workbook as its year, month and day.
pub fn day(number: i64) -> (i64, usize, i64) {
    // Days from the first of March of the year 0 on. A workbook has a 29 February 1900, which there was not: the days before it are one less.
    let days = number + 693_899 + i64::from(number < 60);
    let (era, of) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let years = (of - of / 1460 + of / 36_524 - of / 146_096) / 365;
    let rest = of - (365 * years + years / 4 - years / 100);
    let month = (5 * rest + 2) / 153;
    (years + era * 400 + i64::from(month >= 10), ((month + 2) % 12) as usize, rest - (153 * month + 2) / 5 + 1)
}

fn digits(mut value: f64, says: &str) -> String {
    let (says, power) = match says.find(['E', 'e']) { Some(at) => (&says[..at], Some(&says[at + 1..])), None => (says, None) };
    let cut = says.trim_end_matches(',');
    value = value.clamp(-1e300, 1e300);
    for _ in cut.len()..says.len() { value /= 1000.0; }
    let (before, after) = cut.split_once('.').unwrap_or((cut, ""));
    let after: String = after.chars().filter(|c| *c != ',').collect();
    let least = before.chars().filter(|c| *c == '0').count();
    let mut tens = 0;
    if power.is_some() && value != 0.0 { while value.abs() >= 10.0 { value /= 10.0; tens += 1; } while value.abs() < 1.0 { value *= 10.0; tens -= 1; } }
    // A half goes up, as of a number of fifteen digits.
    let text = format!("{:.*}", after.len().min(18), value.abs() * (1.0 + 1e-15));
    let (whole, mut part) = text.split_once('.').unwrap_or((&text, ""));
    // What is said by `#` is written where it says something.
    let fixed = after.trim_end_matches(['#', '?']).len();
    while part.len() > fixed && part.ends_with('0') { part = &part[..part.len() - 1]; }
    let whole = if whole == "0" && least == 0 && !part.is_empty() { "" } else { whole };
    let whole = format!("{}{whole}", "0".repeat(least.saturating_sub(whole.len())));
    let mut out = String::new();
    for (nth, c) in whole.chars().enumerate() { if before.contains(',') && nth > 0 && (whole.len() - nth) % 3 == 0 { out.push(','); } out.push(c); }
    if cut.contains('.') { out.push('.'); out.push_str(part); }
    if let Some(power) = power { out.push_str(&format!("E{}{:0>2$}", if tens < 0 { "-" } else if power.starts_with('+') { "+" } else { "" }, i32::abs(tens), power.trim_start_matches(['+', '-']).len())); }
    out
}

/// A number in a format.
pub fn written(value: f64, says: &str) -> String {
    let value = if value.is_finite() { value } else { 0.0 };
    let all = ways(says);
    let fits = |(sign, than): &(String, f64)| match sign.as_str() { "<" => value < *than, "<=" => value <= *than, ">" => value > *than, ">=" => value >= *than, "<>" => value != *than, _ => value == *than };
    let said = all.iter().any(|way| way.0.is_some());
    let nth = if said { all.iter().position(|way| way.0.as_ref().is_none_or(fits)).unwrap_or(0) } else if value < 0.0 && all.len() > 1 { 1 } else if value == 0.0 && all.len() > 2 { 2 } else { 0 };
    let pieces = &all[nth].1;
    // A way of their own for those below nothing has its sign in it.
    let minus = value < 0.0 && (nth != 1 || said);
    let times = pieces.iter().any(|piece| matches!(piece, Piece::Times(..)));
    if pieces.is_empty() { return if says.is_empty() { plain(value) } else { String::new() }; }
    let parts = pieces.iter().filter(|piece| **piece == Piece::Share).count();
    let mut value = if times { value.max(0.0) } else { value };
    for _ in 0..parts { value *= 100.0; }
    let days = value.clamp(-1e9, 1e9);
    let seconds = floor((days - floor(days)) * 86_400.0 + 0.5) as i64;
    let (serial, seconds) = (floor(days) as i64 + seconds / 86_400, seconds % 86_400);
    let ((year, month, date), hour) = (day(serial), seconds / 3600);
    let noon = pieces.contains(&Piece::Noon);
    let mut out = String::new();
    for (nth, piece) in pieces.iter().enumerate() {
        let near = |mut all: alloc::boxed::Box<dyn Iterator<Item = &Piece> + '_>| all.find_map(|piece| if let Piece::Times(c, _) = piece { Some(*c) } else { None });
        match piece {
            Piece::Text(text) => out.push_str(text),
            Piece::General => out.push_str(&plain(if minus { -value } else { value })),
            Piece::Digits(says) => out.push_str(&digits(value, says)),
            Piece::Share => out.push('%'),
            Piece::Noon => out.push_str(if hour < 12 { "AM" } else { "PM" }),
            Piece::Times(c, count) => {
                let minutes = *c == 'm' && (near(alloc::boxed::Box::new(pieces[..nth].iter().rev())) == Some('h') || near(alloc::boxed::Box::new(pieces[nth + 1..].iter())) == Some('s'));
                let number = match c { 'h' if noon => (hour + 11) % 12 + 1, 'h' => hour, 's' => seconds % 60, 'm' if minutes => seconds / 60 % 60, 'm' => month as i64 + 1, 'd' => date, _ => if *count > 2 { year } else { year % 100 } };
                match (c, count) {
                    ('m', 3) if !minutes => out.push_str(&MONTHS[month][..3]),
                    ('m', 4) if !minutes => out.push_str(MONTHS[month]),
                    ('m', 5) if !minutes => out.push_str(&MONTHS[month][..1]),
                    ('d', 3) => out.push_str(&DAYS[serial.rem_euclid(7) as usize][..3]),
                    ('d', 4..) => out.push_str(DAYS[serial.rem_euclid(7) as usize]),
                    ('y', _) => out.push_str(&format!("{number:02}")),
                    (_, 1) => out.push_str(&format!("{number}")),
                    _ => out.push_str(&format!("{number:02}")),
                }
            }
        }
    }
    // Of what is nothing once it is rounded there is no sign.
    if minus && !times && out.chars().any(|c| matches!(c, '1'..='9')) { out.insert(0, '-'); }
    out
}
