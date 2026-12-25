//! The text of a page out of its letters (266-APP-0332). A page only says where each letter stands; words, lines, columns
//! and paragraphs are found by how far letters are from one another. No system calls: tested on the host by
//! tests/pdf_text_host.rs.
use super::draw::{Letter, ASIDE_TEXT, EVEN};
use super::names;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::voice::math::sqrt;

/// All below are of the size of the letters. How far a letter goes back over the one before it, as an accent does.
const OVER: f32 = 0.6;
/// A gap wider than this ends a part of a line: without a space in it, with one, and in letters that are all as wide.
const APART: f32 = 1.05;
const SPACED: f32 = 1.7;
const EVENLY: f32 = 14.0;
/// A gap that parts words, over what is usual between the letters of the line.
const WORD: f32 = 0.13;
/// How far the letters of one line may stand up or down from one another: those of a scanned page do.
const LEVEL: f32 = 0.33;
/// Letters of a line in the usual text of a column, and how narrow a column of single words is.
const WORDY: usize = 22;
const NARROW: f32 = 11.0;
/// Parts of columns that are ordered by where they are to one another; more of them go from top to bottom.
const BLOCKS: usize = 250;
/// What is compared with what is near to it, in all: a page of any number of letters is done with in a moment.
const LOOKS: usize = 30_000_000;

/// A paragraph as it was found on a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Para {
    pub text: String,
    /// Where each character is: left, top, right, bottom, in points from the page's left upper corner.
    pub boxes: Vec<[f32; 4]>,
    /// Characters from one to another that are bold, slanted or of a font of one width.
    pub looks: Vec<(usize, usize, u8)>,
    /// The size of its letters, in points.
    pub size: f32,
    /// More room than between lines is above it, and its first line is set in.
    pub gap: bool,
    pub indent: bool,
    /// A line of a program or a table, its spaces kept.
    pub fixed: bool,
    /// It is no part of the page's text, as the file says.
    pub aside: bool,
}

/// A letter on a line that goes to the right, whichever way it does on the page.
#[derive(Clone, Copy)]
struct Sign { c: char, from: f32, to: f32, base: f32, size: f32, looks: u8, /** A space is before it. */ blank: bool }

struct Run { signs: Vec<Sign>, /** A space is after it. */ blank: bool }
impl Run {
    fn from(&self) -> f32 { self.signs[0].from }
    fn to(&self) -> f32 { self.signs[self.signs.len() - 1].to }
    fn base(&self) -> f32 { self.signs[0].base }
    fn size(&self) -> f32 { self.signs[0].size }
}

/// A line, or a part of it that stands by itself; or a row of a table, with the edges of its cells and how many signs each has.
#[derive(Default)]
struct Part { signs: Vec<Sign>, from: f32, to: f32, base: f32, size: f32, cells: Vec<(f32, f32, usize)>, row: bool }
impl Part { fn is_even(&self) -> bool { self.signs.iter().all(|sign| sign.looks & EVEN != 0) } }

/// Parts one below another.
struct Block { parts: Vec<Part>, from: f32, to: f32, top: f32, bottom: f32 }
impl Block {
    // Lines as long as those of a text are.
    fn is_wordy(&self) -> bool { let mut long: Vec<usize> = self.parts.iter().map(|part| part.signs.len()).collect(); long.sort_unstable(); long[long.len() / 2] >= if long.len() > 1 { WORDY } else { 2 * WORDY } }
}

fn close(a: f32, b: f32, by: f32) -> bool { a.max(b) <= by * a.min(b) }

/// The paragraphs of a page in the order they are read.
pub fn paragraphs(letters: &[Letter]) -> Vec<Para> {
    // Texts that go other ways are texts of their own; those most letters belong to come first.
    let mut ways: Vec<((f32, f32), Vec<Sign>)> = Vec::new();
    let mut blank = false;
    for letter in letters {
        if letter.c.is_whitespace() { blank = true; continue; }
        let Some(way) = way(letter) else { continue };
        let of = |p: (f32, f32)| (p.0 * way.0 + p.1 * way.1, p.1 * way.0 - p.0 * way.1);
        let ((from, base), along, up) = (of(letter.at), of(letter.along).0, of(letter.up).1.abs());
        if !(from.is_finite() && base.is_finite() && along.is_finite() && up.is_finite()) || up < 0.01 { continue; }
        let sign = Sign { c: letter.c, from, to: from + along.max(0.0), base, size: up, looks: letter.looks, blank: core::mem::take(&mut blank) };
        match ways.iter_mut().find(|own| own.0.0 * way.0 + own.0.1 * way.1 > 0.996) { Some(own) => own.1.push(sign), None => if ways.len() < 32 { ways.push((way, alloc::vec![sign])); } }
    }
    ways.sort_by_key(|own| core::cmp::Reverse(own.1.len()));
    ways.into_iter().flat_map(|(way, signs)| told(ordered(blocks(rows(blocks(gutters(parts(runs(signs))))))), way)).collect()
}

// The way a letter goes, of the length of 1.
fn way(letter: &Letter) -> Option<(f32, f32)> {
    let long = |p: (f32, f32)| sqrt((p.0 * p.0 + p.1 * p.1) as f64) as f32;
    let high = long(letter.up);
    let wide = long(letter.along);
    let (x, y, by) = if wide > high * 0.01 { (letter.along.0, letter.along.1, wide) } else { (-letter.up.1, letter.up.0, high) };
    if !(by > 0.0 && by.is_finite()) { return None; }
    let (x, y) = (x / by, y / by);
    // What is nearly level is.
    Some(if x.abs() > 0.99 { (if x > 0.0 { 1.0 } else { -1.0 }, 0.0) } else if y.abs() > 0.99 { (0.0, if y > 0.0 { 1.0 } else { -1.0 }) } else { (x, y) })
}

// How wide a gap may be within a part of a line.
fn reach(sign: &Sign, size: f32, blank: bool) -> f32 { size * if sign.looks & EVEN != 0 { EVENLY } else if blank { SPACED } else { APART } }

// Letters that were drawn one after another and stand so.
fn runs(signs: Vec<Sign>) -> Vec<Run> {
    let mut all: Vec<Run> = Vec::new();
    for sign in signs {
        let Some(run) = all.last_mut() else { all.push(Run { signs: alloc::vec![sign], blank: false }); continue };
        let last = run.signs[run.signs.len() - 1];
        let (size, level) = (last.size.max(sign.size), (last.base - sign.base).abs());
        // Programs make letters bolder by drawing them twice.
        if last.c == sign.c && (last.from - sign.from).abs() < 0.15 * size && level < 0.15 * size { continue; }
        let gap = sign.from - last.to;
        // Only an accent goes back over a letter, or a letter over its accent.
        let back = sign.from > last.from - 0.05 * size || is_accent(last.c) || is_accent(sign.c);
        if level <= 0.12 * size && close(last.size, sign.size, 1.25) && back && gap > -OVER * size && gap < reach(&sign, size, sign.blank) { run.signs.push(sign); }
        else { run.blank = sign.blank; all.push(Run { signs: alloc::vec![sign], blank: false }); }
    }
    all
}

// How many of a page's pieces before and after each one are looked at.
fn near(count: usize) -> usize { (LOOKS / count.max(1)).max(100) }

// Whose part a run is, those before being gone through.
fn root(of: &mut [usize], mut nth: usize) -> usize { while of[nth] != nth { of[nth] = of[of[nth]]; nth = of[nth]; } nth }

// Runs side by side joined into parts of lines.
fn parts(mut runs: Vec<Run>) -> Vec<Part> {
    runs.sort_by(|a, b| a.base().total_cmp(&b.base()).then(a.from().total_cmp(&b.from())));
    let count = runs.len();
    let mut of: Vec<usize> = (0..count).collect();
    let largest = runs.iter().map(Run::size).fold(0.0, f32::max);
    let mut same = alloc::vec![false; count];
    for i in 0..count {
        for j in (i + 1..count).take(near(count)) {
            let (a, b) = (&runs[i], &runs[j]);
            let (level, size) = (b.base() - a.base(), a.size().max(b.size()));
            if level > LEVEL * largest { break; }
            if level > LEVEL * a.size().min(b.size()) || !close(a.size(), b.size(), 1.6) { continue; }
            let (left, right) = if a.from() <= b.from() { (a, b) } else { (b, a) };
            let gap = right.from() - left.to();
            // A text drawn twice, as for its shadow, is one.
            if (a.from() - b.from()).abs() < 0.2 * size && a.signs.len() == b.signs.len() && a.signs.iter().zip(&b.signs).all(|(a, b)| a.c == b.c) { same[j] = true; continue; }
            if gap > -OVER * size && gap < reach(&right.signs[0], size, left.blank || right.signs[0].blank) { let (a, b) = (root(&mut of, i), root(&mut of, j)); of[b] = a; }
        }
    }
    // What stands higher or lower in smaller letters goes with the nearest letters it touches.
    for i in 0..count {
        let small = &runs[i];
        let mut best: Option<(f32, usize)> = None;
        for j in (0..i).rev().take(near(count)).take_while(|&j| small.base() - runs[j].base() <= 0.8 * largest).chain((i + 1..count).take(near(count)).take_while(|&j| runs[j].base() - small.base() <= 0.8 * largest)) {
            let large = &runs[j];
            let (size, higher) = (large.size(), large.base() - small.base());
            if same[j] || !(1.12..2.2).contains(&(size / small.size())) || higher > 0.8 * size || higher < -0.4 * size { continue; }
            let gap = if small.from() >= large.from() { small.from() - large.to() } else { large.from() - small.to() };
            if gap < -0.4 * size || gap > 0.35 * size { continue; }
            let far = gap.abs() + 0.2 * higher.abs();
            if best.is_none_or(|best| far < best.0) { best = Some((far, j)); }
        }
        if let Some((_, j)) = best { let (a, b) = (root(&mut of, j), root(&mut of, i)); of[b] = a; }
    }
    let mut own: Vec<Vec<usize>> = (0..count).map(|_| Vec::new()).collect();
    for i in 0..count { if !same[i] { let at = root(&mut of, i); own[at].push(i); } }
    own.into_iter().filter(|own| !own.is_empty()).map(|mut own| {
        own.sort_by(|&a, &b| runs[a].from().total_cmp(&runs[b].from()));
        // The line stands where most of its letters do.
        let (mut most, mut base, mut size) = (0, 0.0, 0.0);
        for &nth in own.iter().take(near(count)).take(200) {
            let long: usize = own.iter().filter(|&&other| (runs[other].base() - runs[nth].base()).abs() < 0.05 * runs[nth].size() && close(runs[other].size(), runs[nth].size(), 1.05)).map(|&other| runs[other].signs.len()).sum();
            if long > most { (most, base, size) = (long, runs[nth].base(), runs[nth].size()); }
        }
        let (mut signs, mut blank): (Vec<Sign>, bool) = (Vec::new(), false);
        for nth in own { let run = &mut runs[nth]; run.signs[0].blank |= blank; blank = run.blank; signs.append(&mut run.signs); }
        let from = signs.iter().map(|sign| sign.from).fold(f32::MAX, f32::min);
        let to = signs.iter().map(|sign| sign.to).fold(f32::MIN, f32::max);
        let signs = spelled(signs);
        Part { cells: alloc::vec![(from, to, signs.len())], signs, from, to, base, size, row: false }
    }).collect()
}

// Parts lines at a gap that goes on through several of them: columns may stand as near to one another as words do.
fn gutters(mut parts: Vec<Part>) -> Vec<Part> {
    parts.sort_by(|a, b| a.base.total_cmp(&b.base).then(a.from.total_cmp(&b.from)));
    let gaps: Vec<Vec<(usize, f32, f32)>> = parts.iter().map(|part| (1..part.signs.len()).filter_map(|nth| {
        let (from, to) = (part.signs[nth - 1].to, part.signs[nth].from);
        (to - from > 0.9 * part.size).then_some((nth, from, to))
    }).collect()).collect();
    let mut cuts: Vec<Vec<usize>> = alloc::vec![Vec::new(); parts.len()];
    for i in 0..parts.len() {
        for &(nth, mut from, mut to) in gaps[i].iter().take(60) {
            if cuts[i].contains(&nth) { continue; }
            let mut found = alloc::vec![(i, nth)];
            let mut last = &parts[i];
            for j in (i + 1..parts.len()).take(near(parts.len()) / 60) {
                let part = &parts[j];
                if part.base - last.base > 2.5 * last.size { break; }
                if part.to <= from || part.from >= to { continue; }
                let Some(&(nth, a, b)) = gaps[j].iter().take(60).find(|gap| gap.2.min(to) - gap.1.max(from) > 0.8 * part.size) else { break };
                (from, to, last) = (from.max(a), to.min(b), part);
                found.push((j, nth));
            }
            if found.len() >= 4 { for (part, nth) in found { cuts[part].push(nth); } }
        }
    }
    parts.into_iter().zip(cuts).flat_map(|(mut part, mut cuts)| {
        cuts.sort_unstable();
        cuts.dedup();
        let mut out = Vec::new();
        for nth in cuts.into_iter().rev() {
            let mut signs = part.signs.split_off(nth);
            signs[0].blank = false;
            let (from, to) = (signs[0].from, part.to);
            part.to = part.signs[nth - 1].to;
            out.push(Part { cells: alloc::vec![(from, to, signs.len())], signs, from, to, ..part });
        }
        part.cells = alloc::vec![(part.from, part.to, part.signs.len())];
        out.push(part);
        out
    }).collect()
}

// Puts together what a font draws in two, and parts what it draws in one; and tells words from one another by the gaps.
fn spelled(signs: Vec<Sign>) -> Vec<Sign> {
    let mut out: Vec<Sign> = Vec::with_capacity(signs.len());
    for sign in signs {
        // An accent and its letter stand over one another.
        if let Some(last) = out.last_mut().filter(|last| !sign.blank && last.to.min(sign.to) - last.from.max(sign.from) > 0.4 * (last.to - last.from).min(sign.to - sign.from)) {
            if let Some(c) = accented(sign.c, last.c).or_else(|| accented(last.c, sign.c)) { (last.c, last.from, last.to) = (c, last.from.min(sign.from), last.to.max(sign.to)); continue; }
        }
        let both: &[char] = match sign.c { 'ﬀ' => &['f', 'f'], 'ﬁ' => &['f', 'i'], 'ﬂ' => &['f', 'l'], 'ﬃ' => &['f', 'f', 'i'], 'ﬄ' => &['f', 'f', 'l'], 'ﬅ' | 'ﬆ' => &['s', 't'], _ => { out.push(sign); continue; } };
        let wide = (sign.to - sign.from) / both.len() as f32;
        for (nth, &c) in both.iter().enumerate() { out.push(Sign { c, from: sign.from + wide * nth as f32, to: sign.from + wide * (nth + 1) as f32, blank: sign.blank && nth == 0, ..sign }); }
    }
    // Letters may all be set further apart.
    let gap = |two: &[Sign]| (two[1].from - two[0].to) / two[0].size.max(two[1].size);
    let mut gaps: Vec<f32> = out.windows(2).filter(|two| !two[1].blank).map(gap).collect();
    gaps.sort_by(f32::total_cmp);
    let usual = if gaps.len() < 3 { 0.0 } else { gaps[gaps.len() / 2].clamp(0.0, 0.6) };
    let wider = usual + WORD;
    for nth in 1..out.len() { if gap(&out[nth - 1..=nth]) > wider { out[nth].blank = true; } }
    if let Some(first) = out.first_mut() { first.blank = false; }
    if out.iter().any(|sign| goes_left(sign.c)) { logical(out) } else { out }
}

// Letters of Hebrew, Arabic and scripts near to them.
fn goes_left(c: char) -> bool { matches!(c, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}') }

// A line as it is read, out of its letters from left to right: words that go to the left are turned round, and the words
// and numbers in them that go to the right are not.
fn logical(signs: Vec<Sign>) -> Vec<Sign> {
    // A space is a sign of its own for now.
    let mut all: Vec<Sign> = Vec::with_capacity(2 * signs.len());
    for sign in signs { if let Some(last) = all.last().copied().filter(|_| sign.blank) { all.push(Sign { c: ' ', from: last.to, to: sign.from, blank: false, ..last }); } all.push(Sign { blank: false, ..sign }); }
    let (left, right) = all.iter().fold((0, 0), |sum, sign| if goes_left(sign.c) { (sum.0 + 1, sum.1) } else { (sum.0, sum.1 + sign.c.is_alphabetic() as usize) });
    let turn = |all: &mut [Sign], own: &dyn Fn(char) -> bool, other: &dyn Fn(char) -> bool| {
        let mut at = 0;
        while at < all.len() {
            if !own(all[at].c) { at += 1; continue; }
            // On to the last of its kind before one of the other kind.
            let end = at + all[at..].iter().take_while(|sign| !other(sign.c)).enumerate().filter(|one| own(one.1.c)).map(|one| one.0).last().unwrap_or(0) + 1;
            all[at..end].reverse();
            at = end;
        }
    };
    if left >= right { all.reverse(); } else { turn(&mut all, &goes_left, &|c| c.is_alphabetic() && !goes_left(c)); }
    // What goes to the right was turned with the rest: it is turned back.
    if left >= right { turn(&mut all, &|c| c.is_alphanumeric() && !goes_left(c), &goes_left); } else {
        let (mut at, mut within) = (0, false);
        while at < all.len() {
            let end = at + all[at..].iter().take_while(|sign| sign.c.is_numeric()).count();
            if end == at { if all[at].c.is_alphabetic() { within = goes_left(all[at].c); } at += 1; continue; }
            // Between two words that go to the left, or after the last of them.
            if within && all[end..].iter().take(60).find(|sign| sign.c.is_alphabetic()).is_some_and(|sign| goes_left(sign.c)) { all[at..end].reverse(); }
            at = end;
        }
    }
    let mut blank = false;
    all.into_iter().filter_map(|sign| if sign.c == ' ' { blank = true; None } else { Some(Sign { blank: core::mem::take(&mut blank), ..sign }) }).collect()
}

fn is_accent(c: char) -> bool { accent(c).is_some() }
fn accent(c: char) -> Option<&'static str> {
    Some(match c {
        '´' | '\u{2CA}' | '\u{301}' => "acute", '`' | '\u{2CB}' | '\u{300}' => "grave", 'ˆ' | '^' | '\u{302}' => "circumflex", '˜' | '~' | '\u{303}' => "tilde", '¨' | '\u{308}' => "dieresis", 'ˇ' | '\u{30C}' => "caron",
        '˘' | '\u{306}' => "breve", '˙' | '\u{307}' => "dotaccent", '˚' | '\u{30A}' => "ring", '¸' | '\u{327}' => "cedilla", '˝' | '\u{30B}' => "hungarumlaut", '˛' | '\u{328}' => "ogonek", '¯' | 'ˉ' | '\u{304}' => "macron",
        _ => return None,
    })
}
fn accented(over: char, letter: char) -> Option<char> {
    let name = accent(over)?;
    let letter = match letter { 'ı' => 'i', 'ȷ' => 'j', letter if letter.is_ascii_alphabetic() => letter, _ => return None };
    names::of_name(&format!("{letter}{name}"))
}

// How much of the narrower one is under or over the other.
fn shared(a: (f32, f32), b: (f32, f32)) -> f32 { (a.1.min(b.1) - a.0.max(b.0)) / (a.1 - a.0).min(b.1 - b.0).max(0.01) }

// Parts that stand side by side in the rows of a table joined: a text in columns has long lines in each.
fn rows(blocks: Vec<Block>) -> Vec<Part> {
    let mut wordy: Vec<bool> = blocks.iter().map(Block::is_wordy).collect();
    let long: Vec<usize> = blocks.iter().map(|block| block.parts.len()).collect();
    wordy.push(true);
    let mut all: Vec<(usize, Part)> = blocks.into_iter().enumerate().flat_map(|(nth, block)| block.parts.into_iter().map(move |part| (nth, part))).collect();
    all.sort_by(|a, b| a.1.base.total_cmp(&b.1.base).then(a.1.from.total_cmp(&b.1.from)));
    // The nearest to the right of each on its level.
    let mut beside: Vec<Option<usize>> = alloc::vec![None; all.len()];
    let mut count: alloc::collections::BTreeMap<(usize, usize), usize> = alloc::collections::BTreeMap::new();
    let largest = all.iter().map(|one| one.1.size).fold(0.0, f32::max);
    for i in 0..all.len() {
        let own = &all[i].1;
        let level = |other: &Part| (other.base - own.base).abs() < 0.3 * own.size.min(other.size) && close(own.size, other.size, 1.6);
        let near = (0..i).rev().take(near(all.len())).take_while(|&j| own.base - all[j].1.base < 0.3 * largest).chain((i + 1..all.len()).take(near(all.len())).take_while(|&j| all[j].1.base - own.base < 0.3 * largest));
        let next = near.filter(|&j| level(&all[j].1) && all[j].1.from >= own.to - 0.3 * own.size).min_by(|&a, &b| all[a].1.from.total_cmp(&all[b].1.from));
        beside[i] = next;
        if let Some(j) = next { *count.entry((all[i].0, all[j].0)).or_default() += 1; }
    }
    for i in 0..all.len() {
        let Some(j) = beside[i] else { continue };
        let (a, b) = (all[i].0, all[j].0);
        let shared = count.get(&(a, b)).copied().unwrap_or(0);
        // Of a text and what stands beside it only a list with something for most of its lines is one.
        let join = match (wordy[a], wordy[b]) { (true, true) => false, (false, false) => true, (first, _) => 10 * shared >= 6 * if first { long[a] } else { long[b] } };
        if !join { beside[i] = None; }
    }
    let mut first = alloc::vec![true; all.len()];
    for j in beside.iter().flatten() { first[*j] = false; }
    let mut parts: Vec<Option<Part>> = all.into_iter().map(|one| Some(one.1)).collect();
    let mut out: Vec<Part> = Vec::new();
    for i in 0..parts.len() {
        if !first[i] { continue; }
        let Some(mut own) = parts[i].take() else { continue };
        let mut next = beside[i];
        while let Some(nth) = next {
            let Some(mut part) = parts[nth].take() else { break };
            part.signs[0].blank = true;
            own.signs.append(&mut part.signs);
            own.cells.append(&mut part.cells);
            own.to = own.to.max(part.to);
            next = beside[nth];
        }
        out.push(own);
    }
    // What two parts were joined to is a row if another near it has a cell that begins or ends where one of its own does.
    let same = |a: &Part, b: &Part| a.cells[1..].iter().take(60).any(|a_| b.cells[1..].iter().take(60).any(|b_| (a_.0 - b_.0).abs() < 0.6 * a.size || (a_.1 - b_.1).abs() < 0.6 * a.size));
    for i in 0..out.len() {
        let (before, after) = (out[..i].iter().rev().take(8), out[i + 1..].iter().take(8));
        let row = out[i].cells.len() > 1 && before.chain(after).any(|other| other.cells.len() > 1 && (other.base - out[i].base).abs() < 4.0 * out[i].size && same(&out[i], other));
        out[i].row = row;
    }
    out
}

// Parts of lines one below another joined into blocks.
fn blocks(mut parts: Vec<Part>) -> Vec<Block> {
    parts.sort_by(|a, b| a.base.total_cmp(&b.base).then(a.from.total_cmp(&b.from)));
    let count = parts.len();
    // The nearest below each, if it is one alone that is the only one above that one too.
    let (mut below, mut above): (Vec<Option<usize>>, Vec<usize>) = (alloc::vec![None; count], alloc::vec![0; count]);
    for i in 0..count {
        let own = &parts[i];
        let mut nearest: Option<f32> = None;
        let mut found = 0;
        for j in (i + 1..count).take(near(count)) {
            let other = &parts[j];
            let far = other.base - own.base;
            if far < 0.5 * own.size.min(other.size) || shared((own.from, own.to), (other.from, other.to)) < 0.02 { continue; }
            if nearest.is_some_and(|nearest| far > nearest + 0.5 * own.size.min(other.size)) || far > 12.0 * own.size { break; }
            nearest = Some(nearest.unwrap_or(far));
            above[j] += 1;
            found += 1;
            below[i] = (found == 1 && far <= 2.2 * own.size.max(other.size) && close(own.size, other.size, 1.18) && own.is_even() == other.is_even() && own.row == other.row).then_some(j);
        }
    }
    let mut follows = alloc::vec![false; count];
    for i in 0..count { if let Some(j) = below[i] { if above[j] == 1 { follows[j] = true; } else { below[i] = None; } } }
    let mut parts: Vec<Option<Part>> = parts.into_iter().map(Some).collect();
    let mut all = Vec::new();
    for i in 0..count {
        if follows[i] { continue; }
        let (mut own, mut next) = (Vec::new(), Some(i));
        while let Some(nth) = next { own.extend(parts[nth].take()); next = below[nth]; }
        let edge = |of: fn(&Part) -> f32, best: fn(f32, f32) -> f32| own.iter().map(of).reduce(best).unwrap_or(0.0);
        let (from, to) = (edge(|part| part.from, f32::min), edge(|part| part.to, f32::max));
        let (top, bottom) = (own[0].base - 0.75 * own[0].size, own[own.len() - 1].base + 0.2 * own[own.len() - 1].size);
        all.push(Block { parts: own, from, to, top, bottom });
    }
    all
}

// T. M. Breuel, "High Performance Document Layout Analysis", 2003: what is above goes first where it shares some width;
// what is to the left goes first where nothing between them is as wide as to be over both.
fn ordered(mut all: Vec<Block>) -> Vec<Block> {
    all.sort_by(|a, b| a.top.total_cmp(&b.top).then(a.from.total_cmp(&b.from)));
    let count = all.len();
    if count > BLOCKS || count < 2 { return all; }
    let wide = |a: usize, b: usize| shared((all[a].from, all[a].to), (all[b].from, all[b].to)) > 0.05;
    let first = |a: usize, b: usize| {
        if wide(a, b) { return all[a].top < all[b].top || all[a].top == all[b].top && a < b; }
        if all[a].from > all[b].from { return false; }
        let (upper, lower) = if all[a].bottom <= all[b].top { (a, b) } else if all[b].bottom <= all[a].top { (b, a) } else { return true };
        !(0..count).any(|c| c != a && c != b && all[c].top >= all[upper].bottom - 1.0 && all[c].bottom <= all[lower].top + 1.0 && wide(c, a) && wide(c, b))
    };
    let mut before: Vec<Vec<bool>> = (0..count).map(|b| (0..count).map(|a| a != b && first(a, b)).collect()).collect();
    let mut left: Vec<usize> = (0..count).collect();
    let mut order = Vec::with_capacity(count);
    while !left.is_empty() {
        // Where each waits for another the highest goes.
        let at = left.iter().position(|&b| !left.iter().any(|&a| before[b][a])).unwrap_or(0);
        let nth = left.remove(at);
        order.push(nth);
        before[nth].clear();
    }
    let mut all: Vec<Option<Block>> = all.into_iter().map(Some).collect();
    order.into_iter().filter_map(|nth| all[nth].take()).collect()
}

// Whether a line begins as those of a list do: `•`, `1.`, `2.3`, `(4)`, `b)`.
fn is_item(part: &Part) -> bool {
    let end = part.signs.iter().skip(1).position(|sign| sign.blank).map_or(part.signs.len(), |at| at + 1);
    let mut word = part.signs[..end.min(8)].iter().map(|sign| sign.c);
    let Some(first) = word.next() else { return false };
    if BULLETS.contains(&first) { return true; }
    let last = word.clone().last().unwrap_or(first);
    let numbers = first.is_ascii_digit() || first == '(' || end == 2 && first.is_alphabetic();
    end < 8 && numbers && (matches!(last, '.' | ')') || first.is_ascii_digit() && last.is_ascii_digit() && word.any(|c| c == '.'))
}

const BULLETS: &[char] = &['•', '‣', '◦', '▪', '■', '□', '●', '○', '►', '✓', '✔', '\u{F0B7}', '\u{F0A7}'];

/// What a paragraph is made of, line by line.
struct Making { para: Para, count: usize, way: (f32, f32), aside: usize, /** Of a table's row: the first sign of each cell, and the column of letters it stands in. */ cells: Vec<(usize, usize)> }

impl Making {
    fn put(&mut self, c: char, from: f32, to: f32, base: f32, size: f32, looks: u8) {
        let (x, y) = self.way;
        let at = |along: f32, down: f32| (along * x - down * y, along * y + down * x);
        let (a, b) = (at(from, base - 0.8 * size), at(to, base + 0.22 * size));
        self.para.text.push(c);
        self.para.boxes.push([a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]);
        let shown = looks & !ASIDE_TEXT;
        self.aside += (looks & ASIDE_TEXT != 0) as usize;
        if shown != 0 { match self.para.looks.last_mut().filter(|last| last.1 == self.count && last.2 == shown) { Some(last) => last.1 += 1, None => self.para.looks.push((self.count, self.count + 1, shown)) } }
        self.count += 1;
    }

    fn line(&mut self, part: &Part) {
        // A word parted at the end of a line is joined, and other lines by a space.
        let mut ends = self.para.text.chars().rev();
        if let (Some(last), before, Some(next)) = (ends.next(), ends.next(), part.signs.first()) {
            let hyphen = matches!(last, '-' | '\u{2010}' | '\u{AD}') && before.is_some_and(char::is_alphanumeric);
            if hyphen && next.c.is_lowercase() { self.para.text.pop(); self.para.text.push('\u{AD}'); }
            else if !hyphen && !(is_sign(last) && is_sign(next.c)) { let end = self.para.boxes[self.count - 1]; self.para.text.push(' '); self.para.boxes.push(end); self.count += 1; }
        }
        self.signs(part);
    }

    fn signs(&mut self, part: &Part) {
        let mut last: Option<&Sign> = None;
        for (nth, sign) in part.signs.iter().enumerate() {
            if let Some(last) = last.filter(|_| sign.blank) {
                // In a program each space counts.
                let wide = (last.to - last.from).max(0.1);
                let cell = self.cells.iter().find(|cell| cell.0 == nth).map(|cell| cell.1.saturating_sub(self.count).max(2));
                let count = if let Some(count) = cell { count } else if !self.cells.is_empty() { 1 } else if self.para.fixed { ((sign.from - last.to) / wide + 0.5) as usize } else { 1 };
                let (looks, step) = (last.looks & sign.looks, (sign.from - last.to) / count.max(1) as f32);
                for nth in 0..count.max(1) { self.put(' ', last.to + step * nth as f32, last.to + step * (nth + 1) as f32, part.base, part.size, looks); }
            }
            self.put(sign.c, sign.from, sign.to, sign.base, sign.size, sign.looks);
            last = Some(sign);
        }
    }

    fn done(mut self) -> Para { self.para.aside = 2 * self.aside > self.count; self.para }
}

// Whether words of a script go without spaces.
fn is_sign(c: char) -> bool { matches!(c, '\u{2E80}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FF60}' | '\u{20000}'..='\u{3FFFF}') }

// The column of letters each cell of a table's rows begins in: as near to one another as the longest let them be, those that
// begin one under another in one, and those a little further on a little further.
fn columns(rows: &[&Part]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = rows.iter().map(|part| alloc::vec![0; part.cells.len()]).collect();
    let long: Vec<Vec<usize>> = rows.iter().map(|part| {
        let mut from = 0;
        part.cells.iter().map(|cell| { let own = &part.signs[from..from + cell.2]; from += cell.2; own.len() + own.iter().skip(1).filter(|sign| sign.blank).count() }).collect()
    }).collect();
    let mut all: Vec<(f32, usize, usize)> = rows.iter().enumerate().flat_map(|(row, part)| part.cells.iter().enumerate().map(move |(cell, edges)| (edges.0, row, cell))).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (size, mut at, mut from) = (rows.first().map_or(1.0, |part| part.size), 0.0f32, 0);
    while from < all.len() {
        let to = from + all[from..].iter().take_while(|one| one.0 - all[from].0 < 0.3 * size).count().max(1);
        if from > 0 { at += ((all[from].0 - all[from - 1].0) / (0.5 * size)).clamp(0.0, 2.0); }
        for &(_, row, cell) in &all[from..to] { if cell > 0 { at = at.max((out[row][cell - 1] + long[row][cell - 1] + 2) as f32); } }
        for &(_, row, cell) in &all[from..to] { out[row][cell] = (at + 0.5) as usize; }
        from = to;
    }
    out
}

// The paragraphs of blocks.
fn told(blocks: Vec<Block>, way: (f32, f32)) -> Vec<Para> {
    let mut all: Vec<Para> = Vec::new();
    let mut passed = 0;
    for (nth, block) in blocks.iter().enumerate() {
        if nth < passed { continue; }
        let begin = |part: &Part, gap: bool, indent: bool, fixed: bool| Making { para: Para { size: part.size, gap, indent, fixed, ..Para::default() }, count: 0, way, aside: 0, cells: Vec::new() };
        // The usual step from line to line, and the edges.
        let mut steps: Vec<f32> = block.parts.windows(2).map(|two| two[1].base - two[0].base).collect();
        steps.sort_by(f32::total_cmp);
        let step = steps.get(steps.len() / 2).copied().unwrap_or(0.0);
        if block.parts[0].row {
            // Rows far from one another are blocks of their own, and one table still.
            let (mut rows, mut last): (Vec<&Part>, f32) = (Vec::new(), block.top);
            for next in &blocks[nth..] {
                if !next.parts[0].row || !(-0.1..4.0 * next.parts[0].size).contains(&(next.top - last)) { break; }
                rows.extend(&next.parts);
                (last, passed) = (next.bottom, passed.max(nth) + 1);
            }
            steps = rows.windows(2).map(|two| two[1].base - two[0].base).collect();
            steps.sort_by(f32::total_cmp);
            let step = steps.get(steps.len() / 2).copied().unwrap_or(0.0);
            let from = rows.iter().map(|part| part.from).fold(f32::MAX, f32::min);
            for (nth, (part, at)) in rows.iter().zip(columns(&rows)).enumerate() {
                let mut own = begin(part, nth == 0 || part.base - rows[nth - 1].base > 1.7 * step, false, true);
                let wide = (part.from - from) / at[0].max(1) as f32;
                for one in 0..at[0] { own.put(' ', from + wide * one as f32, from + wide * (one + 1) as f32, part.base, part.size, 0); }
                own.cells = part.cells.iter().scan(0, |all, cell| Some(core::mem::replace(all, *all + cell.2))).zip(at).collect();
                own.signs(part);
                all.push(own.done());
            }
            continue;
        }
        if block.parts.iter().all(Part::is_even) {
            for (nth, part) in block.parts.iter().enumerate() {
                let mut own = begin(part, nth == 0 || part.base - block.parts[nth - 1].base > 1.5 * step, false, true);
                let wide = part.signs.first().map_or(1.0, |sign| (sign.to - sign.from).max(0.1));
                for at in 0..((part.from - block.from) / wide + 0.5) as usize { own.put(' ', block.from + wide * at as f32, block.from + wide * (at + 1) as f32, part.base, part.size, EVEN); }
                own.signs(part);
                all.push(own.done());
            }
            continue;
        }
        // Whether most lines are set in, and only the first of a paragraph is not.
        let set_in = |part: &Part| part.from > block.from + 0.8 * part.size;
        let hangs = 2 * block.parts.iter().filter(|part| set_in(part)).count() > block.parts.len();
        // In a column of a few words most lines are ends.
        let narrow = block.to - block.from < NARROW * block.parts[0].size;
        let (mut own, mut item): (Option<Making>, bool) = (None, false);
        for (nth, part) in block.parts.iter().enumerate() {
            // Where lines near this one that begin as it does end: a citation is narrower than what is around it.
            let edge = block.parts[nth.saturating_sub(4)..(nth + 4).min(block.parts.len())].iter().filter(|other| (other.from - part.from).abs() < 2.5 * part.size).map(|other| other.to).fold(0.0, f32::max);
            let last = nth.checked_sub(1).map(|nth| &block.parts[nth]);
            let apart = last.is_some_and(|last| part.base - last.base > 1.3 * step.max(last.size));
            let new = last.is_none_or(|last| {
                let word = part.signs.iter().enumerate().find(|(nth, sign)| *nth > 0 && sign.blank).map_or(part.to, |(nth, _)| part.signs[nth - 1].to) - part.from;
                let goes_on = part.signs.first().is_some_and(|sign| sign.c.is_lowercase()) || last.signs.last().is_some_and(|sign| matches!(sign.c, ',' | '-' | '\u{AD}' | '\u{2010}'));
                let fits = narrow && !goes_on || last.to + word + 0.5 * part.size < edge;
                apart || !close(last.size, part.size, 1.08) || item && is_item(part)
                    || if hangs { !set_in(part) } else { part.from > last.from + 0.8 * part.size && set_in(part) } || fits
            });
            if new { item = is_item(part); all.extend(own.take().map(Making::done)); own = Some(begin(part, apart || nth == 0, !hangs && set_in(part), false)); }
            if let Some(own) = &mut own { if new { own.signs(part); } else { own.line(part); } }
        }
        all.extend(own.map(Making::done));
    }
    all
}
