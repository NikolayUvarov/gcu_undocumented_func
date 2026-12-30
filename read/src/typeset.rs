//! A chapter's blocks as lines of a page set in fonts (266-APP-0325). Where a paragraph's lines end is chosen for all of
//! them together, by the squares of how far their spaces are from their own width (D. E. Knuth, M. F. Plass, "Breaking
//! Paragraphs into Lines", 1981), so that a line is not left wide to make the next one good. Whole numbers only.
//! No system calls: tested on the host by tests/read_page_host.rs.
use crate::book::{Align, Block, Book, Look, Tone, PICTURE, PICTURE_END};
use crate::fonts::{Face, Fonts, Set, Way, PIXEL};
use crate::hyphen::Hyphens;
use crate::layout::{dash, fixed, Kind, Laid, Line, Shown, LAST, SOFT};
use alloc::vec::Vec;
use mind::picture;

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
/// A line whose spaces would grow by more than so many times their width is not spread.
const SPREAD: i64 = 3;

/// The pixels of a page set in letters of a size: a line's height, how far a paragraph's first line is set in, and a step
/// of what is set in as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measures { pub size: u16, pub lead: usize, pub indent: usize, pub step: usize }

impl Measures {
    pub fn new(size: u16) -> Self { let em = size as usize; Self { size, lead: (em * 11 + 4) / 8, indent: em * 3 / 2, step: em * 2 } }
}

/// The size of a block's letters on a page whose text is of `size`, and the height of its lines.
fn sizes(look: Look, fixed: bool, size: u16) -> (u16, usize) {
    let lead = Measures::new(size).lead;
    match look {
        Look::Title => (size * 4 / 3, lead * 4 / 3),
        Look::Subtitle => (size * 9 / 8, lead * 9 / 8),
        Look::Picture => (size * 7 / 8, lead),
        _ if fixed => (size * 7 / 8, lead),
        _ => (size, lead),
    }
}

/// How far above a line's lowest pixels its letters stand.
pub fn foot(shown: &Shown, size: u16) -> usize {
    // PT Serif goes 1.039 of an em up and 0.286 down.
    let (em, high) = sizes(shown.look, shown.fixed, size);
    (high.saturating_sub(em as usize * 1325 / 1000)) / 2 + (em as usize * 286 + 500) / 1000
}

/// How a character of a block is set.
pub fn way(shown: &Shown, i: usize, size: u16) -> Way {
    let (size, _) = sizes(shown.look, shown.fixed, size);
    let own = match shown.look { _ if shown.fixed => Face::Mono, Look::Title | Look::Subtitle => Face::Bold, Look::Author | Look::Picture => Face::Italic, _ => Face::Plain };
    shown.tones(i).fold(Way { face: own, size, title: own == Face::Bold, family: 0 }, |way, tone| match tone {
        Tone::Family(family) => Way { family, ..way },
        _ if shown.fixed => way,
        Tone::Strong => Way { face: way.face.bold(), ..way },
        Tone::Emphasis => Way { face: way.face.slanted(), ..way },
        Tone::Code => Way { face: Face::Mono, size: size * 7 / 8, ..way },
        Tone::Struck | Tone::Link(_) => way,
    })
}

fn wide(ch: char) -> bool { ch == ' ' || ch == HARD }

/// A place a line may end at: before character `end`, the next beginning with `next`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cut { end: usize, next: usize, hyphen: bool }

/// Which words are broken: at places of their own alone, by the rules too, or also those with a hyphen of their own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Words { Whole, Ruled, Parted }

// The places a paragraph's lines may end at, in their order.
fn cuts(text: &[char], hyphens: &Hyphens, words: Words) -> Vec<Cut> {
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
struct Measured { x: Vec<i32>, spaces: Vec<u32>, /** Of a space, and of a hyphen. */ space: i32, hyphen: i32 }

impl Measured {
    fn new(text: &[char], sets: &[Set], space: i32, hyphen: i32) -> Self {
        let (mut x, mut pen) = (alloc::vec![i32::MAX; text.len() + 1], 0);
        for set in sets { x[set.at] = x[set.at].min(pen); pen += set.advance; }
        x[text.len()] = pen;
        for i in (0..text.len()).rev() { if x[i] == i32::MAX { x[i] = x[i + 1]; } }
        let mut spaces = alloc::vec![0; text.len() + 1];
        for (i, &ch) in text.iter().enumerate() { spaces[i + 1] = spaces[i] + wide(ch) as u32; }
        Self { x, spaces, space: space.max(1), hyphen }
    }
    fn width(&self, from: usize, cut: Cut) -> i32 { self.x[cut.end] - self.x[from] + if cut.hyphen { self.hyphen } else { 0 } }
}

/// The room of a paragraph's first line, and of the others.
#[derive(Clone, Copy)]
struct Room { first: i32, other: i32 }
impl Room { fn of(&self, from: usize) -> i32 { if from == 0 { self.first } else { self.other } } }

// Places are added where a word without any is wider than a line.
fn sure(cuts: Vec<Cut>, m: &Measured, room: Room) -> Vec<Cut> {
    let (room, length) = (room.first.min(room.other).max(1), m.x.len() - 1);
    let (mut all, mut from) = (Vec::with_capacity(cuts.len() + 1), 0);
    for cut in cuts.into_iter().chain([Cut { end: length, next: length, hyphen: false }]) {
        while m.width(from, cut) > room && from + 1 < cut.end {
            let fits = m.x[from..cut.end].partition_point(|&x| x - m.x[from] <= room);
            let end = (from + fits.saturating_sub(1)).clamp(from + 1, cut.end - 1);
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

// Each line as long as it may be: what is not spread to the page's edge.
fn filled(cuts: &[Cut], m: &Measured, room: Room) -> Vec<Cut> {
    let (mut lines, mut from, mut last) = (Vec::new(), 0, None::<Cut>);
    for &cut in cuts {
        if let Some(end) = last.filter(|_| m.width(from, cut) > room.of(from)) { lines.push(end); from = end.next; }
        last = Some(cut);
    }
    lines.extend(last);
    lines
}

// As few lines, none of them longer than it must be: a title's last line is not a word alone.
fn even(cuts: &[Cut], m: &Measured, room: Room) -> Vec<Cut> {
    let lines = filled(cuts, m, room);
    let (mut narrow, mut wide) = (0, room.first.min(room.other));
    if lines.len() < 2 || room.first != room.other { return lines; }
    let fits = |room: i32| { let made = filled(cuts, m, Room { first: room, other: room }); let mut from = 0; made.len() == lines.len() && made.iter().all(|&cut| { let fits = m.width(from, cut) <= room; from = cut.next; fits }) };
    if !fits(wide) { return lines; }
    while wide - narrow > PIXEL { let middle = (wide + narrow) / 2; if fits(middle) { wide = middle; } else { narrow = middle; } }
    filled(cuts, m, Room { first: wide, other: wide })
}

/// The pixels left of a block's lines, and the room they have.
fn place(block: &Block, width: usize, m: &Measures) -> (usize, usize) {
    let em = m.size as usize;
    if width < em * 12 { return (0, width); }
    let aside = if block.aside && width >= em * 18 { width / 3 } else { 0 };
    let left = aside + (block.inset * m.step).min(width / 4);
    match block.look { Look::Title | Look::Subtitle => (left + em, width - left - 2 * em), _ => (left, width - left) }
}

/// The lines of a chapter on columns of `width` by `rows` pixels, the text's letters of `size`.
pub fn lay(blocks: &[Block], length: usize, (width, rows): (usize, usize), size: u16, hyphens: &Hyphens, fonts: &mut Fonts) -> Laid {
    let measures = Measures::new(size);
    let (lead, width) = (measures.lead, width.max(1));
    let (mut texts, mut lines) = (Vec::with_capacity(blocks.len()), Vec::new());
    for (index, block) in blocks.iter().enumerate() {
        let empty = Line { kind: Kind::Blank, block: index, from: 0, to: 0, at: block.at, indent: 0, hyphen: false, high: lead, wide: 0 };
        if block.gap { lines.push(empty); }
        let mut text: Vec<char> = block.text.chars().collect();
        let (left, room) = place(block, width, &measures);
        // A line begins no further than the next block does.
        let most = blocks.get(index + 1).map_or(usize::MAX, |next| next.at);
        let mut pos = 0;
        let picture = block.picture.filter(|&(w, h)| rows >= lead && w > 0 && h > 0).map(|own| {
            let worded = block.text.starts_with(PICTURE);
            // Its strips and its words stand on the page's lines as the text does.
            let high = (rows / lead - (worded && rows >= 2 * lead) as usize) * lead;
            let own = picture::shrunk(own, (room, high));
            let strips = own.1.div_ceil(lead).max(1);
            lines.extend((0..strips).map(|row| Line { kind: Kind::Picture, from: row, to: strips, indent: left + (room - own.0.min(room)) / 2, ..empty }));
            if worded && text.last() == Some(&PICTURE_END) { text.pop(); }
            pos = if worded { PICTURE.len() } else { text.len() };
            own
        });
        let shown = Shown::new(text, block, picture);
        let text = &shown.text[..];
        let (em, high) = sizes(block.look, block.fixed, size);
        let first = lines.len();
        let mut add = |from: usize, to: usize, indent: usize, hyphen: bool, wide: usize| lines.push(Line { kind: Kind::Text, block: index, from, to, at: (block.at + from).min(most), indent: left + indent, hyphen, high, wide });
        if picture.is_some() && pos >= text.len() {} else if block.fixed {
            let cells = (room * PIXEL as usize / fonts.width('0', way(&shown, pos, size)).max(1) as usize).max(1);
            loop {
                let to = fixed(text, pos, cells).0;
                add(pos, to, 0, false, 0);
                pos = to;
                while pos < text.len() && (text[pos] == ' ' || text[pos] == SOFT) { pos += 1; }
                if pos >= text.len() { break; }
            }
        } else {
            let of = |i: usize| way(&shown, i, size);
            let body = &text[pos..];
            let plain = Way { size: em, ..of(pos) };
            let m = Measured::new(body, &fonts.set(body, &|i| of(pos + i)).0, fonts.width(' ', plain), fonts.width('-', plain));
            // A paragraph's first line is set in, and all but the first of a line of verse that is too long for the page.
            let titled = matches!(block.look, Look::Title | Look::Subtitle);
            let step = if block.align == Align::Own && !titled && room > measures.indent * 4 { measures.indent } else { 0 };
            let steps = if block.look == Look::Verse { (0, step) } else { (if block.indent { step } else { 0 }, 0) };
            let space = |step: usize| ((room - step) as i32).saturating_mul(PIXEL);
            let of_line = Room { first: space(steps.0), other: space(steps.1) };
            // Words on both edges of the page need a line that is long enough for them; on a shorter one words are broken too.
            let (flowing, long) = (block.look == Look::Text && block.align == Align::Own, room >= size as usize * 12);
            let spread = flowing && long && !block.aside;
            let made = if spread {
                let places = |words: Words| sure(cuts(body, hyphens, words), &m, of_line);
                let ruled = |words: Words, most: u64| best(&places(words), &m, of_line, most);
                ruled(Words::Whole, FAIR).or_else(|| ruled(Words::Ruled, POOR)).or_else(|| ruled(Words::Parted, u64::MAX)).unwrap_or_else(|| filled(&places(Words::Parted), &m, of_line))
            } else {
                let whole = sure(cuts(body, hyphens, if flowing && !long { Words::Parted } else { Words::Whole }), &m, of_line);
                if titled || block.align == Align::Middle { even(&whole, &m, of_line) } else { filled(&whole, &m, of_line) }
            };
            let (mut from, count) = (0, made.len());
            for (nth, cut) in made.into_iter().enumerate() {
                let step = if nth == 0 { steps.0 } else { steps.1 };
                let used = m.width(from, cut);
                let free = (room - step).saturating_sub((used.max(0) + PIXEL - 1) as usize / PIXEL as usize);
                let indent = match (block.look, block.align) { (Look::Title | Look::Subtitle | Look::Picture, _) | (_, Align::Middle) => free / 2, (Look::Author, _) | (_, Align::Right) => free, _ => step };
                let gaps = (m.spaces[cut.end] - m.spaces[from]) as i64;
                let both = spread && (nth + 1 < count && (space(step) - used) as i64 <= gaps * m.space as i64 * SPREAD || used > space(step));
                add(pos + from, pos + cut.end, indent, cut.hyphen, if both { room - step } else { 0 });
                from = cut.next;
            }
        }
        // What is higher than the text takes whole lines of it, so that the lines of two columns stand beside each other.
        if high != lead {
            let over = lines[first..].iter().map(|line| line.high).sum::<usize>() % lead;
            if over > 0 { lines[first].high += lead - over; }
        }
        texts.push(shown);
    }
    Laid { blocks: texts, lines, length, width }
}

/// The same, with those of the book's own fonts read that its text asks for.
pub fn set_in(book: &dyn Book, blocks: &[Block], length: usize, room: (usize, usize), size: u16, hyphens: &Hyphens, fonts: &mut Fonts) -> Laid {
    loop {
        let laid = lay(blocks, length, room, size, hyphens, fonts);
        if !fonts.bring(&|nth| book.font(nth)) { return laid; }
    }
}

/// The glyphs of a line in their places, its spaces as wide as they are to be.
pub fn set(laid: &Laid, line: &Line, size: u16, fonts: &mut Fonts) -> Vec<Set> {
    let shown = &laid.blocks[line.block];
    let mut text = shown.text[line.from..line.to].to_vec();
    if line.hyphen { text.push('-'); }
    let of = |i: usize| way(shown, (line.from + i).min(line.to.saturating_sub(1)), size);
    let (mut sets, width) = fonts.set(&text, &of);
    if shown.fixed {
        let cell = fonts.width('0', of(0));
        for set in &mut sets { set.x = set.at as i32 * cell; set.advance = cell; }
        return sets;
    }
    let count = text.iter().filter(|&&ch| wide(ch)).count() as i64;
    if line.wide == 0 || count == 0 { return sets; }
    let left = line.wide as i64 * PIXEL as i64 - width as i64;
    let mut before = 0;
    for set in &mut sets {
        set.x += (left * before / count) as i32;
        if wide(text[set.at]) { before += 1; set.advance += (left * before / count - left * (before - 1) / count) as i32; }
    }
    sets
}
