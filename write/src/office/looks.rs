//! How the styles of an office file make its kinds of paragraphs look (258-APP-0356), and what is to be said in them for the
//! kinds to look otherwise. Both sorts of files give their styles here as a `Book`, and are told what to put where.
use super::mono;
use crate::doc::*;
use crate::styles::{sort, Font, Line, Manner, Says, Styles, APART, ASIDE, BODY, CODE, FIRST, FONTS, HEADING, LINES, PARTS, QUOTE, ROOM, SIZES, SORTS};
use alloc::collections::BTreeMap;
use alloc::string::String;

/// The style of each kind, by its name in the file.
pub type Names = [String; SORTS.len()];

/// How far a quote's words stand from the text's in `write`, in tenths of a millimetre (14 points): what a style says beyond it is its own.
pub const QUOTED: i16 = 49;
/// How many styles are based on one another.
const BASED: usize = 32;

/// What a style says itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Own {
    /// Black is a colour here. The font is what the book finds it to be.
    pub says: Says,
    /// The size of its letters in hundredths of what it is based on.
    pub part: Option<u16>,
    /// The font as the file has it.
    pub typeface: Option<String>,
}

/// `sort`: the kind its paragraphs are of, if they are of one that has a look.
#[derive(Clone, Debug, Default)]
pub struct One { pub base: String, pub own: Own, pub sort: Option<usize> }

/// The styles of a file's paragraphs. `ground`: how a paragraph looks of which none of them says anything; `letters`: a font
/// of each sort, for a file that has none.
#[derive(Clone, Debug, Default)]
pub struct Book { pub all: BTreeMap<String, One>, pub ground: Own, pub letters: [&'static str; 3], /** Each line of a program's text is a paragraph there: no style says what room is around all of them. */ pub lines: bool }

/// Where the paragraphs of a style stand: in cells, notes and what is around the pages, in lists, or in the text itself, if any do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stands { Aside, Listed, Text }
/// By the styles' names.
pub type Used = BTreeMap<String, (Stands, bool)>;

/// What is to be said in a style: that, and the font of that sort; `place`: the list its headings are of, and the level, or none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Put { pub says: Says, pub typeface: String, pub place: Option<Option<(u32, usize)>> }
/// By the styles' names.
pub type Puts = BTreeMap<String, Put>;

const SERIF: [&str; 34] = ["times", "roman", "serif", "georgia", "garamond", "palatino", "palladio", "book antiqua", "bookman", "schoolbook", "cambria", "caladea", "constantia", "minion", "baskerville", "caslon", "didot", "bodoni", "merriweather", "playfair", "charter", "libertin", "tinos", "gelasio", "antiqua", "century", "simsun", "mincho", "batang", "song", "cmr", "literaturn", "academy", "newton"];
// LibreOffice says of Arial and Calibri in a file's table of fonts that they are of the roman family.
const SANS: [&str; 21] = ["sans", "gothic", "grotesk", "grotesque", "helvetica", "arial", "arimo", "calibri", "carlito", "verdana", "tahoma", "segoe ui", "trebuchet", "candara", "corbel", "lucida grande", "roboto", "myriad", "frutiger", "univers", "aptos"];

/// Which of our letters are nearest to a font's: by its name, or by what the file says of it.
pub fn letters(name: &str, family: &str, fixed: bool) -> Font {
    let small = name.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|one| small.contains(one));
    if fixed || mono(name) || family == "modern" { Font::Mono } else if has(&SANS) { Font::Sans } else if has(&SERIF) { Font::Serif } else if family == "roman" { Font::Serif } else { Font::Sans }
}

/// All that a style and those it is based on say.
#[derive(Clone, Debug, Default)]
pub struct Look { pub says: Says, pub typeface: Option<String> }
impl Look {
    pub fn with(&self, own: &Own) -> Look {
        let mut says = own.says.over(self.says);
        if let (Some(part), Some(size)) = (own.part, self.says.size) { says.size = Some(((u32::from(size) * u32::from(part) + 50) / 100).min(u32::from(*SIZES.end())) as u16); }
        Look { says, typeface: own.typeface.clone().or_else(|| self.typeface.clone()) }
    }
}

/// Does something with each of what may be said.
macro_rules! each { ($does:ident) => { $does!(font); $does!(size); $does!(apart); $does!(bold); $does!(italic); $does!(underlined); $does!(capitals); $does!(small); $does!(align); $does!(above); $does!(below); $does!(line); $does!(left); $does!(right); $does!(first); $does!(close); $does!(page); } }

/// All of how a kind looks, as a style says it.
fn whole(manner: &Manner, sort: usize) -> Says {
    let Manner { font, size, apart, bold, italic, underlined, capitals, small, colour, align, above, below, line, left, right, first, close, page } = *manner;
    Says { font: Some(font), size: Some(size), apart: Some(apart), bold: Some(bold), italic: Some(italic), underlined: Some(underlined), capitals: Some(capitals), small: Some(small), colour: Some(colour.unwrap_or([0; 3])), align: Some(align), above: Some(above), below: Some(below), line: Some(line), left: Some(left + if sort == QUOTE { QUOTED } else { 0 }), right: Some(right), first: Some(first), close: Some(close), page: Some(page), number: None }
}

/// What is said, as far as a text here can be set so. `quote`: of a quote, whose words stand in already.
pub fn bounded(mut says: Says, quote: bool) -> Says {
    says.size = says.size.map(|size| size.clamp(*SIZES.start(), *SIZES.end()));
    says.apart = says.apart.map(|apart| apart.clamp(*APART.start(), *APART.end()));
    says.line = says.line.map(|line| match line { Line::Part(part) => Line::Part(part.clamp(*PARTS.start(), *PARTS.end())), Line::Least(high) if high < *LINES.start() => Line::Part(100), Line::Least(high) => Line::Least(high.min(*LINES.end())), Line::Exact(high) => Line::Exact(high.clamp(*LINES.start(), *LINES.end())) });
    (says.above, says.below) = (says.above.map(|room| room.min(ROOM)), says.below.map(|room| room.min(ROOM)));
    let aside = |n: i16| n.clamp(*ASIDE.start(), *ASIDE.end());
    (says.left, says.right) = (says.left.map(|left| aside(left.saturating_sub(if quote { QUOTED } else { 0 }))), says.right.map(aside));
    says.first = says.first.map(|first| first.clamp(*FIRST.start(), *FIRST.end()));
    says
}

impl Book {
    /// How the paragraphs of a style look here.
    pub fn shown(&self, name: &str, quote: bool) -> Look { let look = self.look(name); Look { says: bounded(look.says, quote), ..look } }
    /// How the paragraphs of a style look by it and by those it is based on.
    fn look(&self, name: &str) -> Look {
        self.chain(name).iter().rev().fold(Look::default().with(&self.ground), |look, name| look.with(&self.all[*name].own))
    }
    // A style and those it is based on, up to the last one.
    fn chain<'a>(&'a self, name: &'a str) -> alloc::vec::Vec<&'a str> {
        let mut next = self.all.get_key_value(name);
        core::iter::from_fn(|| { let (name, one) = next?; next = self.all.get_key_value(&one.base).filter(|_| !one.base.is_empty()); Some(name.as_str()) }).take(BASED).collect()
    }

    /// A font of each sort of letters: one that a kind of the file has, or that of a new file.
    pub fn typefaces(&self, names: &Names) -> [String; 3] { let all: alloc::vec::Vec<Look> = names.iter().map(|name| self.look(name)).collect(); FONTS.map(|(font, ..)| self.lettered(&all, font)) }
    fn lettered(&self, all: &[Look], font: Font) -> String { all.iter().find(|look| look.says.font == Some(font)).and_then(|look| look.typeface.clone()).unwrap_or_else(|| self.letters[font as usize].into()) }

    /// The font of a style.
    pub fn typeface(&self, name: &str) -> Option<String> { self.look(name).typeface }
    /// How the kinds look by these styles. What a kind has in a new document from the body is the body's here too if it is the same.
    pub fn table(&self, names: &Names) -> Styles {
        let new = Styles::default();
        let bounded = |sort: usize| {
            let mut says = bounded(self.look(&names[sort]).says, sort == QUOTE);
            if says.align == Some(Align::Own) { says.align = Some(Align::Left); }
            if sort == BODY { says.page = Some(false); }
            if sort == CODE && self.lines { (says.above, says.below) = (new.all[CODE].above, new.all[CODE].below); }
            says
        };
        let body = Says { colour: None, ..bounded(BODY) }.over(new.all[BODY]);
        let ink = |says: &Says| says.colour.filter(|ink| *ink != [0; 3]);
        let base = Says { colour: ink(&bounded(BODY)), ..body };
        let text = self.typeface(&names[BODY]);
        let mut styles = Styles { all: [base; SORTS.len()], ..new };
        for sort in 1..SORTS.len() {
            let mut says = bounded(sort);
            macro_rules! kept { ($what:ident) => { if new.all[sort].$what.is_none() && says.$what == base.$what { says.$what = None; } } }
            // Another font of the same sort is its own.
            let font = says.font;
            each!(kept);
            if self.typeface(&names[sort]) != text { says.font = font; }
            says.colour = if ink(&says) == base.colour { None } else { Some(ink(&says).unwrap_or([0; 3])) };
            styles.all[sort] = says;
        }
        styles.sound().unwrap_or_default()
    }

    /// What is to be said for the kinds to look as `now` says, who look as `was` does; `names`: the styles of the kinds. Another
    /// style in use that had something as its kind has it follows, but for the room around the text and its indents, which are
    /// of the text alone.
    pub fn plan(&self, names: &Names, used: &Used, was: &Styles, now: &Styles) -> Puts {
        let mut puts = Puts::new();
        if (0..SORTS.len()).all(|sort| alike(&was.of(sort), &now.of(sort))) { return puts; }
        let olds: alloc::vec::Vec<Look> = names.iter().map(|name| self.look(name)).collect();
        // What each style is to give: all of it, or what goes with its kind's.
        let mut wanted: BTreeMap<&str, Says> = BTreeMap::new();
        for sort in 0..SORTS.len() {
            let (before, after) = (whole(&was.of(sort), sort), whole(&now.of(sort), sort));
            let mut changed = Says::default();
            macro_rules! differs { ($what:ident) => { if before.$what != after.$what { changed.$what = after.$what; } } }
            each!(differs);
            differs!(colour);
            if sort == CODE && self.lines { (changed.above, changed.below) = (None, None); }
            for (name, (stands, _)) in used.iter().filter(|(name, (_, title))| **name != names[sort] && self.all.get(*name).is_some_and(|one| if *title && !names.contains(*name) { sort == HEADING } else { one.sort == Some(sort) })) {
                let Look { says: look, typeface } = self.look(name);
                let mut says = changed;
                macro_rules! same { ($what:ident) => { if look.$what != olds[sort].says.$what { says.$what = None; } } }
                each!(same);
                if typeface != olds[sort].typeface { says.font = None; }
                same!(colour);
                macro_rules! stays { ($($what:ident)*) => { $(says.$what = look.$what;)* } }
                if *stands < Stands::Text { stays!(left right first); }
                if *stands < Stands::Listed { stays!(above below); }
                if says != Says::default() { wanted.insert(name, says); }
            }
            wanted.insert(&names[sort], changed.over(olds[sort].says));
        }
        let mut made: BTreeMap<&str, Look> = BTreeMap::new();
        let ground = Look::default().with(&self.ground);
        for name in wanted.keys().copied().collect::<alloc::vec::Vec<_>>() {
            let mut look = ground.clone();
            for name in self.chain(name).into_iter().rev() {
                if let Some(known) = made.get(name) { look = known.clone(); continue; }
                look = look.with(&self.all[name].own);
                if let Some(wanted) = wanted.get(name) {
                    let mut put = Put::default();
                    macro_rules! said { ($what:ident) => { if wanted.$what.is_some() && wanted.$what != look.says.$what { put.says.$what = wanted.$what; look.says.$what = wanted.$what; } } }
                    each!(said);
                    said!(colour);
                    if let Some(font) = put.says.font {
                        // The one that the file has for such letters already.
                        put.typeface = self.lettered(&olds, font);
                        look.typeface = Some(put.typeface.clone());
                    }
                    if put.says != Says::default() { puts.insert(name.into(), put); }
                }
                made.insert(name, look.clone());
            }
        }
        puts
    }
}

/// Whether two kinds look the same.
fn alike(a: &Manner, b: &Manner) -> bool { let ink = |of: &Manner| of.colour.filter(|ink| *ink != [0; 3]); Manner { colour: None, ..*a } == Manner { colour: None, ..*b } && ink(a) == ink(b) }
/// Whether all kinds do.
pub fn same(a: &Styles, b: &Styles) -> bool { (0..SORTS.len()).all(|sort| alike(&a.of(sort), &b.of(sort))) }

/// The styles that most words of each kind have; the body's words are those outside lists, tables and notes, which have styles of
/// their own, and all that have the usual style. `style`: what a paragraph is of, by the face it has in the file (none: an empty one), and the kind that makes it;
/// `usual`: the style of a kind that no words have.
pub fn named(document: &Document, mut style: impl FnMut(&str) -> (String, Option<usize>), usual: Names) -> Names {
    let mut faces: BTreeMap<Id, (String, Option<usize>)> = BTreeMap::new();
    let mut weights: BTreeMap<(usize, String), usize> = BTreeMap::new();
    for paragraph in document.paragraphs.iter().filter(|p| crate::ends::of(p).is_none()) {
        let kind = sort(paragraph);
        let raw = match document.get(paragraph.face) { Some(Thing::Style(raw)) => raw.as_str(), _ => "" };
        let (name, of) = faces.entry(paragraph.face).or_insert_with(|| style(raw));
        // Of one that is of its kind for another reason the style says nothing.
        if name.is_empty() || *of != Some(kind) || kind == BODY && !paragraph.within.is_empty() && *name != usual[BODY] { continue; }
        *weights.entry((kind, name.clone())).or_default() += paragraph.rich.text.len();
    }
    let mut names = usual;
    for (sort, name) in names.iter_mut().enumerate() {
        let first = weights.get(&(sort, name.clone())).copied().unwrap_or(0);
        let most = weights.iter().filter(|((of, _), _)| *of == sort).fold((first, None), |best, ((_, other), &weight)| if weight > best.0 { (weight, Some(other)) } else { best });
        if let Some(other) = most.1 { *name = other.clone(); }
    }
    names
}
/// The styles that paragraphs have, where those stand, and whether all of them are titles of lists of contents, which look as headings do.
pub fn used(document: &Document, mut style: impl FnMut(&str) -> (String, Option<usize>)) -> Used {
    let mut faces: BTreeMap<Id, (Stands, bool)> = BTreeMap::new();
    for paragraph in &document.paragraphs {
        let has = |of: fn(&Frame) -> bool| paragraph.within.iter().any(of);
        let stands = if has(|frame| frame.cages()) { Stands::Aside } else if has(|frame| matches!(frame, Frame::Item(_))) { Stands::Listed } else { Stands::Text };
        let title = matches!(paragraph.kind, Kind::Contents(_));
        faces.entry(paragraph.face).and_modify(|old| *old = (stands.max(old.0), title && old.1)).or_insert((stands, title));
    }
    let mut used = Used::new();
    for (face, (stands, title)) in faces {
        let (name, _) = style(match document.get(face) { Some(Thing::Style(raw)) => raw, _ => "" });
        if !name.is_empty() { used.entry(name).and_modify(|old| *old = (stands.max(old.0), title && old.1)).or_insert((stands, title)); }
    }
    used
}
