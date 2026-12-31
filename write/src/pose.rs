//! How a picture is shown that is not as its file has it (000-APP-0386): cut at its sides, higher or lower than its width gives,
//! mirrored and turned, in this order. No system calls: tested on the host by tests/write_poses.rs.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// `cut`: what is away above, at the right, below and at the left, in thousandths of the whole picture; less than 0: room there. `high`: how
/// high it is, in thousandths of what the width of the rest gives. `mirrored`: its left is at the right. `turn`: tenths of a degree, as the
/// hand of a clock goes, around its middle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pose { pub cut: [i16; 4], pub high: u16, pub mirrored: bool, pub turn: u16 }
impl Default for Pose { fn default() -> Self { Self { cut: [0; 4], high: OWN, mirrored: false, turn: 0 } } }

const OWN: u16 = 1000;
/// From a hundredth of its height to sixty times it.
const HIGH: core::ops::RangeInclusive<u16> = 10..=60_000;
/// So much of a side is left at least, and so much room there is at most.
const LEFT: i16 = 10;
const ROOM: i16 = -5000;
/// A whole turn.
const ROUND: u16 = 3600;

/// A number of tenths, as `12.5`.
pub fn tenths(n: i32) -> String { format!("{}{}{}", if n < 0 { "-" } else { "" }, n.unsigned_abs() / 10, if n % 10 == 0 { String::new() } else { format!(".{}", n.unsigned_abs() % 10) }) }
fn whole(n: f32) -> f32 { ((if n < 0.0 { n - 0.5 } else { n + 0.5 }) as i32) as f32 }
/// Thousandths out of a part.
pub fn thousandths(part: f32) -> i16 { whole(part * 1000.0).clamp(-32_000.0, 32_000.0) as i16 }
/// Tenths of a degree out of degrees, however often they go around.
pub fn turned(degrees: f32) -> u16 { (whole(degrees.clamp(-1e6, 1e6) % 360.0 * 10.0) as i32).rem_euclid(ROUND.into()) as u16 }

impl Pose {
    /// One that a picture can have.
    pub fn sound(self) -> Option<Self> {
        let [above, right, below, left] = self.cut;
        let side = |a: i16, b: i16| a >= ROOM && b >= ROOM && i32::from(a) + i32::from(b) <= i32::from(1000 - LEFT);
        (HIGH.contains(&self.high) && self.turn < ROUND && side(above, below) && side(left, right)).then_some(self)
    }
    /// As its file has it, or at most of another height.
    pub fn plain(&self) -> bool { Self { high: OWN, ..*self } == Self::default() }
    /// What is left of its width and of its height, of 1.
    pub fn left(&self) -> (f32, f32) { let [above, right, below, left] = self.cut.map(i32::from); ((1000 - left - right) as f32 / 1000.0, (1000 - above - below) as f32 / 1000.0) }
    /// How wide and how high is what is shown of one of so many dots, before it is turned.
    pub fn shown(&self, (w, h): (u32, u32)) -> (f32, f32) { let (across, down) = self.left(); (w as f32 * across, h as f32 * down * f32::from(self.high) / 1000.0) }
    /// The sine and the cosine of its turn.
    pub fn sines(&self) -> (f32, f32) {
        let x = f64::from(self.turn % 900) * core::f64::consts::PI / 1800.0;
        // The first members of their series: they are right to a millionth in a quarter.
        let series = |first: f64, from: u32| { let (mut all, mut one, mut nth) = (first, first, from); while nth < from + 12 { one *= -x * x / f64::from((nth + 1) * (nth + 2)); all += one; nth += 2; } all };
        let (sin, cos) = if x == 0.0 { (0.0, 1.0) } else { (series(x, 1) as f32, series(1.0, 0) as f32) };
        match self.turn / 900 { 0 => (sin, cos), 1 => (cos, -sin), 2 => (-sin, -cos), _ => (-cos, sin) }
    }
    /// How wide and how high the room is that one so large takes once it is turned.
    pub fn around(&self, (wide, high): (f32, f32)) -> (f32, f32) {
        if self.turn == 0 { return (wide, high); }
        let (sin, cos) = self.sines();
        let (sin, cos) = (sin.abs(), cos.abs());
        (wide * cos + high * sin, wide * sin + high * cos)
    }
    /// How far its own upper left corner is from that of the room it then takes.
    pub fn corner(&self, (wide, high): (f32, f32)) -> (f32, f32) {
        let ((sin, cos), least) = (self.sines(), |a: f32, b: f32| -(a.min(0.0) + b.min(0.0)));
        (least(wide * cos, -high * sin), least(wide * sin, high * cos))
    }
    /// With the height that a file says: both lengths in inches, and how many dots it has. As near to its own as half a hundredth or as a
    /// dot is its own.
    pub fn heightened(self, (wide, high): (f32, f32), dots: Option<(u32, u32)>) -> Self {
        let Some((w, h)) = dots.map(|dots| Self { high: OWN, ..self }.shown(dots)).filter(|(w, h)| *w > 0.0 && *h > 0.0 && wide > 0.0 && high > 0.0) else { return Self { high: OWN, ..self } };
        let own = wide * h / w;
        let near = (own - high).abs() <= (own * 0.005).max(1.0 / 96.0);
        Self { high: if near { OWN } else { whole((high / own * 1000.0).min(60_000.0)).clamp((*HIGH.start()).into(), (*HIGH.end()).into()) as u16 }, ..self }
    }
    /// The words that say it in braces.
    pub fn words(&self, words: &mut Vec<String>) {
        if self.high != OWN { words.push(format!("stretch={}%", tenths(self.high.into()))); }
        if self.cut != [0; 4] { words.push(format!("cut={}%", self.cut.map(|side| tenths(side.into())).join(","))); }
        if self.mirrored { words.push("mirrored".into()); }
        if self.turn > 0 { words.push(format!("turn={}deg", tenths(self.turn.into()))); }
    }
    /// What a word says of it, if it is one of those; `None`: it says nothing that can be.
    pub fn takes(&mut self, name: &str, value: Option<&str>) -> Option<bool> {
        let number = |text: &str| crate::attributes::tenths(text);
        match (name, value) {
            ("stretch", Some(value)) => self.high = number(value.strip_suffix('%')?)?.try_into().ok()?,
            ("cut", Some(value)) => self.cut = value.strip_suffix('%')?.split(',').map(|side| number(side)?.try_into().ok()).collect::<Option<Vec<i16>>>()?.try_into().ok()?,
            ("turn", Some(value)) => self.turn = number(value.strip_suffix("deg")?)?.try_into().ok()?,
            ("mirrored", None) => self.mirrored = true,
            _ => return Some(false),
        }
        self.sound().map(|_| true)
    }
    /// What it is, for people, after the picture's name.
    pub fn told(&self) -> String {
        let mut out = String::new();
        if self.high != OWN { out += &format!(", {}% high", tenths(self.high.into())); }
        if self.cut != [0; 4] { out += ", cut"; }
        if self.mirrored { out += ", mirrored"; }
        if self.turn > 0 { out += &format!(", turned by {}°", tenths(self.turn.into())); }
        out
    }
}
