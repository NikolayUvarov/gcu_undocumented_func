//! The colours of a page (ISO 32000-1, 8.6): what the numbers of each colour space look like on a screen. Profiles are not
//! followed: a space with one is taken as the plain space of as many colours, which is what most of them are near to.
use super::file::File;
use super::function::{numbers, Function};
use super::value::Value;
use alloc::rc::Rc;
use alloc::vec::Vec;
use mind::voice::math::pow;

const DEEPEST: usize = 8;

#[derive(Debug)]
pub enum Space {
    Gray, Rgb, Cmyk,
    Lab { range: [f64; 4] },
    /// Numbers of colours that are listed.
    Listed(Vec<u32>),
    /// An ink told by how much of it there is, and what it looks like in another space.
    Ink { count: usize, of: Rc<Space>, by: Function, /** `None`: it leaves no trace. */ none: bool },
    /// A pattern instead of a colour; what a pattern without colours of its own is drawn in.
    Pattern(Option<Rc<Space>>),
}

pub fn rgb(r: f64, g: f64, b: f64) -> u32 { let of = |n: f64| (n.clamp(0.0, 1.0) * 255.0 + 0.5) as u32; of(r) << 16 | of(g) << 8 | of(b) }

/// What each printed ink on white, and each of them over the others, looks like: cyan 1, magenta 2, yellow 4, black 8.
const INKS: [[u8; 3]; 16] = [
    [255, 255, 255], [0, 174, 239], [236, 0, 140], [46, 49, 146], [255, 242, 0], [0, 166, 81], [237, 28, 36], [54, 54, 57],
    [35, 31, 32], [0, 15, 33], [35, 0, 8], [0, 0, 6], [28, 26, 0], [0, 19, 0], [33, 0, 0], [0, 0, 0],
];

/// Four inks, each of 0 to 255: the mean of what they look like alone and over one another, by the part of the paper each
/// covers.
pub fn inks([c, m, y, k]: [u8; 4]) -> u32 {
    let full = |n: u8| n as u32 + (n >> 7) as u32; // 256: all of it
    let (c, m, y, k) = (full(c), full(m), full(y), full(k));
    let mut sums = [0u64; 3];
    for (i, look) in INKS.iter().enumerate() {
        let part = |bit: usize, n: u32| (if i >> bit & 1 == 1 { n } else { 256 - n }) as u64;
        let part = part(0, c) * part(1, m) * part(2, y) * part(3, k);
        if part != 0 { for (sum, &look) in sums.iter_mut().zip(look) { *sum += part * look as u64; } }
    }
    let of = |sum: u64| ((sum + (1 << 31)) >> 32) as u32;
    of(sums[0]) << 16 | of(sums[1]) << 8 | of(sums[2])
}

impl Space {
    /// A space by its name or its description; names are looked for among a page's resources first by who asks.
    pub fn new(file: &File, value: &Value) -> Option<Rc<Self>> { Self::read(file, value, 0) }

    fn read(file: &File, value: &Value, deep: usize) -> Option<Rc<Self>> {
        if deep > DEEPEST { return None; }
        let value = file.value(value);
        if let Some(name) = value.name() {
            return Some(Rc::new(match name {
                b"DeviceGray" | b"G" | b"CalGray" => Space::Gray, b"DeviceRGB" | b"RGB" | b"CalRGB" => Space::Rgb, b"DeviceCMYK" | b"CMYK" => Space::Cmyk,
                b"Pattern" => Space::Pattern(None),
                _ => return None,
            }));
        }
        let list = value.list()?;
        let of = |nth: usize| list.get(nth).unwrap_or(&Value::Null);
        Some(Rc::new(match file.value(of(0)).name()? {
            b"CalGray" | b"DeviceGray" | b"G" => Space::Gray,
            b"CalRGB" | b"DeviceRGB" | b"RGB" => Space::Rgb,
            b"DeviceCMYK" | b"CMYK" => Space::Cmyk,
            b"Lab" => {
                let dict = file.value(of(1));
                let dict = dict.dict()?;
                let range = numbers(file, dict.get("Range"));
                Space::Lab { range: range.try_into().unwrap_or([-100.0, 100.0, -100.0, 100.0]) }
            }
            b"ICCBased" => {
                let stream = file.value(of(1));
                let dict = stream.dict()?;
                match file.get(dict, "N").whole() {
                    Some(1) => Space::Gray, Some(4) => Space::Cmyk,
                    // One of three may be told apart by what else it may be read as.
                    Some(3) => return match Self::read(file, dict.get("Alternate"), deep + 1) { Some(space) if matches!(*space, Space::Lab { .. }) => Some(space), _ => Some(Rc::new(Space::Rgb)) },
                    _ => return Self::read(file, dict.get("Alternate"), deep + 1),
                }
            }
            b"Indexed" | b"I" => {
                let base = Self::read(file, of(1), deep + 1)?;
                if matches!(*base, Space::Listed(_) | Space::Pattern(_)) { return None; }
                let most = file.value(of(2)).count()?.min(255);
                let table = match file.value(of(3)) { Value::Text(text) => text.to_vec(), Value::Stream(stream) => file.unpacked(&stream, 1 << 16).data, _ => return None };
                let count = base.count();
                let scale = base.scale();
                Space::Listed((0..=most).map(|i| {
                    let bytes: Vec<f64> = (0..count).map(|c| { let n = table.get(i * count + c).copied().unwrap_or(0) as f64 / 255.0; scale[c.min(3)][0] + n * (scale[c.min(3)][1] - scale[c.min(3)][0]) }).collect();
                    base.look(&bytes)
                }).collect())
            }
            b"Separation" | b"DeviceN" => {
                let names = file.value(of(1));
                let count = names.list().map_or(1, <[Value]>::len);
                if count == 0 || count > 32 { return None; }
                let none = names.is("None") || names.list().is_some_and(|all| all.iter().all(|name| file.value(name).is("None")));
                Space::Ink { count, of: Self::read(file, of(2), deep + 1)?, by: Function::new(file, of(3))?, none }
            }
            b"Pattern" => Space::Pattern(Self::read(file, of(1), deep + 1)),
            _ => return None,
        }))
    }

    /// How many numbers tell a colour.
    pub fn count(&self) -> usize { match self { Space::Gray | Space::Listed(_) => 1, Space::Rgb | Space::Lab { .. } => 3, Space::Cmyk => 4, Space::Ink { count, .. } => *count, Space::Pattern(of) => of.as_ref().map_or(0, |of| of.count()) } }

    /// The least and the most that each number may be (of the first four; the rest are as the last).
    pub fn scale(&self) -> [[f64; 2]; 4] {
        match self { Space::Lab { range: [a, b, c, d], .. } => [[0.0, 100.0], [*a, *b], [*c, *d], [0.0, 1.0]], Space::Listed(all) => [[0.0, all.len().saturating_sub(1) as f64]; 4], _ => [[0.0, 1.0]; 4] }
    }

    /// The colour a page begins with in this space.
    pub fn first(&self) -> Vec<f64> {
        match self {
            Space::Cmyk => alloc::vec![0.0, 0.0, 0.0, 1.0],
            Space::Ink { count, .. } => alloc::vec![1.0; *count],
            Space::Lab { range: [a, b, c, d], .. } => alloc::vec![0.0, 0f64.clamp(*a, b.max(*a)), 0f64.clamp(*c, d.max(*c))],
            _ => alloc::vec![0.0; self.count()],
        }
    }

    /// Whether what is drawn in it is seen at all.
    pub fn is_seen(&self) -> bool { !matches!(self, Space::Ink { none: true, .. }) }

    pub fn look(&self, colour: &[f64]) -> u32 {
        let of = |nth: usize| colour.get(nth).copied().unwrap_or(0.0);
        match self {
            Space::Gray => rgb(of(0), of(0), of(0)),
            Space::Rgb => rgb(of(0), of(1), of(2)),
            Space::Cmyk => inks([0, 1, 2, 3].map(|i| (of(i).clamp(0.0, 1.0) * 255.0 + 0.5) as u8)),
            Space::Listed(all) => all.get(of(0).max(0.0) as usize).or(all.last()).copied().unwrap_or(0),
            Space::Ink { of, by, count, .. } => { let mut all = colour.to_vec(); all.resize(*count, 0.0); of.look(&by.of(&all)) }
            Space::Pattern(_) => 0,
            Space::Lab { range } => {
                let m = (of(0).clamp(0.0, 100.0) + 16.0) / 116.0;
                let (l, n) = (m + of(1).clamp(range[0], range[1].max(range[0])) / 500.0, m - of(2).clamp(range[2], range[3].max(range[2])) / 200.0);
                let back = |x: f64| if x >= 6.0 / 29.0 { x * x * x } else { 108.0 / 841.0 * (x - 4.0 / 29.0) };
                // By the space's own white, onto the screen's: what is white there is white here.
                let (x, y, z) = (back(l) * 0.9505, back(m), back(n) * 1.089);
                let bent = |n: f64| if n <= 0.0031308 { 12.92 * n } else { 1.055 * pow(n, 1.0 / 2.4) - 0.055 };
                rgb(bent(3.2406 * x - 1.5372 * y - 0.4986 * z), bent(-0.9689 * x + 1.8758 * y + 0.0415 * z), bent(0.0557 * x - 0.2040 * y + 1.0570 * z))
            }
        }
    }
}
