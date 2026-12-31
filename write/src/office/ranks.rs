//! The numbers of headings in office files (000-APP-0376): the rules made of what a file says are the document's as far as the
//! headings get the numbers by them that they have in the file. What cannot be said by a rule stays in the file and is not shown.
use crate::doc::Document;
use crate::headings::{numbers, plain, ranked, replaced, Rules, LEVELS};
use crate::office::Written;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

/// The headings that a file counts by the rules of their levels, by their paragraphs, with their numbers there if those are known.
pub type Counted = BTreeMap<usize, Option<String>>;

/// What is said if a file does not number its headings as the document does.
pub const UNCOUNTED: &str = "how headings are numbered";
/// A file is written with the lists it has, and once more with new ones if those count the headings otherwise.
pub fn twice(anew: bool, write: impl Fn(bool) -> Result<Written, &'static str>) -> Result<Written, &'static str> {
    let first = write(anew)?;
    let unlike = |written: &Written| written.left.iter().any(|(what, _)| what == UNCOUNTED);
    if anew || !unlike(&first) { return Ok(first); }
    write(true).map(|second| if second.lost.is_some() && first.lost.is_none() || unlike(&second) { first } else { second })
}

/// A level is left out, and those that name it with it.
pub fn without(rules: &mut Rules, level: usize) {
    rules[level] = None;
    for deeper in level + 1..LEVELS { let mut names = false; if let Some(rule) = &rules[deeper] { replaced(rule.text.text(), |named| { names |= named == level; None }); } if names { without(rules, deeper); } }
}

/// The document gets these rules; its other headings have no number.
pub fn settle(document: &mut Document, mut rules: Rules, file: &Counted) {
    let levels: Vec<(usize, usize)> = document.paragraphs.iter().enumerate().filter_map(|(at, p)| Some((at, ranked(p)?))).collect();
    for _ in 0..=LEVELS {
        rules = plain(&rules);
        document.styles.numbers = rules;
        for &(at, level) in &levels { document.paragraphs[at].own.number = (rules[level].is_some() && !file.contains_key(&at)).then_some(false); }
        if rules.iter().all(Option::is_none) { return; }
        let (ours, mut wrong) = (numbers(document), [false; LEVELS]);
        for &(at, level) in &levels {
            let Some(Some(theirs)) = file.get(&at).filter(|_| rules[level].is_some()) else { continue };
            if ours.get(&at).map_or("", |ours| ours.trim()) != theirs.trim() { wrong[level] = true; }
        }
        if wrong == [false; LEVELS] { return; }
        for level in (0..LEVELS).filter(|&level| wrong[level]) { without(&mut rules, level); }
    }
}
