//! What single paragraphs of an office file say of their looks (258-APP-0358). In a file a paragraph is of a style and says the rest
//! itself; here it is of a kind. What its style has otherwise than the kind's own style becomes its own when the file is read, and
//! is said beside its style when it is written. Both sorts of files ask here.
use super::looks::{bounded, Book, Look as Shown, Names, Own, QUOTED};
use super::{narrowed, spoken, Says as Said};
use crate::doc::*;
use crate::stops::{self, Stop, Stops};
use crate::styles::{allowed, sort, Font, Line, Says, Styles, BODY};
use crate::usual::{self, noted, Around};
use crate::walls::{self, Known, Walls};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

/// What a paragraph is in the file: the name of its style, what it says itself, and whether it leaves no room beside its like.
#[derive(Clone, Debug)]
pub struct Stood { pub name: String, pub own: Own, pub close: bool, /** Where its tabs lead to, with those of its style, as they are counted there. */ pub stops: Vec<Stop>, pub counted: Counted, /** The lines around it and what is behind it, with those of its style. */ pub walls: Walls }

/// From where a file counts the stops of tabs: from where the lines of a paragraph begin, or from where the text does; with the place of an item's words there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Counted { #[default] Lines, Text(i16) }
impl Counted {
    /// How much further than here the stops of a paragraph are there.
    pub fn from(self, styles: &Styles, paragraph: &Paragraph) -> i16 {
        match (self, paragraph.within.last()) { (Counted::Lines, _) => -usual::stands(styles, paragraph).left.unwrap_or(0), (Counted::Text(words), Some(Frame::Item(_))) => words, (_, Some(Frame::Quote(_))) => QUOTED, _ => 0 }
    }
}
/// What is to be said of its stops, if that matters: it has some, or a tab that would go to those of its style.
pub fn led(paragraph: &Paragraph) -> Option<Stops> { Some(paragraph.stops.clone()).filter(|stops| stops::takes(paragraph) && (stops.is_some() || paragraph.text().contains('\t'))) }

/// Whether a paragraph is the last one of the lists it is in, which another one of its list is before: the room below it is that
/// of the text. `there`: which of them the file has among its text, if not all: only those say how their list stands.
pub fn tail(all: &[Paragraph], there: &[bool], at: usize) -> bool {
    let there = |at: usize| there.get(at).copied().unwrap_or(true);
    if !there(at) { return false; }
    let within = &all[at].within;
    let Some(depth) = within.iter().rposition(|frame| matches!(frame, Frame::Item(_))) else { return false };
    let from = within.iter().rposition(|frame| frame.cages()).map_or(0, |at| at + 1);
    let list = |p: &Paragraph, depth: usize| match p.within.get(depth) { Some(Frame::Item(item)) => Some(item.list), _ => None };
    let Some(outer) = list(&all[at], from) else { return false };
    // Notes and boxes may stand among the paragraphs that call them.
    let note = |p: &Paragraph| p.within.iter().rev().find_map(|frame| frame.called());
    let mine = note(&all[at]);
    if all[at + 1..].iter().find(|p| note(p) == mine).is_some_and(|next| list(next, from) == Some(outer)) { return false; }
    let own = list(&all[at], depth);
    !spoken(&all[at], depth) || all[..at].iter().enumerate().rev().filter(|(_, p)| note(p) == mine).take_while(|(_, p)| list(p, from) == Some(outer)).any(|(at, p)| list(p, depth) == own && spoken(p, depth) && there(at))
}

/// The paragraphs before and after one in the same text of a file: notes and boxes may stand among those that call them.
fn beside(all: &[Paragraph], at: usize) -> [Option<usize>; 2] {
    let called = |p: &Paragraph| p.within.iter().rev().find_map(|frame| frame.called());
    let mine = called(&all[at]);
    let cages = |p: &Paragraph| p.within.iter().rposition(|frame| frame.cages()).map_or(0, |at| at + 1);
    let one = |nth: &usize| { let to = cages(&all[at]); cages(&all[*nth]) == to && shared(&all[*nth].within, &all[at].within) >= to };
    [all[..at].iter().rposition(|p| called(p) == mine), all[at + 1..].iter().position(|p| called(p) == mine).map(|nth| at + 1 + nth)].map(|nth| nth.filter(one))
}
/// Whether a paragraph of the same style follows one in a file. `names`: the style each has there, 0 for none.
fn followed(all: &[Paragraph], names: &[u32], at: usize) -> bool { names[at] != 0 && beside(all, at)[1].is_some_and(|next| names[next] == names[at]) }
/// Two beside each other stand close in a file if they are of one style, and here if they are of one kind (000-APP-0385). Where that
/// is not the same, a paragraph says itself which room is left out, and is not close. `written`: what is so here is meant, else what
/// is so in the file.
pub fn close(styles: &Styles, all: &mut [Paragraph], names: &[u32], written: bool) {
    let mut said = Vec::new();
    for (at, paragraph) in all.iter().enumerate().filter(|(_, p)| usual::close(styles, p)) {
        let beside = beside(all, at);
        let there = beside.map(|other| other.is_some_and(|other| names[at] != 0 && names[other] == names[at]));
        let here = beside.map(|other| other.is_some_and(|other| usual::alike(&all[other], paragraph)));
        let (meant, seen) = if written { (here, there) } else { (there, here) };
        let stands = usual::stands(styles, paragraph);
        if [stands.above, stands.below].iter().enumerate().any(|(side, room)| meant[side] != seen[side] && *room != Some(0)) { said.push((at, meant)); }
    }
    for (at, [above, below]) in said {
        let own = &mut all[at].own;
        own.close = Some(false);
        if above { own.above = Some(0); }
        if below { own.below = Some(0); }
    }
}
/// The styles' names as numbers. One without a style in an `.odt` file is of the first of all.
#[derive(Default)]
pub struct Numbered { all: BTreeMap<String, u32> }
impl Numbered { pub fn of(&mut self, name: &str) -> u32 { let name = if name.is_empty() { "Standard" } else { name }; if let Some(nth) = self.all.get(name) { return *nth; } let nth = self.all.len() as u32 + 1; self.all.insert(name.into(), nth); nth } }

/// The styles paragraphs will have in a file, each as a number: `style`: one's name there; it is told what the file
/// says of the paragraph, and of the first one of a cell whether that is of a table's head.
pub fn foretold(document: &Document, style: impl Fn(&Paragraph, &str, Option<bool>) -> String) -> Vec<u32> {
    let (mut numbered, mut known) = (Numbered::default(), BTreeMap::new());
    document.paragraphs.iter().enumerate().map(|(at, paragraph)| {
        if paragraph.raw() || matches!(paragraph.kind, Kind::Rule | Kind::Kept) { return 0; }
        let last = |frame: &Frame| match frame { Frame::Item(_) => 1, Frame::Quote(_) => 2, Frame::Cell(_) => 3, Frame::Note(_) => 4, Frame::Box(_) => 5, Frame::End(end) => 6 + end.nth() };
        let begins = || at == 0 || shared(&document.paragraphs[at - 1].within, &paragraph.within) < paragraph.within.len();
        let head = match paragraph.within.last() { Some(Frame::Cell(cell)) => Some(cell.head).filter(|_| begins()), _ => None };
        let cage = paragraph.within.iter().rev().find(|frame| frame.cages());
        *known.entry((paragraph.face, paragraph.origin.is_some(), sort(paragraph), paragraph.within.last().map_or(0, last), cage.map_or(0, last), head)).or_insert_with(|| {
            let face = match document.get(paragraph.face) { Some(Thing::Style(raw)) => raw.as_str(), _ => "" };
            numbered.of(&style(paragraph, face, head))
        })
    }).collect()
}

/// Where a paragraph stands, and how it does if nothing is said of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place { around: Around, listed: bool, tail: bool, /** One of its style follows it in the file. */ followed: bool, quote: bool, noted: bool, /** What it can say itself. */ open: Says, usual: Says, /** The room its kind has. */ room: [u16; 2], align: Align, size: u16, /** Whether its kind begins a page, where paragraphs can say so. */ pub page: Option<bool> }

/// What is still to be said of a paragraph: whether it stands close to its like, and the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lacks { pub close: Option<bool>, pub says: Says }

impl Lacks {
    /// What a paragraph may say itself for no reason: nothing of it is wanted.
    pub fn gone(&self, want: Says, align: Align) -> Says {
        let mut gone = self.says;
        macro_rules! wanted { ($($what:ident)*) => { $(if want.$what.is_some() { gone.$what = None; })* } }
        wanted!(above below line left right first close size);
        gone.align = gone.align.filter(|_| align == Align::Own);
        gone.page = gone.page.filter(|_| want.page.is_none());
        gone
    }
}

impl Place {
    pub fn of(styles: &Styles, all: &[Paragraph], there: &[bool], at: usize) -> Place {
        let (paragraph, kind) = (&all[at], styles.of(sort(&all[at])));
        let open = Says { above: Some(0), below: Some(0), line: Some(Line::Part(100)), left: Some(0), right: Some(0), first: Some(0), close: Some(false), size: Some(200), ..Says::default() };
        Place {
            around: usual::around(paragraph), listed: usual::listed(paragraph), tail: tail(all, there, at), followed: false, quote: matches!(paragraph.within.last(), Some(Frame::Quote(_))), noted: noted(paragraph),
            open: allowed(paragraph, open), usual: usual::unsaid(styles, paragraph), room: [kind.above, kind.below], align: kind.align, size: usual::size(styles, paragraph),
            page: (usual::turns(paragraph) && paragraph.kind != Kind::Code).then_some(kind.page),
        }
    }

    /// The same where `faces` says which style each paragraph has.
    pub fn among(styles: &Styles, all: &[Paragraph], there: &[bool], at: usize, faces: &[u32]) -> Place {
        let place = Place::of(styles, all, there, at);
        Place { followed: place.tail && place.around == Around::Close && followed(all, faces, at), ..place }
    }
    // The room of one that stands in a list whose items stand close, as numbers.
    fn close(&self, own: Says) -> [u16; 2] { [own.above.unwrap_or(0), own.below.unwrap_or(if self.tail { self.room[1] } else { 0 })] }

    /// What a paragraph says itself, by its style in the file and what the file says of it alone.
    pub fn own(&self, style: &Shown, stood: &Stood) -> Says {
        let itself = bounded(stood.own.says, self.quote);
        // How notes look in a file is said by the style of its notes.
        let base = if self.noted { Says::default() } else { style.says };
        // What it says itself is its own also where its kind has the same.
        macro_rules! beside { ($what:ident) => { itself.$what.or(base.$what.filter(|_| base.$what != self.usual.$what)).filter(|_| self.open.$what.is_some()) } }
        let mut own = Says { above: beside!(above), below: beside!(below), line: beside!(line), left: beside!(left), right: beside!(right), first: beside!(first), close: itself.close.or(style.says.close.filter(|_| style.says.close != self.usual.close)).filter(|_| self.open.close.is_some()), ..Says::default() };
        if self.around == Around::Close && self.open.above.is_some() {
            let [above, below] = self.close(own);
            let none = |room: u16, kind: u16, last: bool| if last { room == kind } else { room == 0 && kind == 0 };
            own.above = Some(above).filter(|room| !stood.close && !(if self.tail { *room == 0 } else { none(*room, self.room[0], false) }));
            own.below = Some(below).filter(|room| !stood.close && !none(*room, self.room[1], self.tail)).or(Some(0).filter(|_| stood.close && self.tail && self.followed && self.room[1] > 0));
        }
        if self.open.size.is_some() {
            let own_size = stood.own.says.size.is_some() || stood.own.part.is_some();
            let shown = if self.noted && stood.own.part.is_none() { stood.own.says.size } else { style.with(&stood.own).says.size };
            own.size = shown.map(|size| bounded(Says { size: Some(size), ..Says::default() }, false).size.unwrap_or(size)).filter(|size| own_size || *size != self.size);
        }
        own
    }
    /// How its lines stand in the file, if not as those of its kind.
    pub fn side(&self, style: &Shown, stood: &Stood) -> Align {
        stood.own.says.align.unwrap_or(style.says.align.filter(|align| !self.noted && *align != self.align).unwrap_or_default())
    }
    /// Whether a page begins with it in the file, where one can.
    pub fn begins(style: &Shown, stood: &Stood) -> bool { stood.own.says.page.or(style.says.page) == Some(true) }
    /// What is said of it, as a file says it: a quote's words stand in there by that.
    pub fn told(&self, says: Says) -> Says { Says { left: says.left.map(|left| left + if self.quote { QUOTED } else { 0 }), ..says } }
    /// What is to be said for it to stand as `want` says; `align`: as it is to be with what its cell says; `page`: it begins one by itself.
    pub fn lacks(&self, want: Says, align: Align, page: bool, style: &Shown, stood: &Stood) -> Lacks {
        let mut lacks = Lacks::default();
        if let Some(kind) = self.page { let begins = page || kind && want.page.is_none(); lacks.says.page = Some(begins).filter(|begins| *begins != Place::begins(style, stood)); }
        if self.open == Says::default() { return lacks; }
        let has = self.own(style, stood);
        if self.around == Around::Close {
            let none = (want.above, want.below) == (None, None);
            if (want.above, want.below) != (has.above, has.below) {
                if none && !self.tail { lacks.close = Some(true); } else {
                    if stood.close { lacks.close = Some(false); }
                    let ([above, below], now) = (self.close(want), self.close(has));
                    lacks.says.above = Some(above).filter(|above| stood.close || *above != now[0]);
                    lacks.says.below = Some(below).filter(|below| stood.close || *below != now[1]);
                }
            }
        } else {
            if self.listed && stood.close { lacks.close = Some(false); }
            let differs = |want: Option<u16>, has: Option<u16>, usual: Option<u16>| want.or(usual).filter(|_| want.or(usual) != has.or(usual));
            lacks.says.above = differs(want.above, has.above, self.usual.above);
            lacks.says.below = differs(want.below, has.below, self.usual.below);
            // The style of notes does not say how their lists stand, which they are told by.
            let says = style.with(&stood.own).says;
            if self.noted && self.listed && self.around == Around::Text && (stood.close || says.above.unwrap_or(0) + says.below.unwrap_or(0) == 0) { (lacks.says.above, lacks.says.below) = (want.above.or(self.usual.above), want.below.or(self.usual.below)); }
        }
        macro_rules! differs { ($what:ident) => { lacks.says.$what = want.$what.or(self.usual.$what).filter(|_| self.open.$what.is_some() && want.$what.or(self.usual.$what) != has.$what.or(self.usual.$what)) } }
        differs!(line);
        differs!(left);
        differs!(right);
        differs!(first);
        differs!(close);
        if self.open.size.is_some() && want.size.unwrap_or(self.size) != has.size.unwrap_or(self.size) { lacks.says.size = Some(want.size.unwrap_or(self.size)); }
        let right = |align: Align| if align == Align::Own { if self.align == Align::Own { Align::Left } else { self.align } } else { align };
        if right(align) != right(self.side(style, stood)) { lacks.says.align = Some(right(align)); }
        lacks
    }
}

/// Whether a list's items stand apart is told in a file by the room of its paragraphs (`spaced`): so is it here before it is written,
/// and what the paragraphs say themselves then leaves them where they are. What is so anyway they do not say. `spaced`: how such a file's
/// lists are read.
pub fn settled(styles: &Styles, all: &mut [Paragraph], there: &[bool], spaced: &dyn Fn(&mut [Paragraph], usize, &dyn Fn(&Paragraph) -> bool)) {
    let room = |paragraph: &Paragraph, tail: bool| {
        let (kind, own) = (styles.of(sort(paragraph)), allowed(paragraph, paragraph.own));
        let close = usual::around(paragraph) == Around::Close;
        [own.above.unwrap_or(if close { 0 } else { kind.above }), own.below.unwrap_or(if close && !tail { 0 } else { kind.below })]
    };
    for depth in 0..all.iter().map(|p| p.within.len()).max().unwrap_or(0) {
        let was: Vec<Option<(bool, bool, [u16; 2])>> = (0..all.len()).map(|at| match all[at].within.get(depth) {
            Some(Frame::Item(item)) if spoken(&all[at], depth) => { let tail = tail(all, there, at); Some((item.loose, tail, room(&all[at], tail))) }
            _ => None,
        }).collect();
        if was.iter().all(Option::is_none) { continue; }
        // One of a list that stands close is told by its style to leave no room.
        spaced(all, depth, &|p| room(p, false) != [0; 2]);
        for (at, was) in was.into_iter().enumerate() {
            let Some((loose, tail, [above, below])) = was else { continue };
            let same = matches!(all[at].within[depth], Frame::Item(item) if item.loose == loose);
            if same && (all[at].own.above, all[at].own.below) == (None, None) { continue; }
            let own = core::mem::take(&mut all[at].own);
            let now = room(&all[at], tail);
            all[at].own = Says { above: Some(above).filter(|room| *room != now[0]), below: Some(below).filter(|room| *room != now[1]), ..own };
        }
    }
}

/// How letters look. Black is a colour here.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Voice { font: Font, typeface: Option<String>, size: u16, apart: i16, colour: [u8; 3], marks: Marks }
impl Voice {
    fn of(shown: &Shown) -> Voice {
        let Says { font, size, apart, colour, .. } = shown.says;
        Voice { font: font.unwrap_or(Font::Serif), typeface: shown.typeface.clone(), size: size.unwrap_or(200), apart: apart.unwrap_or(0), colour: colour.unwrap_or_default(), marks: shown.says.gives() }
    }
}

/// Whether something among words is a number that is reckoned, or words that say it.
pub fn reckoned(thing: Option<&Thing>) -> bool { matches!(thing, Some(Thing::Count(_) | Thing::Nth { .. } | Thing::Refer { .. })) }

/// The colours that boxes have for words which say none, by the boxes.
pub type Inks = BTreeMap<Id, [u8; 3]>;
pub fn inked(inks: &Inks, paragraph: &Paragraph) -> Option<[u8; 3]> { if inks.is_empty() { return None; } inks.get(&crate::boxes::of(paragraph)?).copied() }

/// How the words of a paragraph look of which nothing is said: by its kind here, and by its style in the file.
#[derive(Clone, Debug)]
pub struct Ground { kind: Voice, style: Voice, /** The marks its kind has and its words have not. */ lacks: Marks, /** The colour its box gives them. */ ink: Option<[u8; 3]> }

impl Ground {
    /// `style`: how its style in the file looks; `typeface`: the font of its kind's; `ink`: the colour that its box has for words whose
    /// style says none.
    pub fn of(styles: &Styles, paragraph: &Paragraph, style: &Shown, typeface: Option<&String>, ink: Option<[u8; 3]>) -> Ground {
        let (kind, own) = (styles.of(sort(paragraph)), allowed(paragraph, paragraph.own));
        let voice = Voice { font: kind.font, typeface: typeface.cloned(), size: usual::size(styles, paragraph), apart: kind.apart, colour: kind.colour.unwrap_or_default(), marks: styles.all[sort(paragraph)].over(styles.all[BODY]).gives() };
        let mut style = if noted(paragraph) { voice.clone() } else { Voice::of(style) };
        let ink = ink.filter(|_| style.colour == [0; 3]);
        style.colour = ink.unwrap_or(style.colour);
        Ground { kind: voice, style, lacks: own.lacks(), ink }
    }
    /// For a picture or a sign among the words, of which it is said how they look as the file has it.
    pub fn bare(&self) -> Ground { let voice = Voice { marks: 0, ..self.kind.clone() }; Ground { style: voice.clone(), kind: voice, lacks: 0, ink: None } }
    /// For a number among them that is reckoned, which has the colour of the box as they do.
    fn number(&self) -> Ground { let bare = self.bare(); Ground { style: Voice { colour: self.ink.unwrap_or(bare.style.colour), ..bare.style }, ..bare } }
    fn lettered(&self) -> bool { self.kind.font == self.style.font && self.kind.typeface == self.style.typeface }
    // The size of letters of which none is said; a picture among code is no code.
    fn usual(&self, look: &Look) -> u16 { if look.marks & CODE != 0 && look.object == 0 { self.kind.size * 7 / 8 } else { self.kind.size } }

    /// Words of which this is said in the file, as they look beside their kind.
    fn read(&self, says: &Said, mut look: Look) -> Look {
        if says.on & CODE != 0 { if self.kind.font == Font::Mono && self.style.font != Font::Mono { look.marks &= !CODE; } }
        else if says.font.is_none() && !self.lettered() { if self.style.font != Font::Mono { look.font = Some(self.style.font); } else if self.kind.font != Font::Mono { look.marks |= CODE; } }
        if says.size.is_none() && self.kind.size != self.style.size { look.size = Some(self.style.size); }
        if says.apart.is_none() && self.kind.apart != self.style.apart { look.apart = Some(self.style.apart); }
        look.colour = self.tint(says, &look);
        for mark in GIVEN {
            let on = self.held(says) & mark;
            // What the kind gives is no mark of the words, unless they say so too.
            look.marks = look.marks & !mark | if self.known() & mark == on { on & says.on & self.style.marks } else { on };
        }
        look
    }
    fn tint(&self, says: &Said, look: &Look) -> Option<[u8; 3]> {
        match says.colour {
            Some(None) if self.kind.colour != [0; 3] && look.link == 0 => Some([0; 3]),
            None if self.kind.colour != self.style.colour && look.link == 0 => Some(self.style.colour),
            _ => look.colour,
        }
    }
    // What they have of `GIVEN` in the file, by themselves or by their style; and what their kind here gives them.
    fn held(&self, says: &Said) -> Marks { cased(self.gives(says)) }
    fn known(&self) -> Marks { cased(self.kind.marks & !self.lacks) }

    // --- The way back ---

    /// What the file gives words of which this is said, large and small capitals each by itself.
    pub fn gives(&self, says: &Said) -> Marks { says.on | self.style.marks & !says.off }

    /// Whether words of which this is said have a mark as `look` has it.
    pub fn marked(&self, says: &Said, look: &Look, mark: Marks) -> bool {
        let (on, known) = (self.held(says) & mark, self.known() & mark);
        on == self.wants(look, mark) && (known == 0 || on != known || self.style.marks & mark == 0 || says.on & on == look.marks & mark)
    }
    /// What they are to have of it, by themselves or by their kind.
    pub fn wants(&self, look: &Look, mark: Marks) -> Marks { cased(look.marks | self.known()) & mark }
    pub fn letters(&self, says: &Said, look: &Look) -> bool {
        let has = if says.on & CODE != 0 { if self.kind.font == Font::Mono && self.style.font != Font::Mono { None } else { Some(Font::Mono) } }
            else if says.font.is_some() { says.font }
            else if self.lettered() || self.style.font == Font::Mono && self.kind.font == Font::Mono { None } else { Some(self.style.font) };
        let plain = |font: Option<Font>| font.filter(|font| *font == Font::Mono || *font != self.kind.font);
        plain(has) == plain(if look.marks & CODE != 0 { Some(Font::Mono) } else { look.font })
    }
    /// The font that is to be said for them: its sort, and its name if it is that of the kind.
    pub fn font(&self, look: &Look) -> (Font, Option<&String>) {
        match if look.marks & CODE != 0 { Some(Font::Mono) } else { look.font } { Some(font) => (font, None), None => (self.kind.font, self.kind.typeface.as_ref()) }
    }
    pub fn large(&self, says: &Said, look: &Look) -> bool { says.size.unwrap_or(if self.kind.size == self.style.size { self.usual(look) } else { self.style.size }) == self.size(look) }
    /// The size that is to be said for them.
    pub fn size(&self, look: &Look) -> u16 { look.size.unwrap_or(self.usual(look)) }
    /// Whether they are as far apart as `look` has them, and how far that is.
    pub fn spaced(&self, says: &Said, look: &Look) -> bool { says.apart.unwrap_or(self.style.apart) == self.apart(look) }
    pub fn apart(&self, look: &Look) -> i16 { look.apart.unwrap_or(self.kind.apart) }
    pub fn inked(&self, says: &Said, look: &Look) -> bool { if look.link != 0 { says.colour.flatten() == look.colour } else { says.colour.map_or(self.style.colour, Option::unwrap_or_default) == self.ink(look).unwrap_or_default() } }
    /// Their colour; none: black, or as links are.
    pub fn ink(&self, look: &Look) -> Option<[u8; 3]> { if look.link != 0 { look.colour } else { Some(look.colour.unwrap_or(self.kind.colour)).filter(|ink| *ink != [0; 3]) } }
    /// All of it.
    pub fn fits(&self, says: &Said, look: &Look) -> bool {
        self.letters(says, look) && self.large(says, look) && self.spaced(says, look) && self.inked(says, look) && says.behind.flatten() == look.behind && [STRONG, EMPHASIS, STRUCK, UNDERLINE, RAISED | LOWERED, CAPITALS | SMALL].iter().all(|mark| self.marked(says, look, *mark))
    }
}

/// Those of a paragraph: of its words, of what stands among them, and of the numbers there that are reckoned; with a number.
#[derive(Clone, Debug)]
pub struct Grounds { pub nth: usize, words: Ground, objects: Ground, numbers: Ground }
impl Grounds {
    pub fn new(nth: usize, words: Ground) -> Grounds { Grounds { nth, objects: words.bare(), numbers: words.number(), words } }
    /// `number`: it is a number that is reckoned.
    pub fn of(&self, look: &Look, number: bool) -> &Ground { if number { &self.numbers } else if look.object != 0 { &self.objects } else { &self.words } }
}

/// What the styles of a document's paragraphs have otherwise than their kinds becomes their own. `document`: as it was read, with how
/// its kinds look; `names`: the styles of those; `inks`: the colours that boxes have for their words; `stood`, `says`: what the file says
/// of a paragraph, and of words in one.
pub fn single(document: &mut Document, there: &[bool], (book, names): (&Book, &Names), inks: &Inks, stood: impl Fn(&str) -> Stood, says: impl Fn(&str, &str) -> Said) {
    let styles = document.styles;
    let typefaces: Vec<Option<String>> = names.iter().map(|name| book.typeface(name)).collect();
    let raw = |document: &Document, face: Id| match document.get(face) { Some(Thing::Style(raw)) => raw.clone(), _ => String::new() };
    let mut faces: BTreeMap<(Id, bool), (Stood, Shown, u32)> = BTreeMap::new();
    let mut numbered = Numbered::default();
    let quote = |paragraph: &Paragraph| matches!(paragraph.within.last(), Some(Frame::Quote(_)));
    // A list of contents without a title has no paragraph that says something.
    let silent = |paragraph: &Paragraph| paragraph.raw() || matches!(paragraph.kind, Kind::Rule | Kind::Kept) || matches!(paragraph.kind, Kind::Contents(_)) && paragraph.rich.text.is_empty();
    let styled: Vec<u32> = document.paragraphs.iter().map(|paragraph| {
        if silent(paragraph) { return 0; }
        faces.entry((paragraph.face, quote(paragraph))).or_insert_with(|| { let stood = stood(&raw(document, paragraph.face)); let (shown, nth) = (book.shown(&stood.name, quote(paragraph)), numbered.of(&stood.name)); (stood, shown, nth) }).2
    }).collect();
    let mut words: BTreeMap<(Id, Id), Said> = BTreeMap::new();
    let (mut deepest, mut known) = (0, Known::default());
    for at in 0..document.paragraphs.len() {
        let paragraph = &document.paragraphs[at];
        if silent(paragraph) { continue; }
        let face = paragraph.face;
        let Some((stood, style, _)) = faces.get(&(face, quote(paragraph))) else { continue };
        let place = Place::among(&styles, &document.paragraphs, there, at, &styled);
        let mut own = place.own(style, stood);
        // A cell says for its paragraphs how they stand.
        let align = place.side(style, stood);
        let align = Some(align).filter(|_| paragraph.align == Align::Own && !matches!(paragraph.within.last(), Some(Frame::Cell(cell)) if cell.align != Align::Own));
        // Its words.
        let ground = Ground::of(&styles, paragraph, style, typefaces[sort(paragraph)].as_ref(), inked(inks, paragraph));
        let mut said: Vec<Said> = Vec::with_capacity(paragraph.rich.runs.len());
        for run in &paragraph.rich.runs { said.push(if run.look.object != 0 && (ground.ink.is_none() || !reckoned(document.get(run.look.object))) { Said::default() } else { *words.entry((face, run.look.face)).or_insert_with(|| says(&raw(document, face), &raw(document, run.look.face))) }); }
        let without = |mark: Marks| { let given = ground.kind.marks & mark; given != 0 && paragraph.rich.spans().zip(&said).any(|((range, look), said)| look.object == 0 && cased(ground.held(said) | given) & mark != ground.held(said) & mark && (look.marks & CODE != 0 || mark == UNDERLINE || !paragraph.rich.text[range].trim().is_empty())) };
        let lacks = GIVEN.into_iter().filter(|mark| without(*mark)).fold(0, |all, mark| all | ground.kind.marks & mark);
        let ground = Ground { lacks, ..ground };
        own = Says { number: document.paragraphs[at].own.number, ..own }.bare().over(Says::lacking(lacks));
        let begins = place.page.map(|kind| (kind, Place::begins(style, stood)));
        let walls = if walls::takes(paragraph) { stood.walls } else { walls::PLAIN };
        document.paragraphs[at].walls = known.boxed(document, walls);
        let paragraph = &mut document.paragraphs[at];
        match begins { Some((false, true)) if !paragraph.page.on() => paragraph.page = Opens::page(), Some((true, false)) => own.page = Some(false), _ => {} }
        paragraph.own = allowed(paragraph, own);
        if !stood.stops.is_empty() && stops::takes(paragraph) { paragraph.stops = stops::sound(stops::shifted(&stood.stops, -stood.counted.from(&styles, paragraph))); }
        if let Some(align) = align { paragraph.align = align; if matches!(paragraph.within.last(), Some(Frame::Cell(_))) { deepest = deepest.max(paragraph.within.len()); } }
        let numbers: Vec<bool> = paragraph.rich.runs.iter().map(|run| ground.ink.is_some() && reckoned(document.things.get((run.look.object as usize).wrapping_sub(1)))).collect();
        for ((run, said), number) in paragraph.rich.runs.iter_mut().zip(&said).zip(numbers) {
            if run.look.object == 0 { run.look = ground.read(said, run.look); } else if number { run.look.colour = ground.number().tint(said, &run.look); }
        }
    }
    close(&styles, &mut document.paragraphs, &styled, false);
    for depth in 0..deepest { narrowed(&mut document.paragraphs, depth); }
    // What stands deeper in a cell does not follow it in a file.
    for paragraph in &mut document.paragraphs {
        if paragraph.raw() || paragraph.align != Align::Own || matches!(paragraph.within.last(), None | Some(Frame::Cell(_))) || usual::aligned(paragraph) == Align::Own { continue; }
        paragraph.align = match styles.of(sort(paragraph)).align { Align::Own => Align::Left, align => align };
    }
}
