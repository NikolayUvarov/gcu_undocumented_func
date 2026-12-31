//! Where a picture stands that is none of the words (000-APP-0381): how far across the text and how far down, and what the words
//! do there. Lengths are tenths of a millimetre. No system calls: tested on the host by tests/write_sites.rs.
use crate::doc::Align;
use crate::paper::Paper;
use crate::styles::millimetres;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// At the left edge of the text, in its middle, at its right edge, or so far from its left one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Across { #[default] Left, Middle, Right, At(i16) }

/// So far below the top of its paragraph, or below the upper edge of the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Down { Lower(i16), Sheet(i16) }
impl Default for Down { fn default() -> Self { Down::Lower(0) } }

/// The words stand at both its sides, only at its left, only at its right, or above and below it; or it stands over them, or
/// behind them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Wrap { #[default] Both, Left, Right, Apart, Over, Behind }
impl Wrap { /** The words leave room for it. */ pub fn takes(self) -> bool { !matches!(self, Wrap::Over | Wrap::Behind) } }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Site { pub across: Across, pub down: Down, pub wrap: Wrap }

/// How far either way; and how wide a picture may be that stands so, in hundredths of the text's width.
pub const FAR: i16 = 12_000;
pub const WIDEST: u8 = 250;

pub const WRAPS: [(&str, Wrap); 6] = [("both", Wrap::Both), ("left", Wrap::Left), ("right", Wrap::Right), ("apart", Wrap::Apart), ("over", Wrap::Over), ("behind", Wrap::Behind)];

impl Site {
    /// At an edge of the text, with the words beside it.
    pub const LEFT: Site = Site { across: Across::Left, down: Down::Lower(0), wrap: Wrap::Both };
    pub const RIGHT: Site = Site { across: Across::Right, down: Down::Lower(0), wrap: Wrap::Both };

    /// One with lengths that something can have, in its one form: where the text begins is at the left.
    pub fn sound(mut self) -> Option<Self> {
        if self.across == Across::At(0) { self.across = Across::Left; }
        let near = |n: i16| (-FAR..=FAR).contains(&n);
        (match self.across { Across::At(n) => near(n), _ => true } && match self.down { Down::Lower(n) | Down::Sheet(n) => near(n) }).then_some(self)
    }
    /// The words that say it in braces.
    pub fn words(&self, words: &mut Vec<String>) {
        words.push(match self.across { Across::Left => "align=left".into(), Across::Middle => "align=center".into(), Across::Right => "align=right".into(), Across::At(n) => format!("from-left={}mm", millimetres(n)) });
        match self.down { Down::Lower(0) => {} Down::Lower(n) => words.push(format!("lower={}mm", millimetres(n))), Down::Sheet(n) => words.push(format!("from-top={}mm", millimetres(n))) }
        if self.wrap != Wrap::Both { words.push(format!("wrap={}", WRAPS[self.wrap as usize].0)); }
    }
    /// What it is, for people, after the picture's name.
    pub fn told(&self) -> String {
        let mut out = match self.across { Across::Left => " at the left".into(), Across::Middle => " in the middle".into(), Across::Right => " at the right".into(), Across::At(n) => format!(" {} mm from the left", millimetres(n)) };
        match self.down { Down::Lower(0) => {} Down::Lower(n) => out += &format!(" {} mm lower", millimetres(n)), Down::Sheet(n) => out += &format!(" {} mm from the top", millimetres(n)) }
        out += match self.wrap { Wrap::Both => "", Wrap::Left => ", words at its left", Wrap::Right => ", words at its right", Wrap::Apart => ", no words beside it", Wrap::Over => ", over the words", Wrap::Behind => ", behind the words" };
        out
    }
}

/// What braces say of it, word by word.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Said { across: Option<i16>, down: Option<Down>, wrap: Option<Wrap> }
impl Said {
    pub fn takes(&mut self, name: &str, value: &str) -> Option<()> {
        let far = || crate::attributes::tenths(value.strip_suffix("mm")?).and_then(|n| i16::try_from(n).ok()).filter(|n| (-FAR..=FAR).contains(n));
        match name {
            "from-left" => self.across = Some(far()?),
            "lower" => self.down = Some(Down::Lower(far()?)),
            "from-top" => self.down = Some(Down::Sheet(far()?)),
            _ => self.wrap = Some(WRAPS.iter().find(|(name, _)| *name == value)?.1),
        }
        Some(())
    }
    pub fn any(&self) -> bool { *self != Self::default() }
    /// Where the picture stands then; none: what is said does not go together.
    pub fn site(&self, align: Align) -> Option<Option<Site>> {
        let across = match (self.across, align) { (Some(n), Align::Own) => Across::At(n), (None, Align::Left) => Across::Left, (None, Align::Centre) => Across::Middle, (None, Align::Right) => Across::Right, (None, Align::Own) if !self.any() => return Some(None), _ => return None };
        Site { across, down: self.down.unwrap_or_default(), wrap: self.wrap.unwrap_or_default() }.sound().map(Some)
    }
}

/// Tenths of a millimetre that a file says in inches.
pub fn tenths(inches: f32) -> i16 { let n = inches * 254.0; (if n < 0.0 { n - 0.5 } else { n + 0.5 }).clamp(-f32::from(FAR), f32::from(FAR)) as i16 }
pub fn inches(tenths: i16) -> f32 { f32::from(tenths) / 254.0 }

/// What a length of a file is measured from: across, the text's left edge, the sheet's, or a margin; down, the paragraph, the sheet or
/// a margin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From { Text, Sheet, /** The margin before the text. */ Before, /** The one behind it. */ After }
/// Which end of that it stands at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At { First, Middle, Last, Of(f32) }

/// The place across: `own`: how wide it is.
pub fn lies(from: From, at: At, own: f32, paper: &Paper) -> Across {
    let [right, left] = [paper.margins[1], paper.margins[3]].map(|margin| f32::from(margin) / 254.0);
    let text = paper.text();
    let (begin, room) = match from { From::Text => (0.0, text), From::Sheet => (-left, left + text + right), From::Before => (-left, left), From::After => (text, right) };
    match (from, at) {
        (From::Text, At::First) => Across::Left,
        (From::Text, At::Middle) => Across::Middle,
        (From::Text, At::Last) => Across::Right,
        (_, At::First) => Across::At(tenths(begin)),
        (_, At::Middle) => Across::At(tenths(begin + (room - own) / 2.0)),
        (_, At::Last) => Across::At(tenths(begin + room - own)),
        (_, At::Of(n)) => Across::At(tenths(begin + n)),
    }
}
/// The place down; `from`: `Text` is the paragraph, `None` the text's room on the sheet.
pub fn falls(from: Option<From>, at: At, own: f32, paper: &Paper) -> Down {
    let [top, bottom] = [paper.margins[0], paper.margins[2]].map(|margin| f32::from(margin) / 254.0);
    let high = f32::from(paper.high) / 254.0;
    let (begin, room) = match from { Some(From::Text) => return Down::Lower(match at { At::Of(n) => tenths(n), _ => 0 }), None => (top, high - top - bottom), Some(From::Sheet) => (0.0, high), Some(From::Before) => (0.0, top), Some(From::After) => (high - bottom, bottom) };
    Down::Sheet(tenths(match at { At::First => begin, At::Middle => begin + (room - own) / 2.0, At::Last => begin + room - own, At::Of(n) => begin + n }))
}
