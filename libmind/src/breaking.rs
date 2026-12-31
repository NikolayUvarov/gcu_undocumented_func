//! Where a paragraph's lines end (266-APP-0325), chosen for all of them together, by the squares of how far their spaces are
//! from their own width (D. E. Knuth, M. F. Plass, "Breaking Paragraphs into Lines", 1981), so that a line is not left wide to
//! make the next one good. Whole numbers only. For `read` and `write`. No system calls: tested on the host by tests/read_page_host.rs.
use crate::faces::{Set, PIXEL};
use crate::hyphen::Hyphens;
use crate::shape::mark;
use alloc::vec::Vec;

/// A place a word may be broken at that the text itself gives; it is shown only there.
pub const SOFT: char = '\u{AD}';
/// A break in a paragraph's last word leaves so many characters for its last line, at least.
pub const LAST: usize = 4;
/// A space of the page that has its own width but is no place to end a line at.
const HARD: char = '\u{A0}';
/// How bad a line may be: without a word broken, and with words broken by the rules.
const FAIR: u64 = 200;
const POOR: u64 = 800;
/// What a word broken at a line's end costs, and two such lines one after another.
const BROKEN: u64 = 150;
const AGAIN: u64 = 20_000;
/// Spaces are told in so many parts of what they may grow or shrink by.
const ONE: i64 = 256;

pub fn dash(ch: char) -> bool { matches!(ch, '—' | '–' | '-') }
/// Whether a character is a space that is made wider or narrower.
pub fn wide(ch: char) -> bool { ch == ' ' || ch == HARD }

/// A place a line may end at: before character `end`, the next beginning with `next`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut { pub end: usize, pub next: usize, pub hyphen: bool }

/// Which words are broken: at places of their own alone, by the rules too, or also those with a hyphen of their own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Words { Whole, Ruled, Parted }

/// The places a paragraph's lines may end at, in their order.
pub fn cuts(text: &[char], hyphens: &Hyphens, words: Words) -> Vec<Cut> {
    let (mut all, mut i, mut begun) = (Vec::new(), 0, false);
    while i < text.len() {
        let token = i..text[i..].iter().position(|&ch| ch == ' ').map_or(text.len(), |n| i + n);
        // An address is not broken by the rules.
        let whole = words == Words::Whole || text[token.clone()].iter().any(|&ch| ch == SOFT || dash(ch) && words < Words::Parted || matches!(ch, '/' | '@' | '_' | '\\') || ch.is_ascii_digit());
        while i < token.end {
            let ch = text[i];
            let word = ch.is_alphabetic() && !(i > token.start && text[i - 1].is_alphabetic());
            if word && !whole {
                let end = text[i..token.end].iter().position(|ch| !ch.is_alphabetic()).map_or(token.end, |n| i + n);
                all.extend(hyphens.places(&text[i..end]).into_iter().map(|place| i + place).filter(|at| at + LAST <= text.len()).map(|at| Cut { end: at, next: at, hyphen: true }));
            }
            let goes_on = i > 0 && text.get(i + 1).is_some_and(|ch| ch.is_alphanumeric());
            if ch == SOFT && i > token.start { all.push(Cut { end: i, next: i + 1, hyphen: true }); }
            else if goes_on && (ch == '/' || dash(ch) && text[i - 1].is_alphanumeric()) { all.push(Cut { end: i + 1, next: i + 1, hyphen: false }); }
            begun |= !dash(ch);
            i += 1;
        }
        let end = i;
        while i < text.len() && text[i] == ' ' { i += 1; }
        // A dash stays with the word before it, and the one a speech begins with, with the word after.
        let lone = i < text.len() && dash(text[i]) && text.get(i + 1).is_none_or(|&ch| ch == ' ');
        if begun && i > end && i < text.len() && !lone { all.push(Cut { end, next: i, hyphen: false }); }
    }
    all
}

/// A paragraph measured: where each character begins (parts of a pixel) and how many spaces are before it.
pub struct Measured { pub x: Vec<i32>, pub spaces: Vec<u32>, /** Of a space, and of a hyphen. */ pub space: i32, pub hyphen: i32 }

impl Measured {
    pub fn new(text: &[char], sets: &[Set], space: i32, hyphen: i32) -> Self {
        let (mut x, mut pen) = (alloc::vec![i32::MAX; text.len() + 1], 0);
        for set in sets { x[set.at] = x[set.at].min(pen); pen += set.advance; }
        x[text.len()] = pen;
        for i in (0..text.len()).rev() { if x[i] == i32::MAX { x[i] = x[i + 1]; } }
        let mut spaces = alloc::vec![0; text.len() + 1];
        for (i, &ch) in text.iter().enumerate() { spaces[i + 1] = spaces[i] + wide(ch) as u32; }
        Self { x, spaces, space: space.max(1), hyphen }
    }
    pub fn width(&self, from: usize, cut: Cut) -> i32 { self.x[cut.end] - self.x[from] + if cut.hyphen { self.hyphen } else { 0 } }
}

/// The room of a paragraph's first line, and of the others.
#[derive(Clone, Copy)]
pub struct Room { pub first: i32, pub other: i32 }
impl Room { fn of(&self, from: usize) -> i32 { if from == 0 { self.first } else { self.other } } }

/// Places are added where a word without any is wider than a line: than the first one only if it begins with that.
pub fn sure(text: &[char], cuts: Vec<Cut>, m: &Measured, room: Room) -> Vec<Cut> {
    let length = text.len();
    let (mut all, mut from) = (Vec::with_capacity(cuts.len() + 1), 0);
    for cut in cuts.into_iter().chain([Cut { end: length, next: length, hyphen: false }]) {
        while m.width(from, cut) > room.of(from).max(1) && from + 1 < cut.end {
            let room = room.of(from).max(1);
            let fits = m.x[from..cut.end].partition_point(|&x| x - m.x[from] <= room);
            let mut end = (from + fits.saturating_sub(1)).clamp(from + 1, cut.end - 1);
            // A mark stays with the letter before it.
            while end < cut.end && mark(text[end]) { end += 1; }
            if end == cut.end { break; }
            all.push(Cut { end, next: end, hyphen: false });
            from = end;
        }
        all.push(cut);
        from = cut.next;
    }
    all
}

// The best ends of a paragraph's lines, none of them worse than `most`; the last of `cuts` is the paragraph's own end.
fn best(cuts: &[Cut], m: &Measured, room: Room, most: u64) -> Option<Vec<Cut>> {
    let start = |i: usize| if i == 0 { 0 } else { cuts[i - 1].next };
    // For each place the least cost of the lines before it, and where the last of them begins.
    let mut known = alloc::vec![(u64::MAX, 0usize); cuts.len() + 1];
    known[0].0 = 0;
    let mut first = 0;
    for j in 1..=cuts.len() {
        let cut = cuts[j - 1];
        for i in first..j {
            let from = start(i);
            let (left, gaps) = ((room.of(from) - m.width(from, cut)) as i64, (m.spaces[cut.end] - m.spaces[from]) as i64);
            // A space may grow by a half of its width, and shrink by a third.
            let ratio = match left { 0 => 0, 1.. if j == cuts.len() => 0, _ if gaps == 0 => if left > 0 { i64::MAX } else { i64::MIN }, 1.. => left * ONE * 2 / (gaps * m.space as i64), _ => left * ONE * 3 / (gaps * m.space as i64) };
            if ratio < -ONE || known[i].0 == u64::MAX { if i == first { first += 1; } continue; }
            let part = ratio.unsigned_abs().min(ONE as u64 * 64);
            let bad = 100 * part * part * part / (ONE * ONE * ONE) as u64;
            if bad > most { continue; }
            let one = 10 + bad + if cut.hyphen { BROKEN } else { 0 };
            let cost = (known[i].0).saturating_add(one * one).saturating_add(if cut.hyphen && i > 0 && cuts[i - 1].hyphen { AGAIN } else { 0 });
            if cost < known[j].0 { known[j] = (cost, i); }
        }
    }
    let mut lines = Vec::new();
    let mut j = cuts.len();
    if known[j].0 == u64::MAX { return None; }
    while j > 0 { lines.push(cuts[j - 1]); j = known[j].1; }
    lines.reverse();
    Some(lines)
}

/// Each line as long as it may be: what is not spread to the page's edge.
pub fn filled(cuts: &[Cut], m: &Measured, room: Room) -> Vec<Cut> {
    let (mut lines, mut from, mut last) = (Vec::new(), 0, None::<Cut>);
    for &cut in cuts {
        if let Some(end) = last.filter(|_| m.width(from, cut) > room.of(from)) { lines.push(end); from = end.next; }
        last = Some(cut);
    }
    lines.extend(last);
    lines
}

/// As few lines, none of them longer than it must be: a title's last line is not a word alone.
pub fn even(cuts: &[Cut], m: &Measured, room: Room) -> Vec<Cut> {
    let lines = filled(cuts, m, room);
    let (mut narrow, mut wide) = (0, room.first.min(room.other));
    if lines.len() < 2 || room.first != room.other { return lines; }
    let fits = |room: i32| { let made = filled(cuts, m, Room { first: room, other: room }); let mut from = 0; made.len() == lines.len() && made.iter().all(|&cut| { let fits = m.width(from, cut) <= room; from = cut.next; fits }) };
    if !fits(wide) { return lines; }
    while wide - narrow > PIXEL { let middle = (wide + narrow) / 2; if fits(middle) { wide = middle; } else { narrow = middle; } }
    filled(cuts, m, Room { first: wide, other: wide })
}

/// The lines of a paragraph that is spread to both edges: with its words whole if they are good so, else broken by the rules.
pub fn spread(text: &[char], hyphens: &Hyphens, m: &Measured, room: Room) -> Vec<Cut> {
    let places = |words: Words| sure(text, cuts(text, hyphens, words), m, room);
    let ruled = |words: Words, most: u64| best(&places(words), m, room, most);
    ruled(Words::Whole, FAIR).or_else(|| ruled(Words::Ruled, POOR)).or_else(|| ruled(Words::Parted, u64::MAX)).unwrap_or_else(|| filled(&places(Words::Parted), m, room))
}
