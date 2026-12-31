//! The paper a document is meant for (258-APP-0354): how wide and high a sheet is, and its margins. No system calls: tested on
//! the host by tests/write_papers.rs.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A sheet, in tenths of a millimetre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Paper { pub wide: u16, pub high: u16, /** Top, right, bottom, left. */ pub margins: [u16; 4], /** How far the head of a page is from the sheet's upper edge, and its foot from the lower one. */ pub ends: [u16; 2] }

/// Sheets that have names, as they stand.
pub const NAMED: [(&str, u16, u16); 8] = [("A4", 2100, 2970), ("A5", 1480, 2100), ("A3", 2970, 4200), ("A6", 1050, 1480), ("B5", 1760, 2500), ("Letter", 2159, 2794), ("Legal", 2159, 3556), ("Tabloid", 2794, 4318)];

/// An inch, which the text has at least each way; and the longest side.
pub const LEAST: u16 = 254;
const MOST: u16 = 12_000;
/// How far a file's sheet is from the one it means: 11 907 or 11 900 twentieths of a point are an A4 sheet's side too.
const NEAR: u16 = 3;

/// A new document's.
impl Default for Paper { fn default() -> Self { Self { wide: 2100, high: 2970, margins: [200, 200, 200, 250], ends: ENDS } } }
/// Half an inch, about, as in Word.
pub const ENDS: [u16; 2] = [125; 2];

fn tenths(inches: f32) -> Option<u16> { (0.0..=100.0).contains(&inches).then(|| (inches * 254.0 + 0.5) as u16) }
/// Tenths of a millimetre as millimetres.
pub fn millimetres(n: u16) -> String { if n % 10 == 0 { format!("{}", n / 10) } else { format!("{}.{}", n / 10, n % 10) } }
/// The tenths in a number of millimetres; a comma is a point.
pub fn number(text: &str) -> Option<u16> {
    let text = text.strip_suffix("mm").unwrap_or(text);
    let (whole, part) = text.split_once(['.', ',']).unwrap_or((text, ""));
    if whole.is_empty() || whole.len() > 4 || ![whole, part].iter().all(|digits| digits.bytes().all(|b| b.is_ascii_digit())) { return None; }
    whole.parse::<u16>().ok()?.checked_mul(10)?.checked_add(part.bytes().next().map_or(0, |b| u16::from(b - b'0')))
}

impl Paper {
    /// One with room for a text.
    pub fn sound(self) -> Option<Self> {
        let ([top, right, bottom, left], [head, foot]) = (self.margins.map(u32::from), self.ends.map(u32::from));
        (self.wide <= MOST && self.high <= MOST && u32::from(self.wide) >= left + right + u32::from(LEAST) && u32::from(self.high) >= top + bottom + u32::from(LEAST) && head.max(foot) <= u32::from(self.high / 2)).then_some(self)
    }
    /// One of a file's lengths in inches; none if a text has no room on it.
    pub fn of(wide: f32, high: f32, margins: [f32; 4]) -> Option<Self> {
        let mut own = Self { wide: tenths(wide)?, high: tenths(high)?, margins: [0; 4], ..Self::default() };
        for (to, margin) in own.margins.iter_mut().zip(margins) { *to = tenths(margin.max(0.0))?; }
        let near = |a: u16, b: u16| a.abs_diff(b) <= NEAR;
        for (_, wide, high) in NAMED { for (wide, high) in [(wide, high), (high, wide)] { if near(own.wide, wide) && near(own.high, high) { (own.wide, own.high) = (wide, high); } } }
        own.sound()
    }
    /// How wide the text is, in inches.
    pub fn text(&self) -> f32 { f32::from(self.wide - self.margins[1] - self.margins[3]) / 254.0 }
    /// The name of its size, and whether it lies on its side.
    pub fn name(&self) -> Option<(&'static str, bool)> { NAMED.iter().find_map(|&(name, wide, high)| if (self.wide, self.high) == (wide, high) { Some((name, false)) } else if (self.wide, self.high) == (high, wide) { Some((name, true)) } else { None }) }
    /// Its margins as people write them.
    pub fn sides(&self, between: &str) -> String { self.margins.map(millimetres).join(between) }
    pub fn size(&self, between: &str) -> String { format!("{}{between}{}", millimetres(self.wide), millimetres(self.high)) }
    /// What it is, for people.
    pub fn told(&self) -> String {
        let name = match self.name() { Some((name, false)) => format!("{name}, "), Some((name, true)) => format!("{name} on its side, "), None => String::new() };
        let ends = if self.ends == ENDS { String::new() } else { format!(", head and foot {} mm from the edges", self.ends.map(millimetres).join(", ")) };
        format!("{name}{} mm, margins {} mm{ends}", self.size(" × "), self.sides(", "))
    }

    /// The words that say it in a file of `write`'s own format.
    pub fn said(&self) -> String {
        let size = match self.name() { Some((name, false)) => String::from(name), Some((name, true)) => format!("{name}-landscape"), None => self.size("x") };
        let ends = if self.ends == ENDS { String::new() } else { format!(" ends={}", self.ends.map(millimetres).join(",")) };
        format!("paper={size} margins={}{ends}", if self.margins == [self.margins[0]; 4] { millimetres(self.margins[0]) } else { self.sides(",") })
    }
    /// One of these words.
    pub fn takes(&mut self, name: &str, value: &str) -> Option<()> {
        match name { "paper" => (self.wide, self.high) = Self::sized(value)?, "margins" => self.margins = Self::margined(value)?, "ends" => self.ends = ended(value)?, _ => return None }
        Some(())
    }
    /// The size in such a word.
    pub fn sized(word: &str) -> Option<(u16, u16)> {
        let (name, lies) = match word.strip_suffix("-landscape") { Some(name) => (name, true), None => (word, false) };
        if let Some(&(_, wide, high)) = NAMED.iter().find(|(other, ..)| other.eq_ignore_ascii_case(name)) { return Some(if lies { (high, wide) } else { (wide, high) }); }
        let (wide, high) = word.split_once('x')?;
        Some((number(wide)?, number(high)?))
    }
    /// Its margins in such a word, or typed: one for all sides, or each.
    pub fn margined(word: &str) -> Option<[u16; 4]> {
        let all = numbers(word)?;
        match all[..] { [one] => Some([one; 4]), [top, right, bottom, left] => Some([top, right, bottom, left]), _ => None }
    }
}

/// How far a head and a foot are from the edges, in such a word: one for both, or each.
pub fn ended(word: &str) -> Option<[u16; 2]> { match numbers(word)?[..] { [one] => Some([one; 2]), [head, foot] => Some([head, foot]), _ => None } }

/// Numbers that are typed with spaces, `x` or commas between them; where there is another sign, a comma may be a point.
pub fn numbers(text: &str) -> Option<Vec<u16>> {
    let text = text.trim();
    let between = [' ', ';', '×', 'x'];
    if text.contains(between) { text.split(between).filter(|part| !part.is_empty()).map(|part| number(part.trim_end_matches(','))).collect() } else { text.split(',').map(number).collect() }
}
