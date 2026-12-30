//! Where tabs lead to on the lines of a page (258-APP-0361): the first of the paragraph's stops behind the words before one, what
//! of the words after it stands there, and the signs that fill its way. No system calls: tested on the host by
//! tests/write_stops.rs.
use super::*;
use crate::stops::{self, Lead, Side};
use alloc::vec::Vec;
use mind::breaking::{cuts, filled, spread, sure, Cut, Measured, Room, Words};

/// A tab among a paragraph's characters: which it is of them, how wide it is on its line, and what fills it; `over`: the words
/// behind it go farther than the paragraph's own lines; `told`: where it leads if it says so itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tab { pub at: usize, pub wide: i32, pub lead: Lead, /** What of the words behind it stands at its stop. */ pub side: Side, pub over: bool, pub told: Option<(Side, Lead)> }

/// A line without an end.
pub const ENDLESS: i32 = 1 << 29;

/// The stops of a paragraph, if it has its own, from where its text would begin without indents; `step`: how far those are from one another that
/// stand behind its own. `left`, `first`, `edge`: where its lines begin, how much farther in the first one does, and where they
/// end; `wide`: how wide the text is that it stands in.
pub struct Track { stops: Vec<(i32, Side, Lead)>, step: i32, pub left: i32, pub first: i32, pub edge: i32, pub wide: i32 }

impl Track {
    pub fn new(set: &Setting, nth: Option<usize>, [left, first]: [i32; 2], edge: i32, wide: i32) -> Self {
        let mut stops: Vec<_> = nth.map_or(&[][..], |nth| stops::of(&set.document.paragraphs[nth])).iter().map(|stop| (long(stop.at.into()), stop.side, stop.lead)).collect();
        // The first line has a stop where the others begin, if it stands out before them.
        if first < 0 && stops.iter().all(|stop| stop.0 != left) { stops.insert(stops.partition_point(|stop| stop.0 < left), (left, Side::Left, Lead::None)); }
        Self { stops, step: long(set.document.styles.step.into()).max(POINT), left, first, edge, wide }
    }
    /// Where a line begins.
    pub fn begins(&self, first: bool) -> i32 { self.left + if first { self.first } else { 0 } }

    /// What a tab at `x` is, on a line that ends at `edge`, and where the line ends with it: one that leads to a stop in the
    /// room beside the paragraph lets the words behind it go there. `behind`: how wide they are up to the next tab, `point`:
    /// up to the point of a number; it is no narrower than `least` before words that end at its stop. The last thing said is which part
    /// of those words stands at the stop.
    pub fn leads(&self, told: Option<(Side, Lead)>, x: i32, edge: i32, behind: i32, point: impl FnOnce() -> i32, least: i32) -> (i32, Lead, i32, Side) {
        // Where the room has no end none of its places is known.
        let own = told.filter(|_| self.wide < ENDLESS).map(|(side, lead)| (match side { Side::Middle => self.wide / 2, Side::Right => self.wide, _ => 0 }, side, lead));
        let (at, side, lead) = own.or_else(|| self.stops.iter().find(|stop| stop.0 > x).copied()).unwrap_or(((x / self.step + 1) * self.step, Side::Left, Lead::None));
        let before = match side { Side::Left => return ((at.min(edge) - x).max(0), lead, edge, side), Side::Middle => behind / 2, Side::Point => point(), Side::Right => behind };
        let at = at.min(self.wide.max(edge));
        let ends = edge.max(at);
        let wide = (at - x - before).min(ends - x - behind);
        if wide >= least { (wide, lead, ends, side) } else { (least, lead, edge, Side::Left) }
    }
}

/// Measured characters `from..to` by themselves.
fn part(m: &Measured, from: usize, to: usize) -> Measured { Measured { x: m.x[from..=to].to_vec(), spaces: m.spaces[from..=to].to_vec(), space: m.space, hyphen: m.hyphen } }

/// The ends of the lines of characters among which there are tabs, `from` being the first one's place in the paragraph: each as
/// long as it may be, and those after the last tab as if it had none. It says how wide the tabs are.
pub fn broken(chars: &[char], from: usize, m: &Measured, track: &Track, align: Align, hyphens: &mind::hyphen::Hyphens, tabs: &mut [Tab]) -> Vec<Cut> {
    let (mut made, base, full) = (Vec::new(), from, track.edge - track.left);
    let whole = |end: usize, next: usize| Cut { end, next, hyphen: false };
    // The line begins with character `from`; what is before `at` is on it and ends at `x`.
    let (mut from, mut at, mut x, mut edge) = (0, 0, track.begins(base == 0), track.edge);
    for nth in 0..tabs.len() {
        let tab = tabs[nth].at - base;
        let (words, mine) = (&chars[at..tab], part(m, at, tab));
        let (first, begun) = (if at == 0 { edge - x } else { full }, at);
        let mut last = (at > from).then_some(whole(at, at));
        for cut in sure(words, cuts(words, hyphens, Words::Whole), &mine, Room { first, other: full }) {
            let cut = Cut { end: begun + cut.end, next: begun + cut.next, hyphen: cut.hyphen };
            if x + m.width(at, cut) > edge {
                if let Some(end) = last { made.push(end); from = end.next; (at, x, edge) = (from, track.begins(base + from == 0), track.edge); }
            }
            last = Some(cut);
        }
        x += m.width(at, whole(tab, tab));
        // One there is no room for is the first of the next line, unless it leads itself to the end of the room behind the line.
        let beyond = tabs[nth].told.is_some_and(|told| told.0 == Side::Right) && track.wide < ENDLESS && track.wide - x >= m.space + m.x[tabs.get(nth + 1).map_or(chars.len(), |next| next.at - base)] - m.x[tab + 1];
        if edge - x < m.space && tab > from && !beyond { made.push(whole(tab, tab)); from = tab; (x, edge) = (track.begins(false), track.edge); }
        let ends = tabs.get(nth + 1).map_or(chars.len(), |next| next.at - base);
        let (wide, lead, to, side) = track.leads(tabs[nth].told, x, edge, m.x[ends] - m.x[tab + 1], || m.x[tab + 1 + stops::point(&chars[tab + 1..ends])] - m.x[tab + 1], m.space);
        tabs[nth] = Tab { wide, lead, side, over: to > track.edge, ..tabs[nth] };
        (x, edge, at) = (x + wide, to, tab + 1);
    }
    let (words, mine) = (&chars[at..], part(m, at, chars.len()));
    let sound = |room: Room| sure(words, cuts(words, hyphens, Words::Whole), &mine, room);
    let mut room = Room { first: edge - x, other: full };
    // The first word behind the tab goes to the next line if it does not fit.
    if at > from && sound(Room { first: full, other: full }).first().is_some_and(|cut| mine.width(0, *cut) > room.first) { made.push(whole(at, at)); room.first = full; }
    let rest = if align == Align::Both { spread(words, hyphens, &mine, room) } else { filled(&sound(room), &mine, room) };
    made.extend(rest.into_iter().map(|cut| Cut { end: at + cut.end, next: at + cut.next, hyphen: cut.hyphen }));
    made
}

/// How wide characters with tabs among them are on a line without an end that begins at `x`, and the widest of their words.
pub fn widths(chars: &[char], from: usize, m: &Measured, track: &Track, x: i32, hyphens: &mind::hyphen::Hyphens, tabs: &[Tab]) -> (i32, i32) {
    let (mut least, mut x, mut at) = (0, x, 0);
    for nth in 0..=tabs.len() {
        let ends = |nth: usize| tabs.get(nth).map_or(chars.len(), |tab| tab.at - from);
        let end = ends(nth);
        let mut word = at;
        for cut in cuts(&chars[at..end], hyphens, Words::Whole).into_iter().map(|cut| Cut { end: at + cut.end, next: at + cut.next, hyphen: cut.hyphen }).chain([Cut { end, next: end, hyphen: false }]) { least = least.max(m.width(word, cut)); word = cut.next; }
        x = (x + m.x[end] - m.x[at]).min(ENDLESS);
        if nth == tabs.len() { break; }
        at = end + 1;
        let next = ends(nth + 1);
        x += track.leads(tabs[nth].told, x, ENDLESS, m.x[next] - m.x[at], || m.x[at + stops::point(&chars[at..next])] - m.x[at], m.space).0;
    }
    (least, x)
}

/// The signs that fill the way between two places: where the first stands and how many there are, each `pitch` wide. They stand
/// where those of other lines do.
pub fn signs(from: i32, to: i32, pitch: i32) -> (i32, i32) {
    let pitch = pitch.max(1);
    let first = from.div_euclid(pitch) + i32::from(from.rem_euclid(pitch) > 0);
    (first * pitch, (to.div_euclid(pitch) - first).max(0))
}
