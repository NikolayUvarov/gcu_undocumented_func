//! A chapter's blocks as lines of a page set in fonts (266-APP-0325), the ends of its lines chosen by `mind::breaking`.
//! No system calls: tested on the host by tests/read_page_host.rs.
use crate::book::{Align, Block, Book, Look, Tone, PICTURE, PICTURE_END};
use crate::layout::{fixed, Kind, Laid, Line, Shown};
use alloc::vec::Vec;
use mind::breaking::{self, cuts, even, filled, sure, wide, Measured, Room, Words, SOFT};
use mind::faces::{Face, Fonts, Set, Way, PIXEL};
use mind::hyphen::Hyphens;
use mind::picture;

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
            let made = if spread { breaking::spread(body, hyphens, &m, of_line) } else {
                let whole = sure(body, cuts(body, hyphens, if flowing && !long { Words::Parted } else { Words::Whole }), &m, of_line);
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
