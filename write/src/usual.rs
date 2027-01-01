//! What most words of a kind look like becomes the kind's look (258-APP-0357): files of other programs say the letters and the
//! size of each run of words again, which would be braces around every line of a Markdown text. The same for the room, the lines and
//! the indents that paragraphs say again (258-APP-0358).
use crate::doc::*;
use crate::stops;
use crate::styles::{allowed, line, millimetres, near, points, sort, Font, Line, Manner, Says, Styles, ASIDE, BODY, SORTS};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;

/// Whether a paragraph stands in a note, where letters are smaller.
pub fn noted(paragraph: &Paragraph) -> bool { paragraph.within.iter().any(|frame| matches!(frame, Frame::Note(_))) }

/// The size of a paragraph's letters if nothing is said of them, in 20ths of a point.
pub fn size(styles: &Styles, paragraph: &Paragraph) -> u16 { let size = styles.of(sort(paragraph)).size; if noted(paragraph) { size * 9 / 11 } else { size } }

/// How the words of a paragraph look of which nothing is said.
pub struct Usual { font: Font, size: u16, apart: i16, colour: Option<[u8; 3]>, /** What its kind makes of them. */ pub marks: Marks }

impl Usual {
    pub fn of(styles: &Styles, paragraph: &Paragraph) -> Self {
        let manner = styles.manner(paragraph);
        Self { font: manner.font, size: size(styles, paragraph), apart: manner.apart, colour: manner.colour, marks: manner.marks() }
    }
    /// What a look says beside that; black is what words without a colour are.
    pub fn beside(&self, look: Look) -> Look {
        if (look.font, look.size, look.apart, look.colour) == (None, None, None, None) { return look; }
        let code = look.marks & CODE != 0 && look.object == 0;
        // Code is smaller than the words around it, if its size is not said.
        let size = if code { self.size * 7 / 8 } else { self.size };
        Look { font: look.font.filter(|own| !code && *own != Font::Mono && *own != self.font), size: look.size.filter(|own| *own != size), apart: look.apart.filter(|own| *own != self.apart), colour: look.colour.filter(|own| *own != self.colour.unwrap_or([0; 3]) || look.link != 0), ..look }
    }
}

/// Where a paragraph stands, for the room around it: in a list whose items stand close there is none among their words, and in a cell
/// or a note there is only what is said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Around { #[default] Text, Close, Aside }
/// Whether it stands in an item of a list.
pub fn listed(paragraph: &Paragraph) -> bool { matches!(paragraph.within.iter().rev().find(|frame| !matches!(frame, Frame::Quote(_))), Some(Frame::Item(_))) }
pub fn around(paragraph: &Paragraph) -> Around {
    if let (Kind::Body, Some(Frame::Item(item))) = (paragraph.kind, paragraph.within.last()) { return if item.loose { Around::Text } else { Around::Close }; }
    if matches!(paragraph.kind, Kind::Code | Kind::Rule) { return Around::Text; }
    match paragraph.within.iter().rev().find(|frame| !matches!(frame, Frame::Quote(_))) { Some(Frame::Cell(_) | Frame::Note(_) | Frame::Box(_) | Frame::End(_)) => Around::Aside, _ => Around::Text }
}

/// Whether a paragraph leaves no room between it and its like; whether two of them beside each other are alike (000-APP-0385).
pub fn close(styles: &Styles, paragraph: &Paragraph) -> bool { near(paragraph) && allowed(paragraph, paragraph.own).close.unwrap_or(styles.of(sort(paragraph)).close) }
pub fn alike(a: &Paragraph, b: &Paragraph) -> bool { near(a) && near(b) && sort(a) == sort(b) && a.within == b.within }

/// Whether its kind can make a paragraph begin a page: not in a cell and in a note.
pub fn turns(paragraph: &Paragraph) -> bool { !matches!(paragraph.kind, Kind::Rule | Kind::Html | Kind::Matter | Kind::Kept) && !paragraph.within.iter().any(|frame| frame.cages()) }
/// Whether a page begins with it.
pub fn begins(styles: &Styles, paragraph: &Paragraph) -> bool { paragraph.page.on() || turns(paragraph) && styles.manner(paragraph).page }

/// How a paragraph stands of which nothing is said: the room above and below, its lines, and how far it is set in, in tenths of a
/// millimetre. The room of items that stand close is that of the list, at its ends. Only what stands in the text itself is set in
/// as its kind is.
pub fn unsaid(styles: &Styles, paragraph: &Paragraph) -> Says {
    let kind = styles.of(sort(paragraph));
    let room = |room: u16| match around(paragraph) { Around::Text => Some(room), Around::Aside => Some(0), Around::Close => None };
    let placed = paragraph.within.iter().any(|frame| !matches!(frame, Frame::Quote(_)));
    let aside = |n: i16| Some(if placed { 0 } else { n });
    Says { above: room(kind.above), below: room(kind.below), line: Some(kind.line), left: aside(kind.left), right: aside(kind.right), first: aside(kind.first), close: near(paragraph).then_some(kind.close), ..Says::default() }
}
/// How it stands with what it says itself.
pub fn stands(styles: &Styles, paragraph: &Paragraph) -> Says { let own = allowed(paragraph, paragraph.own); Says { size: None, page: None, number: None, ..own.over(unsaid(styles, paragraph)).bare() } }
/// What a paragraph says itself, without what is so anyway.
pub fn own(styles: &Styles, paragraph: &Paragraph) -> Says {
    if paragraph.own == Says::default() { return paragraph.own; }
    let (own, usual, kind) = (allowed(paragraph, paragraph.own), unsaid(styles, paragraph), styles.of(sort(paragraph)));
    macro_rules! beside { ($what:ident) => { own.$what.filter(|_| own.$what != usual.$what) } }
    // Of capitals and small ones it has those that are seen.
    let lacks = Says::lacking(own.lacks() & styles.all[sort(paragraph)].over(styles.all[BODY]).gives());
    Says { above: beside!(above), below: beside!(below), line: beside!(line), left: beside!(left), right: beside!(right), first: beside!(first), close: beside!(close), size: own.size.filter(|own| *own != size(styles, paragraph)), page: own.page.filter(|_| kind.page), number: own.number.filter(|_| styles.number(sort(paragraph)).is_some()), ..lacks }
}

/// Whether a paragraph can say what room it has and how high its lines are; how far it is set in.
pub fn roomy(paragraph: &Paragraph) -> bool { allowed(paragraph, Says { above: Some(0), ..Says::default() }).above.is_some() }
pub fn aside(paragraph: &Paragraph) -> bool { allowed(paragraph, Says { left: Some(0), ..Says::default() }).left.is_some() }

/// What the user changes of single paragraphs; of what is `Some(None)` nothing is said any more, and with `all` of nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stand { pub all: bool, pub above: Option<Option<u16>>, pub below: Option<Option<u16>>, pub line: Option<Option<Line>>, pub left: Option<Option<i16>>, pub right: Option<Option<i16>>, pub first: Option<Option<i16>>, pub close: Option<Option<bool>>, /** A heading has no number, or has it as its level does (000-APP-0376). */ pub number: Option<Option<bool>> }

/// How far it is from one stop to the next, in tenths of a millimetre.
const STOP: i16 = 125;

impl Stand {
    /// The left edge at the next stop farther in, or out.
    pub fn beside(styles: &Styles, paragraph: &Paragraph, out: bool) -> Self {
        let left = stands(styles, paragraph).left.unwrap_or(0);
        let stop = if out { (left - 1).div_euclid(STOP) } else { left / STOP + 1 };
        Self { left: Some(Some((stop * STOP).clamp(*ASIDE.start(), *ASIDE.end()))), ..Self::default() }
    }
    /// A paragraph says so from now on, and nothing that its kind has anyway.
    pub fn put(&self, styles: &Styles, paragraph: &mut Paragraph) {
        let (usual, says) = (unsaid(styles, paragraph), paragraph.own);
        let mut own = if self.all { Says { size: says.size, number: says.number, ..Says::lacking(says.lacks()) } } else { says };
        macro_rules! put { ($($field:ident $usual:expr),+) => { $(if let Some(said) = self.$field { own.$field = said.filter(|said| Some(*said) != $usual); })+ } }
        put!(above usual.above.or(Some(0)), below usual.below.or(Some(0)), line usual.line, left usual.left, right usual.right, first usual.first, close usual.close);
        if let Some(number) = self.number { own.number = number; }
        paragraph.own = allowed(paragraph, own);
    }
}

/// How a paragraph stands otherwise than its kind, in words.
pub fn in_words(styles: &Styles, paragraph: &Paragraph) -> String {
    let (own, says) = (own(styles, paragraph), stands(styles, paragraph));
    let mut words = String::new();
    if (own.above, own.below) != (None, None) { words += &format!(", room {} and {}", points(says.above.unwrap_or(0)), points(says.below.unwrap_or(0))); }
    if let Some(close) = own.close { words += if close { ", none between it and its like" } else { ", room between it and its like" }; }
    if let Some(high) = own.line { words += &format!(", line {}", line(high)); }
    if (own.left, own.right, own.first) != (None, None, None) { words += &format!(", in {}", [says.left, says.right, says.first].map(|n| millimetres(n.unwrap_or(0))).join(", ")); }
    if own.page.is_some() { words += ", begins no page"; }
    if own.number.is_some() { words += ", without a number"; }
    let stops = stops::of(paragraph);
    if !stops.is_empty() { words += &format!(", stops {}", stops::told(stops)); }
    words
}

/// The same, for two documents to be compared: no room where there is none anyway is nothing said, what words are not bold is told by
/// the words, and what begins a page by `begins`.
pub fn said(styles: &Styles, paragraph: &Paragraph) -> Says {
    let own = own(styles, paragraph);
    // That lists of a note stand apart is told in a file by the room of their paragraphs.
    let (around, usual) = (around(paragraph), if noted(paragraph) && listed(paragraph) { unsaid(styles, paragraph) } else { Says::default() });
    let room = |room: Option<u16>, usual: Option<u16>| room.filter(|room| (*room != 0 || around != Around::Close) && Some(*room) != usual);
    Says { above: room(own.above, usual.above), below: room(own.below, usual.below), page: None, ..own.bare() }
}
/// How the lines of a paragraph stand by what is said of it or of its cell.
pub fn aligned(paragraph: &Paragraph) -> Align {
    if paragraph.align != Align::Own || matches!(paragraph.kind, Kind::Code | Kind::Rule) { return paragraph.align; }
    paragraph.within.iter().rev().find_map(|frame| if let Frame::Cell(cell) = frame { Some(cell.align) } else { None }).unwrap_or_default()
}
/// The same, or else as its kind has it.
pub fn side(styles: &Styles, paragraph: &Paragraph) -> Align {
    if matches!(paragraph.kind, Kind::Code | Kind::Rule) { return paragraph.align; }
    [aligned(paragraph), styles.of(sort(paragraph)).align, Align::Left].into_iter().find(|align| *align != Align::Own).unwrap_or_default()
}

/// What a paragraph's kind has anyway is not said of it, nor of its words.
pub fn bare(styles: &Styles, paragraph: &mut Paragraph) {
    paragraph.own = own(styles, paragraph);
    if paragraph.rich.runs.iter().all(|run| (run.look.font, run.look.size, run.look.apart, run.look.colour) == (None, None, None, None)) { return; }
    let usual = Usual::of(styles, paragraph);
    for run in &mut paragraph.rich.runs { run.look = usual.beside(run.look); }
}

/// Room, lines and indents of what stands in lists, tables and notes would be braces in each item and cell of a Markdown text: they
/// are left out of what comes from another file. How many paragraphs had some that are seen.
pub fn plainer(styles: &Styles, paragraphs: &mut [Paragraph]) -> usize {
    let mut count = 0;
    // Nor do stops that no tab leads to.
    for paragraph in paragraphs.iter_mut().filter(|p| p.stops.is_some() && !p.text().contains('\t')) { paragraph.stops = None; }
    for paragraph in paragraphs.iter_mut().filter(|p| p.own != Says::default() && p.within.iter().any(|frame| !matches!(frame, Frame::Quote(_)))) {
        bare(styles, paragraph);
        let own = Says { page: paragraph.own.page, number: paragraph.own.number, ..Says::lacking(paragraph.own.lacks()) };
        // No room in a list that has none is what there is.
        let nothing = |room: Option<u16>| room.is_none_or(|room| room == 0 && around(paragraph) == Around::Close);
        count += usize::from(Says { above: None, below: None, ..paragraph.own } != own || !nothing(paragraph.own.above) || !nothing(paragraph.own.below));
        paragraph.own = own;
    }
    count
}

#[derive(Clone, Default)]
struct Count { there: bool, all: usize, fonts: [usize; 3], sizes: BTreeMap<u16, usize>, apart: BTreeMap<i16, usize> }

/// The kinds as more than half of their paragraphs and words look, which say then only what they have beside that.
pub fn led(was: &Styles, paragraphs: &mut [Paragraph]) -> Styles { let now = lettered(was, paragraphs); placed(&now, paragraphs) }

// Room, lines and indents as numbers, and back.
fn numbers(manner: &Manner) -> [i32; 7] {
    let line = match manner.line { Line::Part(n) => i32::from(n) * 3, Line::Least(n) => i32::from(n) * 3 + 1, Line::Exact(n) => i32::from(n) * 3 + 2 };
    [manner.above.into(), manner.below.into(), line, manner.left.into(), manner.right.into(), manner.first.into(), manner.close.into()]
}
fn told([above, below, line, left, right, first, close]: [Option<i32>; 7]) -> Says {
    let (room, aside) = (|n: Option<i32>| n.map(|n| n as u16), |n: Option<i32>| n.map(|n| n as i16));
    Says { above: room(above), below: room(below), line: line.map(|n| [Line::Part, Line::Least, Line::Exact][n as usize % 3]((n / 3) as u16)), left: aside(left), right: aside(right), first: aside(first), close: close.map(|close| close > 0), ..Says::default() }
}

// The kinds as their paragraphs stand in the text itself; those in lists, tables and notes follow, but for what they say.
fn placed(was: &Styles, paragraphs: &mut [Paragraph]) -> Styles {
    if paragraphs.iter().all(|p| p.own == Says::default()) { return *was; }
    let text = |p: &Paragraph| p.within.iter().all(|frame| matches!(frame, Frame::Quote(_))) && matches!(p.kind, Kind::Body | Kind::Title | Kind::Caption | Kind::Heading(_));
    let mut counts: [(usize, [BTreeMap<i32, usize>; 7]); SORTS.len()] = Default::default();
    let mut pages = [0; SORTS.len()];
    for paragraph in paragraphs.iter().filter(|p| text(p) && !p.text().is_empty()) {
        let (all, numbered) = &mut counts[sort(paragraph)];
        *all += 1;
        pages[sort(paragraph)] += usize::from(begins(was, paragraph));
        for (count, n) in numbered.iter_mut().zip(numbers(&was.manner(paragraph))) { *count.entry(n).or_default() += 1; }
    }
    let looks: [[i32; 7]; SORTS.len()] = core::array::from_fn(|nth| {
        let usual = numbers(&was.of(nth));
        core::array::from_fn(|which| counts[nth].1[which].iter().find(|(_, many)| **many * 2 > counts[nth].0).map_or(usual[which], |(n, _)| *n))
    });
    let mut now = *was;
    // A kind most of which begins no page begins none, and the others say that they do.
    let turned: [bool; SORTS.len()] = core::array::from_fn(|nth| was.of(nth).page && counts[nth].0 > 0 && pages[nth] * 2 <= counts[nth].0);
    for paragraph in paragraphs.iter_mut().filter(|p| turned[sort(p)]) { paragraph.page = paragraph.page.or(&begins(was, paragraph).into()); paragraph.own.page = None; }
    for nth in (0..SORTS.len()).filter(|&nth| turned[nth]) { now.all[nth].page = None; }
    for nth in (0..SORTS.len()).filter(|&nth| nth == BODY || counts[nth].0 > 0) {
        let Says { above, below, line, left, right, first, close, .. } = now.all[nth];
        let says = [above.is_some(), below.is_some(), line.is_some(), left.is_some(), right.is_some(), first.is_some(), close.is_some()];
        now.all[nth] = told(core::array::from_fn(|which| Some(looks[nth][which]).filter(|n| nth == BODY || says[which] || *n != looks[BODY][which]))).over(now.all[nth]);
    }
    // Kinds without words follow the text too.
    let looks: [[i32; 7]; SORTS.len()] = core::array::from_fn(|nth| numbers(&now.of(nth)));
    for paragraph in paragraphs.iter_mut().filter(|p| text(p)) {
        let (own, look) = (numbers(&was.manner(paragraph)), looks[sort(paragraph)]);
        paragraph.own = Says { size: paragraph.own.size, page: paragraph.own.page, number: paragraph.own.number, ..told(core::array::from_fn(|which| Some(own[which]).filter(|n| *n != look[which]))) }.over(Says::lacking(paragraph.own.lacks()));
    }
    now
}

// The same for the letters, the size and how far apart they are in their words. Notes and code follow their kind.
fn lettered(was: &Styles, paragraphs: &mut [Paragraph]) -> Styles {
    let words = |look: &Look| look.marks & CODE == 0 && look.object == 0;
    if !paragraphs.iter().any(|p| p.rich.runs.iter().any(|run| words(&run.look) && (run.look.font, run.look.size, run.look.apart) != (None, None, None))) { return *was; }
    let mut counts: [Count; SORTS.len()] = core::array::from_fn(|_| Count::default());
    for paragraph in paragraphs.iter().filter(|p| !noted(p)) {
        let (count, usual) = (&mut counts[sort(paragraph)], was.of(sort(paragraph)));
        count.there = true;
        // The heads and feet of pages are no measure for the text.
        if paragraph.raw() || crate::ends::of(paragraph).is_some() { continue; }
        for (range, look) in paragraph.rich.spans().filter(|(_, look)| words(look)) {
            count.all += range.len();
            count.fonts[look.font.unwrap_or(usual.font) as usize] += range.len();
            *count.sizes.entry(look.size.unwrap_or(usual.size)).or_default() += range.len();
            *count.apart.entry(look.apart.unwrap_or(usual.apart)).or_default() += range.len();
        }
    }
    let looks: [_; SORTS.len()] = core::array::from_fn(|nth| {
        let (count, usual) = (&counts[nth], was.of(nth));
        let font = [Font::Serif, Font::Sans].into_iter().find(|font| count.fonts[*font as usize] * 2 > count.all).filter(|_| usual.font != Font::Mono);
        (font.unwrap_or(usual.font), count.sizes.iter().find(|(_, many)| **many * 2 > count.all).map_or(usual.size, |(size, _)| *size),
            count.apart.iter().find(|(_, many)| **many * 2 > count.all).map_or(usual.apart, |(apart, _)| *apart))
    });
    let mut now = *was;
    for nth in (0..SORTS.len()).filter(|&nth| nth == BODY || counts[nth].there) {
        let ((font, size, apart), says) = (looks[nth], &mut now.all[nth]);
        // One that has what the body has goes on doing so, if that is the same.
        if nth == BODY || says.font.is_some() || font != looks[BODY].0 { says.font = Some(font); }
        if nth == BODY || says.size.is_some() || size != looks[BODY].1 { says.size = Some(size); }
        if nth == BODY || says.apart.is_some() || apart != looks[BODY].2 { says.apart = Some(apart); }
    }
    for paragraph in paragraphs.iter_mut().filter(|p| !p.raw() && !noted(p)) {
        let ((font, size, apart), usual) = (looks[sort(paragraph)], was.of(sort(paragraph)));
        for run in paragraph.rich.runs.iter_mut().filter(|run| words(&run.look)) {
            if usual.font != Font::Mono { run.look.font = Some(run.look.font.unwrap_or(usual.font)).filter(|own| *own != font); }
            run.look.size = Some(run.look.size.unwrap_or(usual.size)).filter(|own| *own != size);
            run.look.apart = Some(run.look.apart.unwrap_or(usual.apart)).filter(|own| *own != apart);
        }
    }
    now
}
