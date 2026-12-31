//! Forms of shapes in office files (000-APP-0406): what a file says of one of its own by numbers that hang on its width and height
//! (ISO/IEC 29500-1, 20.1.9), and those that it only names. No system calls: tested on the host by tests/write_figures.rs.
use super::xml::{children, find, first, inside};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::f64::consts::PI;
use mind::outline::Path;
use mind::package::said;
use mind::voice::math::{cos, sin, sqrt};

/// A part of a shape: its outline, how much lighter (or darker, less than 0) than the shape its ground is, in hundredths; none: it has
/// no ground; and whether it has a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Form { pub path: Path, pub ground: Option<i8>, pub line: bool }

/// A numbered name is one that a file can say otherwise. Names, usual numbers of those; reckoned lengths; the parts, `/` between them;
/// where words stand in it. An angle is told in 60000ths of a degree. Parts: `-f` no ground, `-s` no line, `+20` lighter,
/// `21600x21600` the size that its numbers are of; `S`: a star with so many points around a middle, by how far these and the inner
/// ones are from it.
const FORMS: &str = include_str!("forms.txt");

/// How far a point is turned from the right, as the hand of a clock goes.
pub fn angle(x: f64, y: f64) -> f64 {
    if x == 0.0 && y == 0.0 { return 0.0; }
    // Halved until the series is short; the sum of what is left is right to the last figures of a page.
    let (a, b) = (x.abs(), y.abs());
    let mut part = if a > b { b / a } else { a / b };
    for _ in 0..3 { part /= 1.0 + sqrt(1.0 + part * part); }
    let (mut all, mut one, mut nth) = (0.0, part, 1.0);
    while nth < 30.0 { all += one / nth; one *= -part * part; nth += 2.0; }
    let near = all * 8.0;
    let near = if a > b { near } else { PI / 2.0 - near };
    let near = if x < 0.0 { PI - near } else { near };
    if y < 0.0 { -near } else { near }
}
const DEGREE: f64 = 60_000.0;
fn round(of: f64) -> f64 { of / DEGREE * PI / 180.0 }
fn told(angle: f64) -> f64 { angle * 180.0 / PI * DEGREE }

/// The lengths of a shape by their names.
pub struct Lengths { all: BTreeMap<String, f64> }
impl Lengths {
    pub fn new(wide: f64, high: f64) -> Self {
        let (mut all, short) = (BTreeMap::new(), wide.min(high));
        for (name, of) in [("w", wide), ("h", high), ("l", 0.0), ("t", 0.0), ("r", wide), ("b", high), ("hc", wide / 2.0), ("vc", high / 2.0), ("ss", short), ("ls", wide.max(high)), ("cd2", 180.0 * DEGREE), ("cd4", 90.0 * DEGREE), ("cd8", 45.0 * DEGREE), ("3cd4", 270.0 * DEGREE), ("3cd8", 135.0 * DEGREE), ("5cd8", 225.0 * DEGREE), ("7cd8", 315.0 * DEGREE)] { all.insert(name.into(), of); }
        for (name, of, parts) in [("wd", wide, &[2, 3, 4, 5, 6, 8, 10, 12, 16, 32][..]), ("hd", high, &[2, 3, 4, 5, 6, 8, 10, 12, 16, 32]), ("ssd", short, &[2, 4, 6, 8, 16, 32])] { for part in parts { all.insert(format!("{name}{part}"), of / f64::from(*part)); } }
        Self { all }
    }
    /// A number, or what a name stands for.
    pub fn of(&self, name: &str) -> f64 { self.all.get(name).copied().or_else(|| name.parse().ok()).filter(|n: &f64| n.is_finite()).unwrap_or(0.0) }
    fn put(&mut self, name: &str, says: &str) {
        let mut words = says.split_ascii_whitespace();
        let does = words.next().unwrap_or("");
        let [x, y, z] = [(); 3].map(|_| words.next().map_or(0.0, |word| self.of(word)));
        let part = |of: f64, by: f64| if by == 0.0 { 0.0 } else { of / by };
        let is = match does {
            "val" => x, "*/" => part(x * y, z), "+-" => x + y - z, "+/" => part(x + y, z), "?:" => if x > 0.0 { y } else { z },
            "abs" => x.abs(), "sqrt" => sqrt(x.max(0.0)), "max" => x.max(y), "min" => x.min(y), "mod" => sqrt(x * x + y * y + z * z),
            "pin" => if y < x { x } else if y > z { z } else { y },
            "sin" => x * sin(round(y)), "cos" => x * cos(round(y)), "tan" => part(x * sin(round(y)), cos(round(y))),
            "at2" => told(angle(x, y)), "cat2" => x * cos(angle(y, z)), "sat2" => x * sin(angle(y, z)),
            _ => self.of(does),
        };
        self.all.insert(name.into(), if is.is_finite() { is } else { 0.0 });
    }
}

/// Such a form by its name: its parts, and where words stand in it: left, top, right, bottom.
pub fn named(name: &str, own: &[(String, f64)], wide: f64, high: f64) -> Option<(Vec<Form>, [f64; 4])> {
    let line = FORMS.lines().find(|line| line.split('|').next().is_some_and(|names| names.split(' ').any(|one| one == name)))?;
    let mut fields = line.split('|').skip(1);
    let mut lengths = Lengths::new(wide, high);
    for one in fields.next()?.split_ascii_whitespace() {
        let (name, usual) = one.split_once('=')?;
        lengths.all.insert(name.into(), own.iter().find(|(other, _)| other == name).map_or_else(|| usual.parse().unwrap_or(0.0), |(_, own)| *own));
    }
    for one in fields.next()?.split(';').filter(|one| !one.is_empty()) { let (name, says) = one.split_once('=')?; lengths.put(name, says); }
    let forms = drawn(fields.next()?, &lengths, (wide, high));
    let mut words = fields.next()?.split_ascii_whitespace().map(|name| lengths.of(name));
    let mut side = |usual: f64| words.next().unwrap_or(usual);
    Some((forms, [side(0.0), side(0.0), side(wide), side(high)]))
}

/// One that the file draws itself, `a:custGeom`.
pub fn own(raw: &str, wide: f64, high: f64) -> (Vec<Form>, [f64; 4]) {
    let parts = children(inside(raw));
    let part = |name: &str| parts.iter().find(|(other, _)| *other == name).map_or("", |(_, whole)| *whole);
    let mut lengths = Lengths::new(wide, high);
    for list in ["a:avLst", "a:gdLst"] {
        for (_, guide) in children(inside(part(list))) { if let Some(tag) = first(guide) { if let (Some(name), Some(says)) = (said(&tag, "name"), said(&tag, "fmla")) { lengths.put(name, says); } } }
    }
    let mut says = String::new();
    for (name, way) in children(inside(part("a:pathLst"))) {
        let Some(tag) = first(way).filter(|_| name == "a:path") else { continue };
        if !says.is_empty() { says.push_str(" / "); }
        if let (Some(wide), Some(high)) = (said(&tag, "w"), said(&tag, "h")) { says.push_str(&format!("{wide}x{high} ")); }
        says.push_str(match said(&tag, "fill") { Some("none") => "-f ", Some("lighten") => "+40 ", Some("lightenLess") => "+20 ", Some("darken") => "-40 ", Some("darkenLess") => "-20 ", _ => "" });
        if matches!(said(&tag, "stroke"), Some("0" | "false")) { says.push_str("-s "); }
        for (name, step) in children(inside(way)) {
            let sign = match name { "a:moveTo" => "M", "a:lnTo" => "L", "a:cubicBezTo" => "C", "a:quadBezTo" => "Q", "a:arcTo" => "A", "a:close" => "Z", _ => continue };
            says.push_str(sign);
            let mut put = |tag: &str, names: &[&str]| if let Some(tag) = first(tag) { for name in names { says.push(' '); says.push_str(said(&tag, name).filter(|word| !word.is_empty() && !word.contains([' ', '/'])).unwrap_or("0")); } };
            if name == "a:arcTo" { put(step, &["wR", "hR", "stAng", "swAng"]); } else { for (_, point) in children(inside(step)) { put(point, &["x", "y"]); } }
            says.push(' ');
        }
    }
    let words = find(raw, "a:rect").and_then(|found| { let tag = first(&raw[found.tag])?; Some(["l", "t", "r", "b"].map(|side| said(&tag, side).map(|side| lengths.of(side)))) }).unwrap_or_default();
    let [left, top, right, bottom] = words;
    (drawn(&says, &lengths, (wide, high)), [left.unwrap_or(0.0), top.unwrap_or(0.0), right.unwrap_or(wide), bottom.unwrap_or(high)])
}

// The parts that words say.
fn drawn(says: &str, lengths: &Lengths, (wide, high): (f64, f64)) -> Vec<Form> {
    says.split('/').filter_map(|part| {
        let (mut form, mut scale) = (Form { path: Path::default(), ground: Some(0), line: true }, (1.0, 1.0));
        let mut words = part.split_ascii_whitespace();
        while let Some(word) = words.next() {
            let mut next = |count: usize| -> Vec<f64> { (0..count).map(|_| words.next().map_or(0.0, |word| lengths.of(word))).collect() };
            let (across, down) = scale;
            match word {
                "-f" => form.ground = None,
                "-s" => form.line = false,
                "M" => { let p = next(2); form.path.move_to(p[0] * across, p[1] * down); }
                "L" => { let p = next(2); form.path.line_to(p[0] * across, p[1] * down); }
                "C" => { let p = next(6); form.path.curve_to(core::array::from_fn(|nth| p[nth] * if nth % 2 == 0 { across } else { down })); }
                "Q" => {
                    let (p, (x, y)) = (next(4), form.path.at);
                    let (a, b, to) = (p[0] * across, p[1] * down, (p[2] * across, p[3] * down));
                    form.path.curve_to([x + (a - x) * 2.0 / 3.0, y + (b - y) * 2.0 / 3.0, to.0 + (a - to.0) * 2.0 / 3.0, to.1 + (b - to.1) * 2.0 / 3.0, to.0, to.1]);
                }
                // An angle is that of the line from the middle, not that of the circle it would be.
                "A" => {
                    let p = next(4);
                    let of = |turn: f64| { let turn = round(turn); if p[0] == 0.0 || p[1] == 0.0 { return turn; } let whole = mind::outline::floor(turn / (2.0 * PI) + 0.5) * 2.0 * PI; let rest = turn - whole; let near = angle(p[1].abs() * cos(rest), p[0].abs() * sin(rest)); whole + if near - rest > PI { near - 2.0 * PI } else if rest - near > PI { near + 2.0 * PI } else { near } };
                    let (from, to) = (of(p[2]), of(p[2] + p[3]));
                    form.path.arc([p[0] * across, p[1] * down], from, to - from);
                }
                "E" => { let p = next(4); form.path.arc([p[0] * across, p[1] * down], round(p[2]), round(p[3])); }
                "S" => {
                    let p = next(7);
                    let count = (p[0] as usize).clamp(2, 64);
                    for nth in 0..2 * count {
                        let (turn, far) = (nth as f64 * PI / count as f64 - PI / 2.0, if nth % 2 == 0 { (p[3], p[4]) } else { (p[5], p[6]) });
                        let (x, y) = (p[1] + far.0 * cos(turn), p[2] + far.1 * sin(turn));
                        if nth == 0 { form.path.move_to(x, y); } else { form.path.line_to(x, y); }
                    }
                    form.path.close();
                }
                "Z" => form.path.close(),
                word => match word.split_once('x') {
                    Some((w, h)) => { let of = |own: &str, all: f64| own.parse::<f64>().ok().filter(|own| *own > 0.0).map_or(1.0, |own| all / own); scale = (of(w, wide), of(h, high)); }
                    None => if let (Some(_), Ok(by)) = (form.ground, word.parse()) { form.ground = Some(by); },
                },
            }
        }
        (!form.path.is_empty()).then_some(form)
    }).collect()
}
