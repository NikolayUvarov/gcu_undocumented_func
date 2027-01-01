//! A paragraph as lines of a width (258-APP-0343): its characters with their looks, pictures among them, where its lines end,
//! and the glyphs of each. No system calls: tested on the host by tests/write_pdf_host.rs.
use super::figures::{self, Laid};
use super::flow::Piece;
use super::tabs::{self, Tab, Track, ENDLESS};
use super::*;
use crate::changes::HUES;
use crate::stops::{self, Lead, Side};
use alloc::string::String;
use alloc::vec::Vec;
use mind::breaking::{cuts, even, filled, spread, sure, wide, Cut, Measured, Room, Words};
use mind::faces::{Fonts, Set, Shape, Way};
use mind::picture;
use mind::shape::{mark, unseen};
use crate::pose::Pose;
use crate::site::{Down, Site, Wrap};

/// A line whose spaces would grow by more than so many times their width is not spread.
const SPREAD: i64 = 3;
/// So many characters are measured at once, fewer of large ones: the places of more of them would not fit into a number.
const LONG: usize = 20_000;
const LARGE: usize = 8_000_000;
/// A tab among the characters: a space of its own kind, which no line is parted at but by where it leads.
const TAB: char = '\u{2003}';
/// The narrowest a picture gets in a table's column.
const NARROW: i32 = 48 * POINT;
/// The room between a picture at the text's edge and the words beside it, and below it; where they would have less than `LEAST`
/// there are none.
pub const GAP: i32 = 9 * POINT;
pub const BELOW: i32 = 4 * POINT;
pub const LEAST: i32 = 72 * POINT;

/// How a character is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dress { pub way: Way, /** How much farther it is to the next one than the font has it. */ pub apart: i32, /** The size of its capitals: a small one is as large as its line is for these. */ pub full: u16, /** How far a line goes up and down for it. */ pub tall: [i32; 2], /** How far above the line it stands. */ pub up: i32, pub ink: u32, pub behind: Option<u32>, pub under: bool, pub struck: bool, pub link: Id }
impl Dress {
    /// Of a small letter in small capitals.
    fn little(self) -> Self { Self { way: Way { size: self.way.size * 4 / 5, ..self.way }, ..self } }
}

/// A picture among the characters: which it is of them, its own size here, and the thing it is; `site`: where it stands, if it is none
/// of the words: then `x` and `y` are that, from where the first line begins and from its top on, and else `y` is how far its foot is below
/// that of the letters; `fixed`: `y` is from the sheet's upper
/// edge on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown { pub at: usize, pub wide: i32, pub high: i32, /** How wide and how high it is itself: one that is turned takes more room. */ pub own: [i32; 2], pub thing: Id, pub site: Option<Site>, pub x: i32, pub y: i32, pub fixed: bool, /** Where the text it is measured from begins, from where the first line does, and how wide that is. */ pub text: [i32; 2], /** The words of a head or a foot leave no room for one that is so high. */ pub loose: bool }
impl Shown {
    pub fn aside(&self) -> bool { self.site.is_some() }
    /// The words leave room for it.
    pub fn takes(&self) -> bool { !self.loose && self.site.is_some_and(|site| site.wrap.takes()) }
    /// It stands over the words, or behind them.
    pub fn over(&self) -> bool { self.site.is_some_and(|site| site.wrap == Wrap::Over) }
    pub fn behind(&self) -> bool { self.loose || self.site.is_some_and(|site| site.wrap == Wrap::Behind) }
    /// How far down it stands beside a first line at `y`.
    pub fn top(&self, y: i32) -> i32 { if self.fixed { self.y } else { y + self.y } }
}

/// What a picture takes of the room of lines: from where to where across it, and below the top of the first one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notch { pub left: i32, pub right: i32, pub from: i32, pub to: i32 }

/// Where a line of this height goes that would begin at `y`: how far down, the parts of the room that are left to it there, each with
/// where it begins and how wide it is, and from where on those are others.
fn beside(notches: &[Notch], mut y: i32, high: i32, whole: i32) -> (i32, Vec<(i32, i32)>, i32) {
    loop {
        let mut taken: Vec<(i32, i32)> = notches.iter().filter(|one| one.from < y + high && one.to > y).map(|one| (one.left, one.right)).collect();
        if taken.is_empty() { let until = notches.iter().map(|one| one.from - high + 1).filter(|&at| at > y).min().unwrap_or(i32::MAX); return (y, alloc::vec![(0, whole)], until); }
        taken.sort_unstable();
        let (mut free, mut from) = (Vec::new(), 0);
        for (left, right) in taken.into_iter().chain([(whole, whole)]) {
            if left.min(whole) - from >= LEAST { free.push((from, left.min(whole) - from)); }
            from = from.max(right);
        }
        let until = notches.iter().flat_map(|one| [one.to, one.from - high + 1]).filter(|&at| at > y).min().unwrap_or(i32::MAX);
        if !free.is_empty() || until == i32::MAX { if free.is_empty() { free.push((0, whole)); } return (y, free, until); }
        y = until;
    }
}

/// Characters `from..to` on a line, `x` from the paragraph's left edge; `wide`: the room its words are spread over, 0 as they
/// are; `spaced`: a space parts it from the next one; `up` and `down`: how far it goes from where its letters stand; `over`: how much
/// of `x` a picture at its left takes; `gap`: how much of `up` is beside pictures that leave no room for words; `joined`: the next line
/// stands beside it, behind a picture; `part`: from where to where the room of such lines goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line { pub from: usize, pub to: usize, pub x: i32, pub wide: i32, pub hyphen: bool, pub spaced: bool, pub up: i32, pub down: i32, pub over: i32, pub gap: i32, pub joined: bool, pub part: Option<(i32, i32)> }

/// Lines beside one another, their glyphs, and where the words go on.
struct Row { lines: Vec<Line>, pub sets: Vec<Set>, next: usize }
/// So many characters are looked at for one of them.
const ROW: usize = 2_000;

/// The room a paragraph is set in, from `x` on and so wide, and how far its lines are from its left, its right, and the first one
/// from the others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stand { pub x: i32, pub wide: i32, pub left: i32, pub right: i32, pub first: i32 }

/// What begins within a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn { Page, Column }
impl Turn { fn of(kept: &Kept) -> Option<Self> { match kept.what.as_str() { "page break" => Some(Self::Page), "column break" => Some(Self::Column), _ => None } } }
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turns { pub first: Option<Turn>, pub within: Vec<(usize, Turn)>, pub last: Option<Turn> }

/// A paragraph's characters, which are not all of those in the document: `at` says at which byte of its text each stands.
#[derive(Clone)]
pub struct Text { /** It stands in the head or the foot of pages. */ end: bool, /** The places of the numbers that only the pages tell, where they were not known. */ pub counts: Vec<(usize, Told)>, /** So many characters are the number of a heading, which is none of its text. */ pub lead: usize, /** It is a line of the list of contents whose title is `paragraph`: that of this heading. */ pub head: Option<usize>, /** How its lines stand. */ align: Align, pub paragraph: usize, /** The bytes of its text. */ pub bytes: usize, /** So many lines stand elsewhere, and the next one begins with this character. */ pub rest: (usize, usize), pub style: Style, pub fixed: bool, pub chars: Vec<char>, pub at: Vec<u32>, /** Characters with something unseen before them, and the byte that begins at. */ pub begins: Vec<(usize, u32)>, after: u32, dresses: Vec<(usize, Dress)>, /** Some of its words have letters or a size of their own. */ varied: bool, /** Some are farther apart than their font has them, or closer. */ apart: bool, pub pictures: Vec<Shown>, /** Those among its characters, each as it is on its line. */ pub tabs: Vec<Tab>, /** The notes named, and by which character. */ pub notes: Vec<(usize, Id)>, pub lines: Vec<Line>, pub stand: Stand, /** What pictures at the text's edges take of the room of its lines. */ pub notches: Vec<Notch>, /** What stands in the boxes among its pictures. */ pub inside: Vec<(Id, Rc<Piece>)>, /** The words in its figures. */ figured: Vec<(Id, Vec<Laid>)>, /** The glyphs its lines were made of. */ pub sets: Vec<Set>, /** Where a page or a column ends within it: before its words, behind a character that ends a line, behind all of them. */ pub turns: Turns }

impl Text {
    /// `room`: how wide it may be, which a picture is made to fit in.
    pub fn new(set: &Setting, nth: usize, small: bool, room: i32) -> Self { Self::made(set, nth, &set.document.paragraphs[nth], small, room) }
    /// The line that a list of contents has for a heading: `line` has its words, and behind them the number of its page stands at the
    /// end of the room.
    pub fn listed(set: &Setting, nth: usize, head: usize, line: &Paragraph, small: bool, room: i32) -> Self {
        let mut text = Self::made(set, nth, line, small, room);
        (text.head, text.bytes) = (Some(head), set.document.paragraphs[nth].text().len());
        text.add('\t', text.after);
        if let Some(tab) = text.tabs.last_mut() { tab.told = Some((Side::Right, Lead::Dots)); }
        text.counts.push((text.chars.len(), Told::Head(head)));
        text.push("…", text.after);
        if let Some(last) = text.dresses.last_mut() { last.0 = text.chars.len(); }
        // All of it is one place of the title.
        text.at.fill(text.bytes as u32);
        text.begins.clear();
        text
    }
    /// The same of another paragraph that stands for that one.
    pub fn made(set: &Setting, nth: usize, paragraph: &Paragraph, small: bool, room: i32) -> Self {
        let style = Style::of(&set.document.styles, paragraph, small);
        let count = paragraph.text().len();
        let mut text = Self { end: crate::ends::of(paragraph).is_some(), counts: Vec::new(), lead: 0, head: None, align: Align::Own, paragraph: nth, bytes: count, rest: (0, 0), style, fixed: paragraph.kind == Kind::Code, chars: Vec::with_capacity(count), at: Vec::with_capacity(count), begins: Vec::new(), after: 0, dresses: Vec::new(), varied: false, apart: false, pictures: Vec::new(), tabs: Vec::new(), notes: Vec::new(), lines: Vec::new(), stand: Stand::default(), notches: Vec::new(), inside: Vec::new(), figured: Vec::new(), sets: Vec::new(), turns: Turns::default() };
        // It looks as the kind does, whatever the first words do.
        if let Some(number) = set.numbers.head(nth) {
            let dress = text.dress_of(Look { marks: text.style.marks, ..Look::default() });
            text.digits(number, dress);
            for c in crate::headings::gap(set.document, paragraph).sign().chars() {
                if c == '\t' { text.tabs.push(Tab { at: text.chars.len(), wide: 0, lead: Lead::None, side: Side::Left, over: false, told: None }); }
                text.chars.push(if c == '\t' { TAB } else { c });
                text.at.push(0);
            }
            text.lead = text.chars.len();
            text.dressed_to(0, dress);
        }
        let mut tags = 0;
        // Up to where there is something that is seen: a page that ends behind all of it leaves no line for the next one.
        let turns = !small && !paragraph.within.iter().any(Frame::cages);
        let until = if !turns { 0 } else { paragraph.rich.spans().filter(|(_, look)| !matches!(set.document.get(look.object), Some(Thing::Kept(kept)) if kept.stands != Stands::Words && kept.drawn.is_none() && kept.what != "tab")).map(|(range, _)| range.end).last().unwrap_or(0) };
        // Not within a cell or a note, one that is none of the words may be wider than the text.
        let loose = !small && !paragraph.within.iter().any(|frame| matches!(frame, Frame::Cell(_) | Frame::Note(_) | Frame::Box(_)));
        for (range, mut look) in paragraph.rich.spans() {
            look.marks |= tags;
            // A picture is not underlined.
            if !matches!(set.document.get(look.object), Some(Thing::Image { .. } | Thing::Box(_) | Thing::Kept(Kept { drawn: Some(_), .. }))) { look.marks = cased(look.marks | text.style.marks); }
            let from = text.chars.len();
            let mut dress = text.changed(set, look.change, text.dress_of(look));
            let (at, mut little) = (range.start as u32, false);
            match set.document.get(look.object) {
                Some(Thing::Image { from, words, width, site, pose, .. }) => match (set.size)(from).filter(|&(w, h)| w > 0 && h > 0) {
                    Some(own) => text.picture(own, (*width, pose), *site, look.object, at, set, if site.is_some() && loose { room.max(set.sheet.width) } else { room }),
                    None => { text.push(if words.is_empty() { from } else { words }, at); if look.change == 0 { dress.ink = BAR; } }
                },
                // How high it is its words tell.
                Some(Thing::Box(one)) => if !small && set.boxes.get(&look.object).is_some_and(|called| (called.paragraph, called.at) == (nth, range.start)) {
                    text.hole(at);
                    let wide = long(one.wide.into()).min(if loose { room.max(set.sheet.width) } else { room });
                    text.pictures.push(Shown { at: text.chars.len(), wide, high: 0, own: [wide, 0], thing: look.object, site: Some(one.site), x: 0, y: 0, fixed: false, text: [0; 2], loose: false });
                    text.chars.push(OBJECT);
                    text.at.push(at);
                },
                Some(Thing::Note(_)) => {
                    text.notes.push((text.chars.len(), look.object));
                    text.push(&alloc::format!("{}", set.notes.get(&look.object).map_or(0, |note| note.0)), at);
                    dress = text.raised(dress, text.size_of(look));
                }
                Some(Thing::Kept(kept)) if kept.stands == Stands::Words => text.push(&kept.words, at),
                Some(Thing::Count(count)) => match set.shows.of(*count) {
                    Some(number) => text.push(&alloc::format!("{number}"), at),
                    None => { if !text.end { text.counts.push((text.chars.len(), Told::Count(*count))); } text.push("…", at); }
                },
                Some(Thing::Nth { is, .. }) => text.push(&crate::series::shown(*is), at),
                Some(Thing::Refer { by, is, .. }) => {
                    if look.link == 0 { dress.link = look.object; }
                    if *by != By::Page || !is.is_empty() { text.push(is, at); }
                    else if let Some(page) = set.told(Told::Refer(look.object)).filter(|_| text.end) { text.push(&alloc::format!("{page}"), at); }
                    else { if !text.end { text.counts.push((text.chars.len(), Told::Refer(look.object))); } text.push("…", at); }
                }
                Some(Thing::Tag(tag)) => match does(tag) { Some(Does::Break) => text.add(HARD, at), Some(Does::Begins(mark)) => tags |= mark, Some(Does::Ends(mark)) => tags &= !mark, None => {} },
                Some(Thing::Kept(kept)) if kept.what == "tab" => { text.add('\t', at); if let Some(tab) = text.tabs.last_mut() { tab.told = stops::led(&kept.file); } }
                Some(Thing::Kept(Kept { drawn: Some(figure), .. })) => {
                    let sides = (figure.wide.max(1).into(), figure.high.max(1).into());
                    // Those over the words and behind them are where they are, and no smaller than they are.
                    let free = figure.site.is_some_and(|site| !site.wrap.takes());
                    text.stands((sides, sides), figure.site, look.object, at, set, if free { None } else if figure.site.is_some() && loose { Some(room.max(set.sheet.width)) } else { Some(room) });
                    if let Some(own) = text.pictures.last_mut().filter(|own| own.site.is_none()) { own.y = (i64::from(figure.lower) * i64::from(own.high) / sides.1) as i32; }
                }
                Some(Thing::Kept(kept)) if turns && Turn::of(kept).is_some() => {
                    let turn = Turn::of(kept);
                    if range.start >= until { text.turns.last = turn; } else if text.chars.len() == text.lead { text.turns.first = turn; } else { text.add(HARD, at); text.turns.within.extend(turn.map(|turn| (text.chars.len() - 1, turn))); }
                }
                // What a page has no place for: places of comments, charts.
                Some(Thing::Kept(_) | Thing::Spot(_)) => {}
                _ if look.marks & (CAPITALS | SMALL) != 0 => for (nth, c) in paragraph.rich.text[range.clone()].char_indices() {
                    // Small letters are capitals, which are smaller than the others where those are wanted.
                    let small = look.marks & CAPITALS == 0 && !c.to_uppercase().eq([c]);
                    if small != little { text.dressed_to(from, if little { dress.little() } else { dress }); little = small; }
                    for one in c.to_uppercase() { text.put(one, at + nth as u32, c.len_utf8() as u32); }
                },
                _ => for (nth, c) in paragraph.rich.text[range.clone()].char_indices() { text.add(c, at + nth as u32); },
            }
            if look.object != 0 && look.marks & (CAPITALS | SMALL) != 0 { for c in &mut text.chars[from..] { *c = capital(*c); } }
            if little { dress = dress.little(); }
            let to = text.chars.len();
            if to > from && look.object != 0 { text.after = range.end as u32; }
            text.dressed_to(from, dress);
        }
        text.hole(count as u32);
        text.varied = text.dresses.iter().any(|(_, dress)| dress.tall != [style.up, style.down]);
        text.apart = text.dresses.iter().any(|(_, dress)| dress.apart != 0);
        // The end is a character of its own, if it was changed.
        if set.document.change(paragraph.end).is_some() {
            let dress = text.changed(set, paragraph.end, text.dress_of(Look::default()));
            text.chars.push('¶');
            text.at.push(count as u32);
            text.dresses.push((text.chars.len(), dress));
        }
        text
    }

    // A heading's number, as words of its kind look.
    fn digits(&mut self, number: &str, dress: Dress) {
        let cases = self.style.marks & (CAPITALS | SMALL);
        for c in number.chars() {
            let from = self.chars.len();
            if cases == 0 { self.chars.push(c); } else { self.chars.extend(c.to_uppercase()); }
            self.at.resize(self.chars.len(), 0);
            self.dressed_to(from, if cases == SMALL && !c.to_uppercase().eq([c]) { dress.little() } else { dress });
        }
    }
    // The last characters, those behind `from` of which nothing is said yet, look so.
    fn dressed_to(&mut self, from: usize, dress: Dress) {
        let (to, said) = (self.chars.len(), self.dresses.last().map_or(0, |last| last.0));
        if to > from.max(said) { match self.dresses.last_mut() { Some(last) if last.1 == dress => last.0 = to, _ => self.dresses.push((to, dress)) } }
    }

    // Words that were put in or taken out: in the colour of who did it, a line under them or through them.
    fn changed(&self, set: &Setting, id: Id, dress: Dress) -> Dress {
        let Some(change) = set.document.change(id) else { return dress };
        Dress { ink: HUES[set.hands.hue(change, HUES.len())], under: dress.under || change.came.is_some(), struck: dress.struck || change.gone.is_some(), ..dress }
    }

    fn dress_of(&self, look: Look) -> Dress {
        let has = |mark| look.marks & mark != 0;
        let rgb = |c: [u8; 3]| u32::from_be_bytes([0, c[0], c[1], c[2]]);
        let mut face = look.font.filter(|_| !self.fixed).map_or(self.style.face, |font| self.style.face_of(font));
        if has(STRONG) { face = face.bold(); }
        if has(EMPHASIS) { face = face.slanted(); }
        let around = self.size_of(look);
        // Those of one width look larger than others of their size; a line is as high for them as for the others.
        let tall = self.style.tall(Way { face, size: around, ..Way::default() });
        let mut size = around;
        if has(CODE) { (face, size) = (Face::Mono, if look.size.is_some() { size } else { size * 7 / 8 }); }
        let ink = look.colour.map_or(if look.link != 0 { LINK } else { self.style.ink }, rgb);
        let apart = if self.fixed { 0 } else { look.apart.map_or(self.style.apart, |apart| twips(apart.into())) };
        let dress = Dress { way: Way { face, size, ..Way::default() }, apart, full: size, tall, up: 0, ink, behind: look.behind.map(rgb), under: has(UNDERLINE) || look.link != 0, struck: has(STRUCK), link: look.link };
        if has(RAISED) { self.raised(dress, around) } else if has(LOWERED) { Dress { up: -(around as i32 * PIXEL * 14 / 100), ..self.raised(dress, around) } } else { dress }
    }
    /// The size of words that look so, in 16ths of a point.
    fn size_of(&self, look: Look) -> u16 { look.size.filter(|_| !self.fixed).map_or(self.style.size, |size| (size as u32 * 4 / 5) as u16) }
    /// `around`: the size of the letters beside it.
    fn raised(&self, dress: Dress, around: u16) -> Dress { Dress { way: Way { size: dress.way.size * 5 / 8, ..dress.way }, full: dress.way.size * 5 / 8, up: around as i32 * PIXEL * 33 / 100, ..dress } }

    // How the characters look, one after another; for no characters how the one there does, or the last.
    fn over(&self, range: Range<usize>) -> impl Iterator<Item = &Dress> + '_ {
        let first = self.dresses.partition_point(|&(end, _)| end <= range.start).min(self.dresses.len().saturating_sub(1));
        let last = self.dresses.partition_point(|&(end, _)| end < range.end).max(first) + 1;
        self.dresses[first..last.min(self.dresses.len())].iter().map(|(_, dress)| dress)
    }
    /// How far a line goes up and down for the letters in it, or for the paragraph's if it has none.
    fn tall(&self, range: Range<usize>) -> [i32; 2] {
        let own = [self.style.up, self.style.down];
        if !self.varied { return own; }
        // Spaces and tabs make a line with words no higher, as in Word and LibreOffice.
        let [mut words, mut spaces] = [None::<[i32; 2]>; 2];
        let mut from = range.start;
        for (nth, dress) in self.over(range.clone()).enumerate() {
            let to = self.dressed(from).max(from).min(range.end);
            let all = if nth > 0 && from >= to || self.chars[from.min(to)..to].iter().all(|c| matches!(*c, ' ' | TAB)) { &mut spaces } else { &mut words };
            *all = Some(all.map_or(dress.tall, |high| [high[0].max(dress.tall[0]), high[1].max(dress.tall[1])]));
            from = to;
        }
        words.or(spaces).unwrap_or(own)
    }
    // The same with the pictures that stand in it.
    fn highest(&self, range: Range<usize>) -> [i32; 2] {
        let own = self.tall(range.clone());
        self.pictures.iter().filter(|picture| !picture.aside() && range.contains(&picture.at)).fold(own, |[up, down], picture| [up.max(picture.high - picture.y), down.max(picture.y)])
    }
    /// The most characters that are measured at once.
    fn long(&self) -> usize { LONG.min(LARGE / self.dresses.iter().map(|(_, dress)| dress.way.size).max().unwrap_or(1).max(1) as usize) }

    /// The character that a byte of the text is: of the first one that behind the number.
    pub fn nth(&self, byte: usize) -> usize { self.at.partition_point(|&at| (at as usize) < byte).max(self.lead) }

    // Before a character of the byte `at`.
    fn hole(&mut self, at: u32) { if at > self.after { self.begins.push((self.chars.len(), self.after)); self.after = at; } }
    fn push(&mut self, words: &str, at: u32) { for c in words.chars() { self.add(c, at); } }
    fn add(&mut self, c: char, at: u32) { self.put(c, at, c.len_utf8() as u32); }
    // `len`: how many bytes of the text it is.
    fn put(&mut self, c: char, at: u32, len: u32) {
        match c {
            '\n' if self.fixed => {}
            // To the next of its columns, which are 4 wide.
            '\t' if self.fixed => {
                self.hole(at);
                let column = self.chars.iter().rev().take_while(|&&c| c != '\n').count();
                for _ in 1..4 - column % 4 { self.chars.push(' '); self.at.push(at); }
            }
            _ => {}
        }
        let after = at + len;
        let c = match c { '\n' if self.fixed => '\n', SOFT => ' ', HARD => '\n', '\t' if self.fixed => ' ', '\t' => TAB, TAB => ' ', OBJECT => return, c if c.is_control() => return, c => c };
        self.hole(at);
        if c == TAB { self.tabs.push(Tab { at: self.chars.len(), wide: 0, lead: Lead::None, side: Side::Left, over: false, told: None }); }
        self.chars.push(c);
        self.at.push(at);
        self.after = after;
    }

    // A picture has 96 dots an inch, unless the document says how much of the text's width it takes.
    #[allow(clippy::too_many_arguments)]
    fn picture(&mut self, (w, h): (u32, u32), (width, pose): (u8, &Pose), site: Option<Site>, thing: Id, at: u32, set: &Setting, room: i32) {
        let own = if *pose == Pose::default() { (w as i64 * POINT as i64 * 3 / 4, h as i64 * POINT as i64 * 3 / 4) } else { let (w, h) = pose.shown((w, h)); ((w * POINT as f32 * 0.75) as i64, (h * POINT as f32 * 0.75) as i64) };
        let own = if width > 0 { let wide = set.sheet.wide() as i64 * width as i64 / 100; (wide, own.1 * wide / own.0.max(1)) } else if site.is_some() { let wide = own.0.min(set.sheet.wide() as i64); (wide, own.1 * wide / own.0.max(1)) } else { own };
        let around = if pose.turn == 0 { own } else { let (wide, high) = pose.around((own.0 as f32, own.1 as f32)); (wide as i64, high as i64) };
        self.stands((own, around), site, thing, at, set, Some(room));
    }
    // One that is so large itself, and takes so much room; `room`: how wide it may be.
    #[allow(clippy::too_many_arguments)]
    fn stands(&mut self, (own, around): ((i64, i64), (i64, i64)), site: Option<Site>, thing: Id, at: u32, set: &Setting, room: Option<i32>) {
        // It is no higher than a page with a line of text on it, or than the sheet if the words leave no room for it.
        let most = self.most(set);
        // In a foot, whose top is where its lines leave it, one with a place on the sheet has that place and the words theirs.
        let foot = crate::ends::of(&set.document.paragraphs[self.paragraph]).is_some_and(|end| end.foot);
        let loose = self.end && site.is_some_and(|site| site.wrap.takes() && (around.1 > most as i64 || foot && matches!(site.down, Down::Sheet(_))));
        let most = if loose || site.is_some_and(|site| !site.wrap.takes()) { set.sheet.height } else { most };
        let (wide, high) = match room { Some(room) => picture::shrunk((around.0.max(1) as usize, around.1.max(1) as usize), (room.max(1) as usize, most as usize)), None => (around.0.max(1) as usize, around.1.max(1) as usize) };
        let (wide, high) = (wide as i32, high as i32);
        let own = if own == around { [wide, high] } else { [own.0, own.1].map(|side| (side * wide as i64 / around.0.max(1)).max(1) as i32) };
        // Those that words stand beside have a page together, others stand among the words.
        let site = site.filter(|site| !self.fixed && (loose || !site.wrap.takes() || self.pictures.iter().filter(|other| other.takes()).map(|other| other.high + BELOW).sum::<i32>() + high <= most));
        self.hole(at);
        self.pictures.push(Shown { at: self.chars.len(), wide, high, own, thing, site, x: 0, y: 0, fixed: false, text: [0; 2], loose });
        self.chars.push(OBJECT);
        self.at.push(at);
        // A row is not parted beside one: where a cell's others are too high for it, it stands among the words as well.
        let within = set.document.paragraphs[self.paragraph].within.iter().any(|frame| matches!(frame, Frame::Cell(_)));
        let hung = |one: &Shown| one.takes() && !matches!(set.document.get(one.thing), Some(Thing::Box(_)));
        let beside = self.pictures.iter().filter(|one| hung(one)).map(|one| one.high + BELOW).sum::<i32>();
        let among = self.pictures.iter().filter(|one| one.site.is_none()).map(|one| one.high).max().unwrap_or(0);
        if within && beside > 0 && beside + among > most { for one in self.pictures.iter_mut().filter(|one| hung(one)) { one.site = None; } }
    }

    fn most(&self, set: &Setting) -> i32 { (if self.end { margins::most(&set.sheet) } else { set.high() } - (2 * self.style.size as i32 * PIXEL).max(self.style.up + self.style.down)).max(POINT) }
    /// What stands in its boxes and in its figures is laid. One that words stand beside takes no more of a page than there is; there may be none left for it.
    pub fn boxed(&mut self, set: &Setting, fonts: &mut Fonts) {
        for nth in 0..self.pictures.len() {
            let thing = self.pictures[nth].thing;
            let (Some(Thing::Box(one)), Some(called)) = (set.document.get(thing), set.boxes.get(&thing)) else { continue };
            let piece = super::table::boxed(set, called.range.clone(), &one.walls, self.pictures[nth].wide, fonts);
            let most = self.most(set);
            let others = self.pictures.iter().filter(|other| other.takes() && other.thing != thing).map(|other| other.high + BELOW).sum::<i32>();
            let own = &mut self.pictures[nth];
            own.high = piece.high;
            if own.takes() { own.high = own.high.min(most); own.loose = others > 0 && others + own.high > most; }
            self.inside.push((thing, Rc::new(piece)));
        }
        for picture in &self.pictures {
            let Some(figure) = set.document.figure(picture.thing).filter(|figure| !figure.inner.is_empty()) else { continue };
            self.figured.push((picture.thing, figures::laid(set, figure, fonts)));
        }
    }
    /// Words in one of its figures.
    pub fn laid(&self, picture: &Shown, nth: usize) -> Option<&Laid> { self.figured.iter().find(|one| one.0 == picture.thing)?.1.iter().find(|one| one.nth == nth) }
    /// What stands in one of its pictures, if that is a box.
    pub fn inside(&self, picture: &Shown) -> Option<&Rc<Piece>> { self.inside.iter().find(|one| one.0 == picture.thing).map(|one| &one.1) }
    /// Whether some of its words are numbers that only the pages tell, those of its boxes and its figures too.
    pub fn counted(&self) -> bool { !self.counts.is_empty() || self.inside.iter().map(|(_, piece)| piece).chain(self.figured.iter().flat_map(|one| one.1.iter().map(|laid| &laid.piece))).any(|piece| piece.counted()) }

    pub fn dress(&self, at: usize) -> Dress {
        let nth = self.dresses.partition_point(|&(end, _)| end <= at).min(self.dresses.len().saturating_sub(1));
        self.dresses.get(nth).map_or_else(|| self.dress_of(Look::default()), |&(_, dress)| dress)
    }
    /// The characters around `at` that are set as it is.
    pub fn dressed(&self, at: usize) -> usize { self.dresses.get(self.dresses.partition_point(|&(end, _)| end <= at)).map_or(self.chars.len(), |&(end, _)| end) }

    // The glyphs of some characters in their places from the first one on.
    fn set(&self, range: Range<usize>, fonts: &mut Fonts) -> (Vec<Set>, i32) {
        let (mut sets, mut width) = fonts.set(&self.chars[range.clone()], &|i| self.dress(range.start + i).way);
        if self.apart { (sets, width) = self.parted(&range, sets, fonts); }
        if self.pictures.is_empty() && self.tabs.is_empty() { return (sets, width); }
        let mut more = 0;
        for set in &mut sets {
            set.x += more;
            // How wide a tab is only its line says.
            if self.tab(range.start + set.at).is_some() { more -= set.advance; (set.advance, set.shape) = (0, Shape::Nothing); continue; }
            let Some(picture) = self.pictures.iter().find(|picture| picture.at == range.start + set.at) else { continue };
            let wide = if picture.aside() { 0 } else { picture.wide };
            more += wide - set.advance;
            (set.advance, set.shape) = (wide, Shape::Nothing);
        }
        (sets, width + more)
    }

    // The same with each letter as far from the next one as it is said (000-APP-0422): a mark stays with its letter, and no two are one sign.
    fn parted(&self, range: &Range<usize>, sets: Vec<Set>, fonts: &mut Fonts) -> (Vec<Set>, i32) {
        let chars = &self.chars[range.clone()];
        let letter = |at: usize| !mark(chars[at]) && !unseen(chars[at]);
        let (mut out, mut from, mut pen, mut more) = (Vec::with_capacity(sets.len()), 0, 0, 0);
        while from < sets.len() {
            let at = sets[from].at;
            let to = from + 1 + sets[from + 1..].iter().take_while(|set| set.at == at || !letter(set.at)).count();
            let end = sets.get(to).map_or(chars.len(), |next| next.at);
            let apart = if matches!(chars[at], TAB | OBJECT) { 0 } else { self.dress(range.start + at).apart };
            let own: i32 = sets[from..to].iter().map(|set| set.advance).sum();
            if apart != 0 && (at + 1..end).any(letter) {
                let (was, mut first) = (pen, at);
                while first < end {
                    let next = (first + 1..end).find(|&at| letter(at)).unwrap_or(end);
                    let (one, wide) = fonts.set(&chars[first..next], &|i| self.dress(range.start + first + i).way);
                    let wider = apart.max(-wide);
                    out.extend(one.into_iter().map(|set| Set { at: first + set.at, x: pen + set.x, ..set }));
                    if let Some(last) = out.last_mut() { last.advance += wider; }
                    pen += wide + wider;
                    first = next;
                }
                more += pen - was - own;
            } else {
                let wider = apart.max(-own);
                out.extend(sets[from..to].iter().map(|set| Set { x: set.x + more, ..*set }));
                if let Some(last) = out.last_mut() { last.advance += wider; }
                (pen, more) = (pen + own + wider, more + wider);
            }
            from = to;
        }
        (out, pen)
    }

    /// The tab that a character is.
    pub fn tab(&self, at: usize) -> Option<&Tab> { self.tabs.binary_search_by_key(&at, |tab| tab.at).ok().map(|nth| &self.tabs[nth]) }
    // Those among some characters.
    fn among(tabs: &[Tab], range: &Range<usize>) -> Range<usize> { tabs.partition_point(|tab| tab.at < range.start)..tabs.partition_point(|tab| tab.at < range.end) }

    // The parts between the ends that the writer gave to lines.
    fn parts(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        let mut from = 0;
        self.chars.split(|&c| c == '\n').map(move |part| { let own = from..from + part.len(); from = own.end + 1; own })
    }
    fn plain(&self) -> Way { self.style.way() }
    fn measured(&self, range: Range<usize>, fonts: &mut Fonts) -> (Measured, Vec<Set>) {
        let sets = self.set(range.clone(), fonts).0;
        let mut hyphen = fonts.width('-', self.plain());
        // A hyphen is as large as the word it parts, whichever that will be.
        if self.varied { for dress in self.over(range.clone()) { hyphen = hyphen.max(fonts.width('-', dress.way)); } }
        (Measured::new(&self.chars[range], &sets, fonts.width(' ', self.plain()), hyphen), sets)
    }

    // Whose stops its tabs have.
    fn stopped(&self) -> Option<usize> { if self.head.is_none() { Some(self.paragraph) } else { None } }
    /// The least width it can be set in without words that are parted, and the one its lines need to be whole; `left` and
    /// `first`: how far in they stand, which is in neither.
    pub fn widths(&self, set: &Setting, [left, first]: [i32; 2], fonts: &mut Fonts) -> (i32, i32) {
        let (mut least, mut most, long) = (0, 0, self.long());
        let track = Track::new(set, self.stopped(), [left, first], ENDLESS, ENDLESS);
        for part in self.parts() {
            let mut whole = 0i32;
            for range in part.clone().step_by(long).map(|from| from..(from + long).min(part.end)) {
                let m = self.measured(range.clone(), fonts).0;
                let own = Self::among(&self.tabs, &range);
                if !own.is_empty() {
                    let from = track.begins(range.start == 0);
                    let (word, x) = tabs::widths(&self.chars[range.clone()], range.start, &m, &track, from.saturating_add(whole).min(ENDLESS), &set.hyphens, &self.tabs[own]);
                    (least, whole) = (least.max(word), x - from);
                    continue;
                }
                whole = whole.saturating_add(m.x[range.len()]);
                let mut from = 0;
                for cut in cuts(&self.chars[range.clone()], &set.hyphens, Words::Whole).into_iter().chain([Cut { end: range.len(), next: range.len(), hyphen: false }]) { least = least.max(m.width(from, cut)); from = cut.next; }
            }
            most = most.max(whole);
        }
        // A picture is made smaller before a word is parted.
        for picture in &self.pictures {
            if picture.takes() { (least, most) = (least.max(picture.wide.min(NARROW)), most.saturating_add(picture.wide + GAP)); } else if !picture.aside() && picture.wide == least { least = least.min(NARROW); }
        }
        (least, most)
    }

    /// Makes its lines, `room` wide, the first one narrower by `aside`: it stands so much farther in.
    pub fn lay(&mut self, set: &Setting, room: i32, aside: i32, align: Align, fonts: &mut Fonts) {
        let (whole, long) = (room, self.long());
        let (mut lines, mut kept, mut tabs) = (self.lines.clone(), self.sets.clone(), self.tabs.clone());
        // Lines that are there stay, and the others begin behind them.
        let begins = self.rest.1;
        lines.truncate(self.rest.0);
        kept.truncate(kept.partition_point(|set| set.at < begins));
        let left = self.stand.left;
        let mut track = Track::new(set, self.stopped(), [left, aside], left + whole, self.stand.wide);
        // How far down the next line begins, and how high one is mostly.
        let (mut y, usual) = (0, self.style.up + self.style.down);
        for part in self.parts().filter(|part| part.end >= begins).map(|part| part.start.max(begins)..part.end) {
            if self.fixed {
                let range = part;
                let cells = (room / fonts.width('0', self.plain()).max(1)).max(1) as usize;
                let mut from = range.start;
                loop {
                    let to = (from + cells).min(range.end);
                    // At the last space that fits, else where the room ends.
                    let to = if to < range.end { self.chars[from..to].iter().rposition(|&c| c == ' ').map_or(to, |at| from + at + 1) } else { to };
                    let to = if to < range.end { (from + 1..=to).rev().find(|&at| !mark(self.chars[at])).unwrap_or(to) } else { to };
                    let Style { up, down, .. } = self.style;
                    lines.push(Line { from, to, x: 0, wide: 0, hyphen: false, spaced: false, up, down, over: 0, gap: 0, joined: false, part: None });
                    from = to;
                    if from >= range.end { break; }
                }
                self.ends(&mut lines, range.end);
                continue;
            }
            let mut range = part.start..part.end.min(part.start + long);
            // How much farther down the next line has to begin, and how high it is at least.
            let (mut lower, mut tall) = (0, usual);
            let all = whole;
            loop {
                let (top, free, until) = beside(&self.notches, y + lower, tall, all);
                // At both sides of a picture.
                if free.len() > 1 {
                    let row = self.row(set, &range, part.end, (&free, aside, align), &mut tabs, fonts);
                    let [up, down] = [row.lines.iter().map(|line| line.up).max().unwrap_or(0), row.lines.iter().map(|line| line.down).max().unwrap_or(0)];
                    if row.lines.is_empty() { lower = until - y; continue; }
                    if up + down > tall && { let own = beside(&self.notches, top, up + down, all); (own.0, &own.1) != (top, &free) } { tall = up + down; continue; }
                    let count = row.lines.len();
                    lines.extend(row.lines.into_iter().enumerate().map(|(nth, line)| Line { up: up + top - y, down, gap: top - y, joined: nth + 1 < count, ..line }));
                    kept.extend(row.sets);
                    (y, lower, tall) = (top + up + down, 0, usual);
                    range = row.next..part.end.min(row.next + long);
                    if row.next >= part.end { self.ends(&mut lines, part.end); break; }
                    continue;
                }
                let (over, whole) = free[0];
                let (m, sets) = self.measured(range.clone(), fonts);
                kept.extend(sets.into_iter().map(|set| Set { at: range.start + set.at, ..set }));
                if !self.notches.is_empty() { track = Track::new(set, self.stopped(), [left, aside], left + whole, self.stand.wide); }
                let (chars, of) = (&self.chars[range.clone()], Room { first: if range.start == 0 { whole - aside } else { whole }, other: whole });
                let own = Self::among(&self.tabs, &range);
                let made = match align {
                    _ if !own.is_empty() => tabs::broken(chars, range.start, &m, &track, align, &set.hyphens, &mut tabs[own]),
                    Align::Both => spread(chars, &set.hyphens, &m, of),
                    Align::Centre => even(&sure(chars, cuts(chars, &set.hyphens, Words::Whole), &m, of), &m, of),
                    _ => filled(&sure(chars, cuts(chars, &set.hyphens, Words::Whole), &m, of), &m, of),
                };
                let (mut from, count, mut gap, mut stops) = (0, made.len(), top - y, None);
                for (nth, cut) in made.into_iter().enumerate() {
                    // Lower down the lines have other room.
                    if nth > 0 && y >= until { stops = Some(range.start + from); break; }
                    let aside = if range.start + from == 0 { aside } else { 0 };
                    let own = &tabs[Self::among(&tabs, &(range.start + from..range.start + cut.end))];
                    let (room, used) = (whole - aside, m.width(from, cut) + own.iter().map(|tab| tab.wide).sum::<i32>());
                    // What is before a tab stays where it is.
                    let gaps = (m.spaces[cut.end] - m.spaces[own.last().map_or(from, |tab| tab.at + 1 - range.start)]) as i64;
                    let both = align == Align::Both && (nth + 1 < count && (room - used) as i64 <= gaps * m.space as i64 * SPREAD || used > room) && (used <= room || own.last().is_none_or(|tab| !tab.over));
                    let x = match align { Align::Centre => (room - used).max(0) / 2, Align::Right => (room - used).max(0), _ => 0 };
                    let [up, down] = self.highest(range.start + from..range.start + cut.end);
                    // One that is wider than its room beside pictures goes below them, and a high one has the room of all its height.
                    // Spread words may stand closer by a third of each space.
                    let wider = whole < all && until < i32::MAX && (used - room) as i64 > if both { gaps * m.space as i64 / 3 } else { 0 };
                    let higher = up + down > tall && !self.notches.is_empty() && { let own = beside(&self.notches, y + gap, up + down, all); (own.0, &own.1) != (y + gap, &free) };
                    if wider || higher {
                        if nth == 0 { if wider { lower = until - y; } else { tall = up + down; } }
                        stops = Some(range.start + from);
                        break;
                    }
                    let up = up + gap;
                    lines.push(Line { from: range.start + from, to: range.start + cut.end, x: over + x, wide: if both { room } else { 0 }, hyphen: cut.hyphen, spaced: cut.next > cut.end && !cut.hyphen, up, down, over, gap, joined: false, part: None });
                    (gap, lower, tall) = (0, 0, usual);
                    y += up + down;
                    from = cut.next;
                }
                if let Some(from) = stops {
                    kept.truncate(kept.partition_point(|set: &Set| set.at < from));
                    range = from..part.end.min(from + long);
                    continue;
                }
                if range.end == part.end { self.ends(&mut lines, part.end); break; }
                // The last line goes on with what follows.
                let last = if count > 1 { lines.pop() } else { None };
                let from = last.map_or(range.end, |line: Line| { y -= line.up + line.down; line.from });
                kept.truncate(kept.partition_point(|set: &Set| set.at < from));
                range = from..part.end.min(from + long);
            }
        }
        (self.lines, self.sets, self.tabs, self.align) = (lines, kept, tabs, align);
    }

    // Lines that stand beside one another, one in each part of the room that a picture leaves; `end`: where the words end that go on there.
    // A word that is wider than such a part goes to the next one.
    #[allow(clippy::too_many_arguments)]
    fn row(&self, set: &Setting, range: &Range<usize>, end: usize, (free, aside, align): (&[(i32, i32)], i32, Align), tabs: &mut [Tab], fonts: &mut Fonts) -> Row {
        let mut row = Row { lines: Vec::new(), sets: Vec::new(), next: range.start };
        for &(over, whole) in free {
            if row.next >= end && !row.lines.is_empty() { break; }
            let own = row.next..end.min(row.next + ROW);
            let aside = if own.start == 0 { aside } else { 0 };
            let (m, sets) = self.measured(own.clone(), fonts);
            let (chars, of) = (&self.chars[own.clone()], Room { first: whole - aside, other: whole });
            let among = Self::among(&self.tabs, &own);
            let made = if among.is_empty() { filled(&sure(chars, cuts(chars, &set.hyphens, Words::Whole), &m, of), &m, of) } else {
                let track = Track::new(set, self.stopped(), [self.stand.left, aside], self.stand.left + whole, self.stand.wide);
                tabs::broken(chars, own.start, &m, &track, align, &set.hyphens, &mut tabs[among])
            };
            let Some(cut) = made.into_iter().next() else { continue };
            let among = &tabs[Self::among(tabs, &(own.start..own.start + cut.end))];
            let (room, used) = (whole - aside, m.width(0, cut) + among.iter().map(|tab| tab.wide).sum::<i32>());
            if used > room { continue; }
            let last = own.start + cut.next >= end;
            let gaps = (m.spaces[cut.end] - m.spaces[among.last().map_or(0, |tab| tab.at + 1 - own.start)]) as i64;
            let both = align == Align::Both && !last && (room - used) as i64 <= gaps * m.space as i64 * SPREAD && among.last().is_none_or(|tab| !tab.over);
            let x = match align { Align::Centre => (room - used) / 2, Align::Right => room - used, _ => 0 };
            let of = own.start..own.start + cut.end;
            let [up, down] = self.highest(of.clone());
            row.sets.extend(sets.into_iter().map(|set| Set { at: own.start + set.at, ..set }).take_while(|set| set.at < own.start + cut.next));
            row.lines.push(Line { from: of.start, to: of.end, x: over + x, wide: if both { room } else { 0 }, hyphen: cut.hyphen, spaced: cut.next > cut.end && !cut.hyphen, up, down, over: free[0].0, gap: 0, joined: false, part: Some((over, over + whole)) });
            row.next = own.start + cut.next;
        }
        row
    }

    // Where the writer ended a line there is an end of words too.
    fn ends(&self, lines: &mut [Line], at: usize) { if at < self.chars.len() { if let Some(line) = lines.last_mut() { line.spaced = true; } } }

    /// The lines of it up to one stay as they were, and the others are still to be laid.
    pub fn goes_on(&mut self, was: &Self, nth: usize) {
        self.rest = (nth, was.lines[nth].from);
        (self.lines, self.sets, self.tabs) = (was.lines.clone(), was.sets.clone(), was.tabs.clone());
    }

    /// How far down from its first line its pictures go that words stand beside.
    pub fn hangs(&self) -> i32 { self.pictures.iter().filter(|picture| picture.takes()).map(|picture| picture.y + picture.high).max().unwrap_or(0) }

    /// The same lines with the numbers among their words, which are known once the page is made.
    pub fn numbered(&self, set: &Setting, fonts: &mut Fonts) -> Self {
        let signs: Vec<(usize, String)> = self.counts.iter().filter_map(|&(at, what)| Some((at, alloc::format!("{}", set.told(what)?)))).collect();
        let to = |at: usize| at + signs.iter().take_while(|sign| sign.0 < at).map(|sign| sign.1.len() - 1).sum::<usize>();
        let mut other = Self { counts: Vec::new(), chars: Vec::new(), at: Vec::new(), sets: Vec::new(), ..self.clone() };
        for (nth, (&c, &byte)) in self.chars.iter().zip(&self.at).enumerate() {
            match signs.iter().find(|sign| sign.0 == nth) { Some(sign) => for c in sign.1.chars() { other.chars.push(c); other.at.push(byte); }, None => { other.chars.push(c); other.at.push(byte); } }
        }
        for (_, piece) in &mut other.inside { if piece.counted() { margins::told(core::iter::once(Rc::make_mut(piece)), set, &mut Vec::new(), fonts); } }
        for one in &mut other.begins { one.0 = to(one.0); }
        for one in &mut other.dresses { one.0 = to(one.0); }
        for one in &mut other.notes { one.0 = to(one.0); }
        for one in &mut other.pictures { one.at = to(one.at); }
        for one in &mut other.tabs { one.at = to(one.at); }
        let part = match self.align { Align::Right => 1, Align::Centre => 2, _ => 0 };
        for (nth, line) in self.lines.iter().enumerate() {
            (other.lines[nth].from, other.lines[nth].to) = (to(line.from), to(line.to));
            if !signs.iter().any(|sign| (line.from..line.to).contains(&sign.0)) { continue; }
            let wide = |text: &Self, fonts: &mut Fonts| text.glyphs(&text.lines[nth], fonts).1.last().map_or(0, |set| set.x + set.advance);
            // What stood at the stop of the line's last tab stays there.
            if let Some(tab) = Self::among(&self.tabs, &(line.from..line.to)).next_back() {
                let before = |text: &Self, fonts: &mut Fonts| { let line = &text.lines[nth]; text.glyphs(line, fonts).1.iter().find(|set| line.from + set.at == text.tabs[tab].at).map_or(0, |set| set.x) };
                let first = before(&other, fonts) - before(self, fonts);
                let after = wide(&other, fonts) - wide(self, fonts) - first;
                let own = &mut other.tabs[tab];
                own.wide = (own.wide - first - match own.side { Side::Right => after, Side::Middle => after / 2, _ => 0 }).max(0);
            }
            if part == 0 { continue; }
            let more = wide(&other, fonts) - wide(self, fonts);
            other.lines[nth].x = (line.x - more / part).max(line.over);
        }
        other
    }

    /// The characters of a line, with a hyphen if one ends it, and their glyphs from the line's beginning on.
    pub fn glyphs(&self, line: &Line, fonts: &mut Fonts) -> (Vec<char>, Vec<Set>) {
        let mut chars = self.chars[line.from..line.to].to_vec();
        // The glyphs are known already, but where a line parts letters that are one glyph together.
        let (first, last) = (self.sets.partition_point(|set| set.at < line.from), self.sets.partition_point(|set| set.at < line.to));
        let known = &self.sets[first..last];
        let whole = known.first().is_some_and(|set| set.at == line.from) && (self.chars.get(line.to).is_none_or(|&c| c == '\n') || self.sets.get(last).is_some_and(|set| set.at == line.to));
        let (mut sets, mut width) = if whole {
            let from = known[0].x;
            let sets: Vec<Set> = known.iter().map(|set| Set { at: set.at - line.from, x: set.x - from, ..*set }).collect();
            let width = known.iter().map(|set| set.advance).sum();
            (sets, width)
        } else { self.set(line.from..line.to, fonts) };
        if self.fixed {
            // A program keeps its columns, whatever font a character is of.
            let cell = fonts.width('0', self.plain());
            for set in &mut sets { (set.x, set.advance) = (set.at as i32 * cell, cell); }
            return (chars, sets);
        }
        let own = &self.tabs[Self::among(&self.tabs, &(line.from..line.to))];
        if !own.is_empty() {
            let (mut more, mut next) = (0, 0);
            for set in &mut sets {
                set.x += more;
                if own.get(next).is_some_and(|tab| tab.at == line.from + set.at) { set.advance = own[next].wide; more += own[next].wide; next += 1; }
            }
            width += more;
        }
        if line.hyphen {
            let way = self.dress(line.to.saturating_sub(1).max(line.from)).way;
            let (hyphen, wide) = fonts.set(&['-'], &|_| way);
            sets.extend(hyphen.into_iter().map(|set| Set { at: chars.len(), x: width + set.x, ..set }));
            width += wide;
            chars.push('\u{AD}');
        }
        let after = own.last().map_or(0, |tab| tab.at + 1 - line.from);
        let count = chars[after..].iter().filter(|&&c| wide(c)).count() as i64;
        if line.wide == 0 || count == 0 { return (chars, sets); }
        let (left, mut before) = ((line.wide - width) as i64, 0);
        for set in &mut sets {
            set.x += (left * before / count) as i32;
            if set.at >= after && wide(chars[set.at]) { before += 1; set.advance += (left * before / count - left * (before - 1) / count) as i32; }
        }
        (chars, sets)
    }
}
