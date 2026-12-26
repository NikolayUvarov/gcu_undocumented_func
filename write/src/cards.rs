//! Comments beside the text (258-APP-0346): what stands on the card of each, how it is said when it was written, and where the
//! cards stand so that none covers another. No system calls: tested on the host by tests/write_screen_host.rs.
use crate::doc::*;
use crate::files::When;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::form::wrapped;
use mind::shape::mark;

/// What a row of a card is: who said it and when, what was said, or that there is more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said { Head, Words, More }

/// A row of a card: of which remark, what it is, and its text.
pub type Row = (usize, Said, String);

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// The time now as remarks have it.
pub fn stamp(now: When) -> String { now.map_or(String::new(), |((year, month, day), second)| format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}", second / 3600 % 24, second / 60 % 60, second % 60)) }

/// When something was said, for a person: `2 Jan 2026`, with the time of day if it is to be `long`, and that alone for today.
pub fn date(when: &str, now: When, long: bool) -> String {
    let part = |range: core::ops::Range<usize>| when.get(range).and_then(|text| text.parse::<usize>().ok());
    let (Some(year), Some(month), Some(day), Some(time)) = (part(0..4), part(5..7), part(8..10), when.get(11..16)) else { return String::new() };
    if !long && stamp(now).get(..10) == when.get(..10) { return String::from(time); }
    let day = format!("{day} {} {year}", MONTHS.get(month.wrapping_sub(1)).copied().unwrap_or("?"));
    if long { format!("{day}, {time}") } else { day }
}

/// Who said it, and when.
pub fn head(remark: &Remark, now: When, long: bool) -> String {
    let (who, when) = (if remark.who.trim().is_empty() { "Without a name" } else { remark.who.trim() }, date(&remark.when, now, long));
    if when.is_empty() { shown(who) } else { format!("{}, {when}", shown(who)) }
}

/// What was done to words, by whom and when.
pub fn did(change: &Change, now: When) -> String {
    let one = |hand: &Hand, what: &str| { let (who, when) = (if hand.who.trim().is_empty() { "Somebody" } else { hand.who.trim() }, date(&hand.when, now, false)); if when.is_empty() { format!("{who} {what}") } else { format!("{who} {what}, {when}") } };
    let came = change.came.as_ref().map(|hand| one(hand, if hand.moved { "moved this here" } else { "put this in" }));
    let gone = change.gone.as_ref().map(|hand| one(hand, if hand.moved { "moved this away" } else { "took this out" }));
    came.into_iter().chain(gone).collect::<Vec<_>>().join("; ")
}

/// Words as a screen of cells can have them: each character in one, line ends left.
pub fn shown(words: &str) -> String { words.chars().filter(|c| !mark(*c)).map(|c| if c != '\n' && c.is_control() { ' ' } else { c }).collect() }

/// The words of a remark in one line.
pub fn line(words: &str) -> String { shown(words).split_whitespace().collect::<Vec<_>>().join(" ") }

fn rows(nth: usize, remark: &Remark, width: usize, now: When, long: bool, out: &mut Vec<Row>) {
    out.push((nth, Said::Head, head(remark, now, long)));
    let words = shown(&remark.words);
    out.extend(wrapped(&words, width).into_iter().map(|(from, to)| (nth, Said::Words, String::from(words[from..to].trim_end()))));
}

/// All that is said in a comment, a row between two remarks.
pub fn whole(comment: &Comment, width: usize, now: When) -> Vec<Row> {
    let mut all = Vec::new();
    for (nth, remark) in comment.said.iter().enumerate() { if nth > 0 { all.push((nth, Said::More, String::new())); } rows(nth, remark, width, now, true, &mut all); }
    all
}

/// A card with so many rows at most: the one the cursor is at (`open`) has all of it, another one its beginning, and one that is
/// settled a line.
pub fn card(comment: &Comment, width: usize, most: usize, open: bool, now: When) -> Vec<Row> {
    let Some(first) = comment.said.first() else { return Vec::new() };
    if comment.done && !open { return alloc::vec![(0, Said::More, cut(&format!("✓ {}: {}", line(&first.who), line(&first.words)), width))]; }
    let mut all = Vec::new();
    for (nth, remark) in comment.said.iter().enumerate() {
        if open || nth == 0 { rows(nth, remark, width, now, false, &mut all); } else { all.push((nth, Said::Words, cut(&format!("{}: {}", line(&remark.who), line(&remark.words)), width))); }
        // No more is looked at than there is room for.
        if all.len() > most { break; }
    }
    if open && comment.done && all.len() <= most { all.insert(0, (0, Said::More, String::from("✓ settled"))); }
    if all.len() > most.max(1) {
        all.truncate(most.max(1));
        if let Some((_, said, text)) = all.last_mut() { (*said, *text) = (Said::More, String::from(if open { "… Alt+K: all of it" } else { "…" })); }
    }
    all
}
/// As much of a line as there is room for.
pub fn cut(text: &str, width: usize) -> String {
    if text.chars().count() <= width { return String::from(text); }
    let mut out: String = text.chars().take(width.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Where cards stand that want to be at `wants` (from where, and how high), one below the other with `gap` between them. The
/// `open` one is where it wants to be if there is room for it before `end`; those before it go up for it, even out of sight.
pub fn stacked(wants: &[(i32, i32)], open: Option<usize>, gap: i32, end: i32) -> Vec<i32> {
    let mut all: Vec<i32> = wants.iter().map(|want| want.0).collect();
    if let Some(open) = open.filter(|&open| open < all.len()) { all[open] = all[open].min(end - wants[open].1).max(0); }
    let fixed = open.map(|open| all.get(open).copied().unwrap_or(0));
    for nth in 1..all.len() { if open != Some(nth) { all[nth] = all[nth].max(all[nth - 1] + wants[nth - 1].1 + gap); } }
    if let (Some(open), Some(at)) = (open, fixed) {
        let mut below = at;
        for nth in (0..open.min(all.len())).rev() { all[nth] = all[nth].min(below - gap - wants[nth].1); below = all[nth]; }
    }
    all
}
