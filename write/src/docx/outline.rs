//! Outlines as the older way of drawing says them (ISO/IEC 29500-4, 19.1.2.19): letters for lines and curves, numbers that hang on what
//! was reckoned before them.
use crate::office::forms::{angle, Form};
use crate::office::xml::{children, first, inside};
use alloc::vec::Vec;
use core::f64::consts::PI;
use mind::outline::Path;
use mind::package::said;
use mind::voice::math::{cos, sin, sqrt};

/// A shape's outline, what is reckoned for it, its own numbers and the usual ones, and the size and the corner that these are of.
pub struct Kind<'a> { pub path: &'a str, pub formulas: &'a str, pub own: &'a str, pub usual: &'a str, pub size: (f64, f64), pub origin: (f64, f64) }

/// So many parts of a degree are one.
const DEGREE: f64 = 65_536.0;
fn round(of: f64) -> f64 { of / DEGREE * PI / 180.0 }
fn told(angle: f64) -> f64 { angle * 180.0 / PI * DEGREE }

#[derive(Clone, Copy, PartialEq)]
enum Word { Letter(&'static str), Number(f64) }
const LETTERS: [&str; 25] = ["nf", "ns", "ae", "al", "at", "ar", "wa", "wr", "qx", "qy", "qb", "ha", "hb", "hc", "hd", "he", "hf", "hg", "hh", "hi", "m", "l", "c", "x", "e"];
const MORE: [&str; 3] = ["t", "r", "v"];

impl Kind<'_> {
    fn numbers(&self) -> (Vec<f64>, Vec<f64>) {
        let part = |all: &str, nth: usize| all.split(',').nth(nth).map(str::trim).filter(|one| !one.is_empty()).and_then(|one| one.parse::<f64>().ok());
        let own: Vec<f64> = (0..8).map(|nth| part(self.own, nth).or_else(|| part(self.usual, nth)).unwrap_or(0.0)).collect();
        let mut all: Vec<f64> = Vec::new();
        for (_, one) in children(inside(self.formulas)).into_iter().take(1000) {
            let Some(tag) = first(one) else { continue };
            let mut words = said(&tag, "eqn").unwrap_or("").split_ascii_whitespace();
            let does = words.next().unwrap_or("");
            let [x, y, z] = [(); 3].map(|_| words.next().map_or(0.0, |word| self.of(word, &own, &all)));
            let part = |of: f64, by: f64| if by == 0.0 { 0.0 } else { of / by };
            let is = match does {
                "val" => x, "sum" => x + y - z, "prod" => part(x * y, z), "mid" => (x + y) / 2.0, "abs" => x.abs(), "min" => x.min(y), "max" => x.max(y),
                "if" => if x > 0.0 { y } else { z }, "mod" => sqrt(x * x + y * y + z * z), "sqrt" => sqrt(x.max(0.0)),
                "atan2" => told(angle(x, y)), "sin" => x * sin(round(y)), "cos" => x * cos(round(y)), "tan" => part(x * sin(round(y)), cos(round(y))),
                "cosatan2" => x * cos(angle(y, z)), "sinatan2" => x * sin(angle(y, z)), "sumangle" => x + (y - z) * DEGREE,
                "ellipse" => { let by = part(x, y); z * sqrt((1.0 - by * by).max(0.0)) }
                _ => 0.0,
            };
            all.push(if is.is_finite() { is } else { 0.0 });
        }
        (own, all)
    }
    fn of(&self, word: &str, own: &[f64], all: &[f64]) -> f64 {
        let nth = |from: &[f64], nth: &str| nth.parse::<usize>().ok().and_then(|nth| from.get(nth).copied()).unwrap_or(0.0);
        let (wide, high) = self.size;
        match word.as_bytes().first() {
            Some(b'#') => nth(own, &word[1..]),
            Some(b'@') => nth(all, &word[1..]),
            _ => match word { "width" => wide, "height" => high, "xcenter" => self.origin.0 + wide / 2.0, "ycenter" => self.origin.1 + high / 2.0, "hasstroke" | "hasfill" => 1.0, _ => word.parse().ok().filter(|n: &f64| n.is_finite()).unwrap_or(0.0) },
        }
    }
    fn words(&self) -> Vec<Word> {
        let (own, all) = self.numbers();
        let (mut words, bytes, mut at) = (Vec::new(), self.path.as_bytes(), 0);
        // Between two commas, and between a letter and a comma, there is a 0.
        let mut open = true;
        while at < bytes.len() {
            let from = at;
            match bytes[at] {
                b'@' | b'#' | b'-' | b'+' | b'.' | b'0'..=b'9' => {
                    at += 1;
                    while at < bytes.len() && (bytes[at].is_ascii_digit() || bytes[at] == b'.') { at += 1; }
                    words.push(Word::Number(self.of(&self.path[from..at], &own, &all)));
                    open = false;
                }
                b',' => { if open { words.push(Word::Number(0.0)); } open = true; at += 1; }
                b'a'..=b'z' | b'A'..=b'Z' => {
                    // A comma before a letter has a 0 behind it.
                    if open && matches!(words.last(), Some(Word::Number(_))) { words.push(Word::Number(0.0)); }
                    let rest = &bytes[at..];
                    match LETTERS.iter().chain(&MORE).find(|name| rest.starts_with(name.as_bytes())) { Some(name) => { words.push(Word::Letter(name)); at += name.len(); } None => at += 1 }
                    open = true;
                    // Unless there is no number at all.
                    if bytes[at..].first().is_none_or(|next| *next != b',') { open = false; }
                }
                _ => at += 1,
            }
        }
        if open && matches!(words.last(), Some(Word::Number(_))) { words.push(Word::Number(0.0)); }
        words
    }
    /// The parts of one that is so large.
    pub fn forms(&self, wide: f64, high: f64) -> Vec<Form> {
        let (words, (x, y)) = (self.words(), self.origin);
        let (across, down) = (wide / self.size.0, high / self.size.1);
        let at = |a: f64, b: f64| ((a - x) * across, (b - y) * down);
        let new = || Form { path: Path::default(), ground: Some(0), line: true };
        let (mut all, mut now, mut nth) = (Vec::new(), new(), 0);
        while nth < words.len() {
            let Word::Letter(name) = words[nth] else { nth += 1; continue };
            nth += 1;
            let from = nth;
            while matches!(words.get(nth), Some(Word::Number(_))) { nth += 1; }
            let numbers: Vec<f64> = words[from..nth].iter().map(|word| if let Word::Number(n) = word { *n } else { 0.0 }).collect();
            let path = &mut now.path;
            // What is said from where the path is.
            let beside = |path: &Path, a: f64, b: f64| (path.at.0 + a * across, path.at.1 + b * down);
            match name {
                "m" => if let [a, b, ..] = numbers[..] { let (a, b) = at(a, b); path.move_to(a, b); },
                "t" => if let [a, b, ..] = numbers[..] { let (a, b) = beside(path, a, b); path.move_to(a, b); },
                "l" => for two in numbers.chunks_exact(2) { let (a, b) = at(two[0], two[1]); path.line_to(a, b); },
                "r" => for two in numbers.chunks_exact(2) { let (a, b) = beside(path, two[0], two[1]); path.line_to(a, b); },
                "c" | "v" => for six in numbers.chunks_exact(6) {
                    let of = |two: &[f64]| if name == "c" { at(two[0], two[1]) } else { beside(path, two[0], two[1]) };
                    let (a, b, to) = (of(&six[..2]), of(&six[2..4]), of(&six[4..]));
                    path.curve_to([a.0, a.1, b.0, b.1, to.0, to.1]);
                },
                "x" => path.close(),
                "e" => { if !path.is_empty() { all.push(core::mem::replace(&mut now, new())); } else { now = new(); } }
                "nf" => now.ground = None,
                "ns" => now.line = false,
                // Around a middle, by its two radii, from one angle on by another; as the hand of a clock goes these are less than 0.
                "ae" | "al" => for six in numbers.chunks_exact(6) {
                    let (middle, wide, high) = (at(six[0], six[1]), six[2] * across, six[3] * down);
                    let (from, by) = (-round(six[4]), -round(six[5]));
                    let to = (middle.0 + wide * cos(from), middle.1 + high * sin(from));
                    if name == "al" { path.move_to(to.0, to.1); } else { path.line_to(to.0, to.1); }
                    path.arc([wide, high], from, by);
                },
                // In a box, from where the way to one point meets it to where that to another does.
                "at" | "ar" | "wa" | "wr" => for (nth, eight) in numbers.chunks_exact(8).enumerate() {
                    let ((left, top), (right, bottom)) = (at(eight[0], eight[1]), at(eight[2], eight[3]));
                    let (wide, high, middle) = ((right - left).abs() / 2.0, (bottom - top).abs() / 2.0, ((left + right) / 2.0, (top + bottom) / 2.0));
                    if wide <= 0.0 || high <= 0.0 { continue; }
                    let turn = |a: f64, b: f64| { let (a, b) = at(a, b); angle((a - middle.0) / wide, (b - middle.1) / high) };
                    let (from, to) = (turn(eight[4], eight[5]), turn(eight[6], eight[7]));
                    let clock = name.starts_with('w');
                    let mut by = to - from;
                    if clock && by <= 1e-9 { by += 2.0 * PI; }
                    if !clock && by >= -1e-9 { by -= 2.0 * PI; }
                    let start = (middle.0 + wide * cos(from), middle.1 + high * sin(from));
                    // Only the first of several begins anew.
                    if name.ends_with('r') && nth == 0 || path.is_empty() { path.move_to(start.0, start.1); } else { path.line_to(start.0, start.1); }
                    path.arc([wide, high], from, by);
                },
                // Quarters of an ellipse, level ways first and then upright ones, or the other way around.
                "qx" | "qy" => for (nth, two) in numbers.chunks_exact(2).enumerate() {
                    let ((x, y), (to_x, to_y)) = (path.at, at(two[0], two[1]));
                    const FAR: f64 = 0.552_284_75;
                    let (a, b) = if (name == "qx") == (nth % 2 == 0) { ((x + (to_x - x) * FAR, y), (to_x, to_y - (to_y - y) * FAR)) } else { ((x, y + (to_y - y) * FAR), (to_x - (to_x - x) * FAR, to_y)) };
                    path.curve_to([a.0, a.1, b.0, b.1, to_x, to_y]);
                },
                // Between two of these points the curve goes through their middle.
                "qb" => {
                    let points: Vec<(f64, f64)> = numbers.chunks_exact(2).map(|two| at(two[0], two[1])).collect();
                    for nth in 0..points.len().saturating_sub(1) {
                        let ((x, y), by, next) = (path.at, points[nth], points[nth + 1]);
                        let to = if nth + 2 == points.len() { next } else { ((by.0 + next.0) / 2.0, (by.1 + next.1) / 2.0) };
                        path.curve_to([x + (by.0 - x) * 2.0 / 3.0, y + (by.1 - y) * 2.0 / 3.0, to.0 + (by.0 - to.0) * 2.0 / 3.0, to.1 + (by.1 - to.1) * 2.0 / 3.0, to.0, to.1]);
                    }
                }
                _ => {}
            }
        }
        if !now.path.is_empty() { all.push(now); }
        all
    }
}
