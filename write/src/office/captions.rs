//! The numbers of captions in the files of office programs (258-APP-0372). A series is counted here only if each of its numbers
//! in the file is one that is counted so; else all of them stay the fields they are there.
use crate::doc::*;
use crate::series::{numbered, shown};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// A number of a series in a file's text; `told`: it is one that is counted here; `gone`: it was taken out; `shows`: where what it
/// shows stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nth { pub name: String, pub told: bool, pub gone: bool, pub shows: Range<usize> }

/// Names of series, in small letters.
pub type Series = BTreeSet<String>;

/// The series that are counted here: `body`: the numbers in the text, `others`: those in its notes, heads and feet.
pub fn taken<'a>(body: &[Nth], others: impl Iterator<Item = &'a Nth>) -> Series {
    let mut all: BTreeMap<String, Option<&str>> = BTreeMap::new();
    for nth in body { let name = all.entry(nth.name.to_lowercase()).or_insert(Some(&nth.name)); if !nth.told || *name != Some(&nth.name) { *name = None; } }
    for nth in others { all.insert(nth.name.to_lowercase(), None); }
    all.into_iter().filter_map(|(name, one)| one.map(|_| name)).collect()
}

/// The numbers of a series that the text of a document has, but for those that are gone.
fn numbers(document: &Document) -> impl Iterator<Item = (&str, u32)> {
    document.paragraphs.iter().filter(|p| numbered(&p.within)).flat_map(|p| p.rich.spans().map(|(range, look)| (p.rich.text[range].chars().count(), look))).filter_map(|(count, look)| match document.get(look.object) {
        Some(Thing::Nth { of, is }) if !document.gone(look.change) => Some(core::iter::repeat_n((of.as_str(), *is), count)),
        _ => None,
    }).flatten()
}
/// The series that a document has numbers of, those that are gone too.
pub fn had(document: &Document) -> Series { document.paragraphs.iter().flat_map(|p| &p.rich.runs).filter_map(|run| match document.get(run.look.object) { Some(Thing::Nth { of, .. }) => Some(of.to_lowercase()), _ => None }).collect() }
/// Takes away the series of which the document read has not each number there is in the text; true if there were some.
pub fn lacking(document: &Document, body: &[Nth], series: &mut Series) -> bool {
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    for nth in body.iter().filter(|nth| !nth.gone) { *counts.entry(nth.name.to_lowercase()).or_default() += 1; }
    for (name, _) in numbers(document) { *counts.entry(name.to_lowercase()).or_default() -= 1; }
    let before = series.len();
    series.retain(|name| counts.get(name).is_none_or(|count| *count == 0));
    series.len() != before
}

/// What each number of these series is to show.
pub fn right(all: Vec<Nth>, series: &Series) -> Vec<(Range<usize>, String)> {
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    all.into_iter().filter(|nth| nth.told && !nth.gone).filter_map(|nth| {
        let name = nth.name.to_lowercase();
        if !series.contains(&name) { return None; }
        let count = counts.entry(name).or_default();
        *count += 1;
        Some((nth.shows, shown(*count)))
    }).collect()
}

/// What is said of a file whose captions have other numbers than those that are counted: it was cut out of a longer one, or
/// nobody had them counted again.
pub const OTHERS: &str = "captions that have other numbers there, which are counted here";
/// How many of these numbers show something else in the file.
pub fn differing(text: &str, all: Vec<Nth>, series: &Series) -> usize {
    let words = |range: Range<usize>| text[range].split('<').enumerate().map(|(nth, part)| if nth == 0 { part } else { part.split_once('>').map_or("", |(_, words)| words) }).collect::<String>();
    right(all, series).into_iter().filter(|(range, number)| words(range.clone()) != *number).count()
}

/// Numbers that the file cannot have as such: in notes, heads and feet they are digits, and beside others of their series that
/// stay as they are they are fields too; gives how many are that. `names`: the series something kept has; `field`: one that shows this.
pub fn fit(document: &mut Document, names: &dyn Fn(&str) -> Series, field: &dyn Fn(&str, &str) -> String) -> usize {
    if !crate::series::any(document) { return 0; }
    crate::series::without(document);
    let mut kept = Series::new();
    for (paragraph, run) in document.paragraphs.iter().flat_map(|p| p.rich.runs.iter().map(move |run| (p, run))) {
        if let Some(Thing::Kept(one)) = document.get(run.look.object).filter(|_| numbered(&paragraph.within) && !document.gone(run.look.change)) { kept.append(&mut names(&one.file)); }
    }
    let (mut all, mut count): (BTreeMap<String, String>, usize) = Default::default();
    for nth in 0..document.paragraphs.len() {
        for at in 0..document.paragraphs[nth].rich.runs.len() {
            let object = document.paragraphs[nth].rich.runs[at].look.object;
            let Some(Thing::Nth { of, is }) = document.get(object) else { continue };
            let one = all.entry(of.to_lowercase()).or_insert_with(|| of.clone());
            let other = if kept.contains(&of.to_lowercase()) {
                count += 1;
                let words = shown(*is);
                Thing::Kept(Kept { what: "field".into(), file: field(one, &words), words, stands: Stands::Words, drawn: None })
            // The files take names in other letters for others.
            } else if one != of { Thing::Nth { of: one.clone(), is: *is } } else { continue };
            document.paragraphs[nth].rich.runs[at].look.object = document.thing(other);
            document.paragraphs[nth].origin = None;
        }
    }
    count
}
