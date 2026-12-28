//! How a cell looks beside the format of its numbers (259-APP-0293): bold, slanted, its place in the column, its colours,
//! and what a file says of it that a screen of characters cannot show but the file gets back.
//!
//! A screen's cell has one colour for its sign and one behind it, and no bold letters. A bold text is brighter there. The
//! colours of a file are chosen for white paper: one that could not be read where it stands here is moved away from what
//! is behind it.
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// Where in its column a text or a number stands. As usual: texts left, numbers right, the rest in the middle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side { #[default] Usual, Left, Middle, Right }

/// What a file says beside the rest: the attribute's number in `cell_styles::KEPT`, and its value.
pub type Kept = Vec<(u8, Rc<str>)>;
// Where `KEPT` has the line for all sides of a cell and the width of its parts; those for each side follow, in the order of
// `cell_styles::Edge`.
pub const LINE: u8 = 0;
pub const PARTS: u8 = 5;
pub const LINES: core::ops::Range<u8> = 0..10;
/// Whether what a look says of `at` is in place of what another one says of `other`: one line for all sides of each.
pub fn covers(at: u8, other: u8) -> bool { LINES.contains(&other) && other / PARTS == at / PARTS && at % PARTS == 0 && other % PARTS != 0 }

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Face { pub bold: bool, pub slanted: bool, pub side: Side, /** The colour of its signs, 0xRRGGBB. */ pub ink: Option<u32>, /** The colour behind them. */ pub ground: Option<u32>, pub kept: Kept }

/// The colours offered, by name.
pub const COLOURS: [(&str, u32); 19] = [
    ("black", 0x000000), ("white", 0xFFFFFF), ("grey", 0x808080), ("light grey", 0xD9D9D9), ("red", 0xC00000), ("bright red", 0xFF0000), ("light red", 0xFFC7CE), ("orange", 0xED7D31), ("light orange", 0xFCE4D6), ("yellow", 0xFFFF00),
    ("light yellow", 0xFFF2CC), ("green", 0x00863D), ("light green", 0xC6EFCE), ("cyan", 0x00B0C0), ("light cyan", 0xDDF4F6), ("blue", 0x1F4E9E), ("light blue", 0xDDEBF7), ("violet", 0x7030A0), ("light violet", 0xE4DFEC),
];

pub fn colour_name(colour: u32) -> String { COLOURS.iter().find(|(_, other)| *other == colour).map_or_else(|| format!("#{:06X}", colour), |(name, _)| String::from(*name)) }

impl Face {
    pub fn is_plain(&self) -> bool { *self == Self::default() }

    /// `bold, in the middle, red on light yellow`; nothing of a usual one.
    pub fn in_words(&self) -> String {
        let side = match self.side { Side::Usual => None, Side::Left => Some("left"), Side::Middle => Some("in the middle"), Side::Right => Some("right") };
        let colours = match (self.ink, self.ground) { (None, None) => None, (Some(ink), None) => Some(colour_name(ink)), (None, Some(ground)) => Some(format!("on {}", colour_name(ground))), (Some(ink), Some(ground)) => Some(format!("{} on {}", colour_name(ink), colour_name(ground))) };
        let words = [self.bold.then_some("bold"), self.slanted.then_some("italic"), side];
        let mut all: Vec<String> = words.into_iter().flatten().map(String::from).collect();
        all.extend(colours);
        all.join(", ")
    }

    /// The colour of its signs on `ground`; `usual`: a plain, a bold and a slanted cell's where they have none of their own.
    pub fn ink_on(&self, ground: u32, usual: Option<[u32; 3]>) -> u32 {
        // Black for white paper is no colour of its own where the paper is dark.
        let own = self.ink.filter(|&ink| ink != 0 || usual.is_none()).unwrap_or_else(|| match usual {
            Some([plain, bold, slanted]) => if self.bold { bold } else if self.slanted { slanted } else { plain },
            // On a ground of its own bold is what stands out most from it.
            None => match (light(ground) > MIDDLE, self.bold) { (true, true) => 0x000000, (true, false) => 0x303030, (false, true) => 0xFFFFFF, (false, false) => 0xD8D8D8 },
        });
        readable(own, ground)
    }
}

// How light a colour is, of 10000: the squares stand in for the curve of a screen.
fn light(colour: u32) -> u32 {
    let part = |shift: u32| { let part = colour >> shift & 0xFF; part * part };
    (2126 * part(16) + 7152 * part(8) + 722 * part(0)) / 65025
}
// As light as the grey that black and white are equally far from.
const MIDDLE: u32 = 1791;

// Whether signs of one colour can be read on the other: 3 to 1, as large letters need it (WCAG 2.2, 1.4.3).
fn is_readable(ink: u32, ground: u32) -> bool { let (a, b) = (light(ink), light(ground)); a.max(b) + 500 >= 3 * (a.min(b) + 500) }

/// The colour, or the nearest one on the way to white or black that can be read on `ground`.
pub fn readable(ink: u32, ground: u32) -> u32 {
    let to = if light(ground) > MIDDLE { 0x000000 } else { 0xFFFFFF };
    let step = |by: u32| [16, 8, 0].iter().fold(0, |all, shift| { let (from, to) = (ink >> shift & 0xFF, to >> shift & 0xFF); all | (from * (8 - by) + to * by) / 8 << shift });
    (0..8).map(step).find(|&colour| is_readable(colour, ground)).unwrap_or(to)
}

/// A little lighter or darker than the colour: a line on it that does not stand out.
pub fn shade(colour: u32) -> u32 {
    let to = if light(colour) > MIDDLE { 0 } else { 0xFF };
    [16, 8, 0].iter().fold(0, |all, shift| all | ((colour >> shift & 0xFF) * 3 + to) / 4 << shift)
}
