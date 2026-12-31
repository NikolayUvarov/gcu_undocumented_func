//! References in the text (000-APP-0377): words that say the number, the words or the page of a heading or a caption elsewhere. The
//! paragraph that one leads to has a name, which nobody sees. What they say is made anew after each step, as the numbers of
//! captions are, so none is ever old. No system calls: tested on the host by tests/write_refers.rs.
use crate::doc::*;
use crate::editing::{fixed, Done, Editor};
use crate::{headings, series};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// What one says of a heading and of a caption, for people, and its word in a file.
pub const WAYS: [(By, &str, &str, &str); 5] = [
    (By::Number, "Its number", "Its word and number", "number"), (By::Digits, "", "Its number alone", "digits"), (By::Words, "Its words", "All its words", "words"),
    (By::Rest, "", "The words after the number", "rest"), (By::Page, "The page it is on", "The page it is on", "page"),
];
/// What one says that leads nowhere, or to something that has not what it is to say.
pub const LOST: &str = "??";
/// What stands for a page where there are none.
pub const PAGE: &str = "[page]";

/// The longest name, in characters.
pub const LONGEST: usize = 64;
fn stands(c: char) -> bool { c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':') }
/// Whether a word can be a name.
pub fn sound(name: &str) -> bool { name.starts_with(|c: char| c.is_alphanumeric() || c == '_') && name.chars().count() <= LONGEST && name.chars().all(stands) }
/// The name that comes next to this one, if it can be none itself.
pub fn named(name: &str) -> String {
    let name: String = name.chars().map(|c| if stands(c) { c } else { '_' }).take(LONGEST).collect();
    if sound(&name) { name } else { format!("_{}", name.chars().take(LONGEST - 1).collect::<String>()) }
}
/// A name that no paragraph has.
pub fn fresh(document: &Document) -> String {
    let taken: BTreeSet<&str> = document.paragraphs.iter().map(|p| p.name.as_str()).collect();
    (1..).map(|nth: u32| format!("ref-{nth}")).find(|name| !taken.contains(name.as_str())).unwrap_or_default()
}

/// The names of paragraphs put into a document are others than those that it has: one that a reference among them leads to gets a new
/// one, and gives both; the others lose theirs.
pub fn parted_names(document: &Document, clip: &Document, paragraphs: &mut [Paragraph]) -> BTreeMap<String, String> {
    let (mut others, mut met) = (BTreeMap::new(), BTreeSet::new());
    if paragraphs.iter().all(|p| p.name.is_empty()) { return others; }
    let (here, wanted) = (places(document), wanted(clip));
    let brought: BTreeSet<String> = paragraphs.iter().map(|p| p.name.text()).collect();
    let mut nth = 0u32;
    for paragraph in paragraphs.iter_mut().filter(|p| !p.name.is_empty()) {
        if !met.insert(paragraph.name.text()) { paragraph.name.clear(); continue; }
        if !here.contains_key(paragraph.name.as_str()) { continue; }
        if !wanted.contains(paragraph.name.as_str()) { paragraph.name.clear(); continue; }
        let new = loop { nth += 1; let name = format!("ref-{nth}"); if !here.contains_key(name.as_str()) && !brought.contains(&name) { break name; } };
        others.insert(core::mem::replace(&mut paragraph.name, new.clone().into()).text(), new);
    }
    others
}

/// Whether a document has any.
pub fn any(document: &Document) -> bool { document.things.iter().any(|thing| matches!(thing, Thing::Refer { .. })) }
/// The paragraphs that have a name; of several with the same one the first is meant.
pub fn places(document: &Document) -> BTreeMap<&str, usize> {
    let mut all = BTreeMap::new();
    for (nth, paragraph) in document.paragraphs.iter().enumerate().filter(|(_, p)| !p.name.is_empty()) { all.entry(paragraph.name.as_str()).or_insert(nth); }
    all
}
/// Where the one of this thing leads.
pub fn place(document: &Document, id: Id) -> Option<usize> { let Some(Thing::Refer { to, .. }) = document.get(id) else { return None }; document.paragraphs.iter().position(|p| *p.name == *to && !to.is_empty()) }

/// The words of a part of a paragraph on one line, with the numbers and what fields of a file say in them, but neither notes nor pictures nor what was taken out;
/// `all`: also what references say that have words of others themselves.
pub fn said(document: &Document, paragraph: &Paragraph, part: Range<usize>, all: bool) -> String {
    let mut out = String::new();
    for (range, look) in paragraph.rich.spans().filter(|(_, look)| !document.gone(look.change)) {
        let range = range.start.max(part.start)..range.end.min(part.end);
        if range.is_empty() { continue; }
        let words = match document.get(look.object) {
            None => &paragraph.rich.text[range],
            Some(Thing::Kept(kept)) if kept.stands == Stands::Words => &kept.words,
            Some(Thing::Nth { is, .. }) => { out.push_str(&series::shown(*is)); continue; }
            Some(Thing::Refer { by: By::Number | By::Digits, is, .. }) => { out.push_str(is); continue; }
            Some(Thing::Refer { by: By::Words | By::Rest, is, .. }) if all => { out.push_str(is); continue; }
            Some(_) => continue,
        };
        for c in words.chars().map(|c| if c == SOFT || c == HARD || c.is_control() { ' ' } else { c }) { if c != ' ' || !out.ends_with(' ') { out.push(c); } }
    }
    out.trim().into()
}

/// Where the number of a caption stands in its paragraph.
pub fn number(document: &Document, paragraph: &Paragraph) -> Option<Range<usize>> {
    let (range, _) = paragraph.rich.spans().find(|(_, look)| matches!(document.get(look.object), Some(Thing::Nth { .. })) && !document.gone(look.change))?;
    Some(range.start..range.start + OBJECT.len_utf8())
}
/// The number of a heading in a text: without the point at its end, as other programs have it.
pub fn bare(number: &str) -> &str { let number = number.trim(); number.strip_suffix('.').unwrap_or(number) }
/// Without what parts the words of a caption from its number.
pub fn parted(words: &str) -> &str { words.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ':' | ',' | ';' | ')' | '-' | '–' | '—')) }

/// What a reference says of a paragraph; none if that has no such thing. `heads`: the numbers of the headings.
pub fn told(document: &Document, nth: usize, by: By, heads: &BTreeMap<usize, String>) -> Option<String> {
    let paragraph = document.paragraphs.get(nth).filter(|p| !p.raw())?;
    let whole = || 0..paragraph.rich.text.len();
    let words = match by {
        // A head or a foot is on many pages.
        By::Page => return crate::ends::of(paragraph).is_none().then(String::new),
        By::Words => said(document, paragraph, whole(), false),
        _ if matches!(paragraph.kind, Kind::Heading(_)) => { if by != By::Number { return None; } bare(heads.get(&nth)?).into() }
        _ => {
            let number = number(document, paragraph)?;
            match by { By::Number => said(document, paragraph, 0..number.end, false), By::Digits => said(document, paragraph, number, false), _ => parted(&said(document, paragraph, number.end..whole().end, false)).into() }
        }
    };
    Some(words).filter(|words| !words.is_empty())
}

/// What each of them says is made what it is now; gives the paragraphs from the first to the last that this changed.
fn renewed(document: &mut Document) -> Option<Range<usize>> {
    if !any(document) { return None; }
    let used: BTreeSet<Id> = document.paragraphs.iter().flat_map(|p| &p.rich.runs).map(|run| run.look.object).filter(|id| matches!(document.get(*id), Some(Thing::Refer { .. }))).collect();
    let counted = used.iter().any(|id| matches!(document.get(*id), Some(Thing::Refer { by: By::Number, .. })));
    let heads = if counted { headings::numbers(document) } else { BTreeMap::new() };
    let mut others = BTreeSet::new();
    // Those that say a number come first, as the words of a heading may have some.
    for wordy in [false, true] {
        let places = places(document);
        let now: Vec<(Id, String)> = used.iter().filter_map(|&id| {
            let Some(Thing::Refer { to, by, is }) = document.get(id).filter(|thing| matches!(thing, Thing::Refer { by: By::Words | By::Rest, .. }) == wordy) else { return None };
            let now = places.get(to.as_str()).and_then(|&nth| told(document, nth, *by, &heads)).unwrap_or_else(|| LOST.into());
            (now != *is).then_some((id, now))
        }).collect();
        for (id, now) in now { if let Some(Thing::Refer { is, .. }) = document.things.get_mut(id as usize - 1) { *is = now; others.insert(id); } }
    }
    if others.is_empty() { return None; }
    let has = |p: &Paragraph| p.rich.runs.iter().any(|run| others.contains(&run.look.object));
    Some(document.paragraphs.iter().position(has)?..document.paragraphs.iter().rposition(has)? + 1)
}
/// The numbers of captions and the references are made what they are now; gives the paragraphs that this changed.
pub fn followed(document: &mut Document) -> Option<Range<usize>> {
    match (series::renumbered(document), renewed(document)) { (Some(a), Some(b)) => Some(a.start.min(b.start)..a.end.max(b.end)), (a, b) => a.or(b) }
}

/// What one of a text can lead to: a heading, or a caption with a number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target { pub paragraph: usize, /** The level of a heading. */ pub level: Option<u8>, pub line: String }
pub fn targets(document: &Document) -> Vec<Target> {
    let heads = headings::numbers(document);
    document.paragraphs.iter().enumerate().filter(|(_, p)| series::numbered(&p.within)).filter_map(|(paragraph, p)| {
        let words = said(document, p, 0..p.rich.text.len(), true);
        let (level, line) = match p.kind {
            Kind::Heading(_) if !series::counted(&p.within) => return None,
            Kind::Heading(level) => (Some(level.clamp(1, 6)), headings::before(heads.get(&paragraph).map_or("", String::as_str), &words)),
            _ if !p.raw() && number(document, p).is_some() => (None, words),
            _ => return None,
        };
        (!line.is_empty()).then_some(Target { paragraph, level, line })
    }).collect()
}
/// What can be said of a paragraph, each with a name and what that is now.
pub fn ways(document: &Document, nth: usize) -> Vec<(By, String)> {
    let heads = headings::numbers(document);
    let heading = document.paragraphs.get(nth).is_some_and(|p| matches!(p.kind, Kind::Heading(_)));
    WAYS.iter().filter_map(|(by, head, caption, _)| {
        let (name, now) = (if heading { head } else { caption }, told(document, nth, *by, &heads)?);
        let mut short: String = now.chars().take(40).collect();
        if short.len() < now.len() { short.push('…'); }
        Some((*by, if short.is_empty() { String::from(*name) } else { format!("{name}: {short}") }))
    }).collect()
}
/// What a page or a screen shows of one: a page that is not known is a sign.
pub fn shown(by: By, is: &str) -> &str { if by == By::Page && is.is_empty() { PAGE } else { is } }

/// The names that references of a document lead to: all, or those whose pages are said.
fn led(document: &Document, all: bool) -> BTreeSet<&str> {
    document.paragraphs.iter().flat_map(|p| &p.rich.runs).filter_map(|run| match document.get(run.look.object) { Some(Thing::Refer { to, by, .. }) if all || *by == By::Page => Some(to.as_str()), _ => None }).collect()
}
pub fn wanted(document: &Document) -> BTreeSet<&str> { if any(document) { led(document, true) } else { BTreeSet::new() } }
pub fn paged(document: &Document) -> BTreeSet<&str> { led(document, false) }

impl Editor {
    /// The reference at the cursor, or before it.
    pub fn reference(&self) -> Option<Id> {
        let at = self.selection().map_or(self.cursor(), |(from, _)| from).at;
        let rich = &self.here().rich;
        [Some(at), at.checked_sub(OBJECT.len_utf8())].into_iter().flatten().filter(|&at| rich.text.get(at..).is_some_and(|text| text.starts_with(OBJECT))).map(|at| rich.look(at).object).find(|&id| matches!(self.document.get(id), Some(Thing::Refer { .. })))
    }
    /// A reference to a paragraph in the place of what is selected; one at the cursor becomes another. What it leads to gets a name, if it has none.
    pub fn refer(&mut self, paragraph: usize, by: By) -> Done {
        if self.here().raw() || fixed(self.here()) || self.here().kind == Kind::Rule { return Err("A reference stands among words"); }
        let Some(target) = self.document.paragraphs.get(paragraph).filter(|p| !p.raw()) else { return Err("There is nothing it could lead to") };
        if self.selection().is_some_and(|(from, to)| from.paragraph < paragraph && paragraph <= to.paragraph) { return Err("What it leads to is selected, and would go"); }
        // Of those with one name the first is meant.
        let named = !target.name.is_empty() && self.document.paragraphs[..paragraph].iter().all(|p| p.name != target.name);
        let old = self.reference().filter(|_| self.selection().is_none());
        self.step(|editor| {
            if !named { let name = fresh(&editor.document); let named = Paragraph { name: name.into(), ..editor.document.paragraphs[paragraph].clone() }; editor.lay(paragraph..paragraph + 1, alloc::vec![named]); }
            let to = editor.document.paragraphs[paragraph].name.text();
            let object = editor.document.thing(Thing::Refer { to, by, is: String::new() });
            if let Some(old) = old {
                let nth = editor.cursor().paragraph;
                let mut here = editor.here().clone();
                let at = editor.cursor().at;
                let start = [Some(at), at.checked_sub(OBJECT.len_utf8())].into_iter().flatten().find(|&at| here.rich.look(at).object == old && here.rich.text[at..].starts_with(OBJECT)).unwrap_or(at);
                here.rich.dress(start..start + OBJECT.len_utf8(), |look| look.object = object);
                editor.put(nth..nth + 1, alloc::vec![here]);
                return Ok(());
            }
            editor.erase_selected()?;
            editor.object(object);
            Ok(())
        })
    }
}
