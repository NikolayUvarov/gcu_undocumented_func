//! Where a tab leads to (258-APP-0361): the stops a paragraph has of its own, from where its text begins in its list, quote or
//! cell, and the ones that stand behind them at equal distances. No system calls: tested on the host by tests/write_stops.rs.
use crate::attributes::tenths;
use crate::doc::{Kind, Paragraph};
use crate::styles::from_millimetres;
use crate::paper::millimetres;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// What of the words behind the tab stands at the stop: their beginning, their middle, their end, or the point in a number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side { #[default] Left, Middle, Right, Point }
/// What fills the way to it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lead { #[default] None, Dots, Dashes, Line, Middle }
/// One stop; `at`: in tenths of a millimetre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stop { pub at: i16, pub side: Side, pub lead: Lead }
/// Those of a paragraph from left to right, one at a place; none: only those at equal distances. A paragraph has a word for them.
pub type Stops = Option<Rc<Vec<Stop>>>;

/// How far a stop may be, and how many a paragraph has.
pub const AT: core::ops::RangeInclusive<i16> = 1..=5000;
pub const MOST: usize = 64;
/// How far those stand from one another that no paragraph says, and how far in a new document.
pub const STEP: core::ops::RangeInclusive<u16> = 10..=2000;
pub const USUAL: u16 = 125;

/// All of them, in the order they have as numbers.
pub const SIDES: [Side; 4] = [Side::Left, Side::Middle, Side::Right, Side::Point];
pub const LEADS: [Lead; 5] = [Lead::None, Lead::Dots, Lead::Dashes, Lead::Line, Lead::Middle];

/// Their names in a file, and those people may type.
const NAMED: [(Side, &str, &[&str]); 4] = [(Side::Left, "left", &["l"]), (Side::Middle, "center", &["middle", "centre", "m", "c"]), (Side::Right, "right", &["r"]), (Side::Point, "decimal", &["point", "number"])];
const LED: [(Lead, &str, &[&str]); 4] = [(Lead::Dots, "dots", &[".", "...", "dotted"]), (Lead::Dashes, "dashes", &["-", "---", "dashed"]), (Lead::Line, "line", &["_", "___"]), (Lead::Middle, "middots", &["·", "···"])];
/// What each is made of.
impl Lead { pub fn sign(self) -> Option<char> { match self { Lead::None => None, Lead::Dots => Some('.'), Lead::Dashes => Some('-'), Lead::Line => Some('_'), Lead::Middle => Some('·') } } }

/// Whether a paragraph can have any.
pub fn takes(paragraph: &Paragraph) -> bool { !matches!(paragraph.kind, Kind::Code | Kind::Rule | Kind::Html | Kind::Matter | Kind::Kept) }
/// Where a tab leads that says it itself, as Word has them in feet (ECMA-376-1, 17.3.3.23): to the left, the middle or the right
/// of the text's room, whatever stops there are.
pub fn led(file: &str) -> Option<(Side, Lead)> {
    let says = |name: &str| { let from = file.find(&format!("w:{name}=\""))? + name.len() + 4; file[from..].split('"').next() };
    let lead = match says("leader") { Some("dot") => Lead::Dots, Some("hyphen") => Lead::Dashes, Some("underscore") => Lead::Line, Some("middleDot") => Lead::Middle, _ => Lead::None };
    Some((match says("alignment").filter(|_| file.starts_with("<w:ptab"))? { "center" => Side::Middle, "right" => Side::Right, _ => Side::Left }, lead))
}
/// Those a paragraph has.
pub fn of(paragraph: &Paragraph) -> &[Stop] { if takes(paragraph) { all(&paragraph.stops) } else { &[] } }
pub fn all(stops: &Stops) -> &[Stop] { stops.as_deref().map_or(&[], Vec::as_slice) }
/// In the one form there is: what a page has no place for is left out, and of two at one place the last.
pub fn sound(mut all: Vec<Stop>) -> Stops {
    all.retain(|stop| AT.contains(&stop.at));
    all.sort_by_key(|stop| stop.at);
    all.dedup_by(|next, before| next.at == before.at && { *before = *next; true });
    all.truncate(MOST);
    if all.is_empty() { None } else { Some(Rc::new(all)) }
}
/// The same ones from another place.
pub fn shifted(stops: &[Stop], by: i16) -> Vec<Stop> { stops.iter().map(|stop| Stop { at: stop.at.saturating_add(by), ..*stop }).collect() }
/// Whether two paragraphs are the same in them: `mine` says nothing of those of its style where it has no tab that would go there.
pub fn alike(mine: &Paragraph, other: &Paragraph) -> bool { let own = of(mine); own == of(other) || own.is_empty() && !mine.text().contains('\t') }

/// As a file has them: `25mm,80mm:center,160mm:right:dots`.
pub fn written(stops: &[Stop]) -> String {
    let mut out = String::new();
    for stop in stops {
        if !out.is_empty() { out.push(','); }
        out.push_str(&format!("{}mm", millimetres(stop.at as u16)));
        for name in names(stop) { out.push(':'); out.push_str(name); }
    }
    out
}
// What is said of one beside its place: nothing of one that words begin at and nothing leads to.
fn names(stop: &Stop) -> impl Iterator<Item = &'static str> {
    let side = NAMED.iter().find(|(side, ..)| *side == stop.side && *side != Side::Left).map(|(_, name, _)| *name);
    side.into_iter().chain(LED.iter().find(|(lead, ..)| *lead == stop.lead).map(|(_, name, _)| *name))
}
/// The same read; none if it is no such.
pub fn read(text: &str) -> Option<Stops> {
    let all = text.split(',').map(|one| {
        let mut words = one.split(':');
        let mut stop = Stop { at: i16::try_from(tenths(words.next()?.strip_suffix("mm")?)?).ok().filter(|at| AT.contains(at))?, ..Stop::default() };
        for word in words { if !say(&mut stop, word, false) { return None; } }
        Some(stop)
    }).collect::<Option<Vec<Stop>>>()?;
    if all.len() > MOST { return None; }
    Some(sound(all))
}
fn say(stop: &mut Stop, word: &str, people: bool) -> bool {
    let is = |name: &str, others: &[&str]| name == word || people && others.contains(&word);
    if let Some((side, ..)) = NAMED.iter().find(|(_, name, others)| is(name, others)) { stop.side = *side; true }
    else if let Some((lead, ..)) = LED.iter().find(|(_, name, others)| is(name, others)) { stop.lead = *lead; true } else { false }
}

/// For people, and as they type them: `25, 80 middle, 160 right dots`.
pub fn told(stops: &[Stop]) -> String { stops.iter().map(one).collect::<Vec<_>>().join(", ") }
/// One of them.
pub fn one(stop: &Stop) -> String { let mut words = millimetres(stop.at as u16); for name in names(stop) { words.push(' '); words.push_str(if name == "center" { "middle" } else { name }); } words }
/// The same typed; a number begins the next one, and its point may be a comma.
pub fn typed(text: &str) -> Result<Stops, &'static str> {
    let mut all: Vec<Stop> = Vec::new();
    for word in text.split([' ', ';', '\t']).map(|word| word.trim_end_matches(',')).filter(|word| !word.is_empty()) {
        let word = word.to_lowercase();
        let number = word.strip_suffix("mm").unwrap_or(&word);
        if number.starts_with(|c: char| c.is_ascii_digit()) {
            let at = from_millimetres(number).filter(|at| AT.contains(at)).ok_or("A stop is 0.1 to 500 mm from where the text begins")?;
            all.push(Stop { at, ..Stop::default() });
        } else if number.is_empty() {} else if !all.last_mut().is_some_and(|stop| say(stop, &word, true)) { return Err("Such as: 25, 80 middle, 120 decimal, 160 right dots"); }
    }
    if all.len() > MOST { return Err("A paragraph has 64 stops at the most"); }
    Ok(sound(all))
}

/// Where the point of the first number among some letters is, or its end; with no number the end of them all. A point or a comma
/// that comes twice parts thousands, as does the first of the two if both are there.
pub fn point(letters: &[char]) -> usize {
    let digit = |at: usize| letters.get(at).is_some_and(char::is_ascii_digit);
    let Some(from) = (0..letters.len()).find(|&at| digit(at)) else { return letters.len() };
    let (mut at, mut signs) = (from, Vec::new());
    loop {
        while digit(at) { at += 1; }
        match letters.get(at) {
            Some('.' | ',') if digit(at + 1) => signs.push(at),
            // A thousand's.
            Some(' ' | '\u{A0}' | '\u{202F}' | '\'' | '\u{2019}') if digit(at + 1) && digit(at + 2) && digit(at + 3) && !digit(at + 4) && signs.is_empty() => {}
            _ => break,
        }
        at += 1;
    }
    match signs[..] { [one] => one, [.., before, last] if letters[before] != letters[last] => last, _ => at }
}
/// The sign that most numbers of a document have which stand by it.
pub fn sign(all: &[Paragraph]) -> char {
    let mut commas = 0i32;
    for paragraph in all.iter().filter(|paragraph| of(paragraph).iter().any(|stop| stop.side == Side::Point)) {
        for part in paragraph.text().split('\t').skip(1) {
            let letters: Vec<char> = part.chars().take(64).collect();
            match letters.get(point(&letters)) { Some(',') => commas += 1, Some('.') => commas -= 1, _ => {} }
        }
    }
    if commas > 0 { ',' } else { '.' }
}
