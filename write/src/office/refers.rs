//! References in the files of office programs (000-APP-0377). A file says of each to which place it leads, and has the words that it
//! showed when they were last made. It is a reference here if it says of a heading, a caption or a paragraph what one can say here;
//! else it stays the field it is there. While a file is read or written, `Thing::Refer` has what the file says: the name of the
//! place, with `WHOLE` after it for a number with all that the heading stands under, a way that the file has, and its words.
use super::contents::Names;
use super::xml::first;
use crate::contents::{heads, sums, Contents, Paged};
use crate::doc::*;
use crate::ends::Folio;
use crate::headings::{numbers, ranked};
use crate::refers::{any, followed, named, number, parted, places, said, told, LOST};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::ops::Range;
use mind::package::owned;

/// After the name of a place whose whole number is said.
pub const WHOLE: char = '\\';
/// Before the name that a file has for the number of a caption, and for a mark of another kind.
pub const CAPTION: char = '=';
pub const MARK: char = '@';
/// What a page that is not known is in a file.
const UNKNOWN: &str = "?";
/// What is said of a file whose references have other words than those they have here.
const OTHERS: &str = "references that say something else there than what they lead to";

/// The places and ways that are those of references here.
pub type Known = BTreeSet<(String, By)>;
/// What a file says one is: the place and the way, what else it says of it, and its words.
pub struct Field { pub to: String, pub by: By, pub says: String, pub words: String }
impl Field {
    /// What is kept of it beside what it is here.
    pub fn kept(&self) -> String { format!("{}\0{}", self.says, self.words) }
    pub fn thing(self) -> Thing { Thing::Refer { to: self.to, by: self.by, is: self.words } }
}
/// Words on one line; spaces that part no lines stay.
pub fn tidy(words: &str) -> String {
    let mut out = String::new();
    for c in words.chars() { if matches!(c, ' ' | '\t' | '\n' | '\r') { if !out.is_empty() && !out.ends_with(' ') { out.push(' '); } } else if c == OBJECT { out.push('\u{FFFD}'); } else { out.push(c); } }
    if out.ends_with(' ') { out.pop(); }
    out
}
/// What the file said of the one of this thing.
pub fn original(document: &Document, id: Id) -> Option<(&str, &str)> { document.originals.get(&id)?.split_once('\0') }
fn form(to: Format, says: &str) -> Option<(String, By)> { if to == Format::Odt { crate::odt::refers::form(says) } else { crate::docx::refers::form(says) } }

/// A place of a file: the paragraph it begins in, and what of that it is around, if it ends there.
struct Mark { paragraph: usize, part: Option<Range<usize>> }
fn marks(document: &Document) -> BTreeMap<String, Mark> {
    let mut all: BTreeMap<String, Mark> = BTreeMap::new();
    // Those that have not ended, by what their ends say.
    let mut open: BTreeMap<String, (String, usize, usize)> = BTreeMap::new();
    for (paragraph, p) in document.paragraphs.iter().enumerate().filter(|(_, p)| !p.raw()) {
        for (range, look) in p.rich.spans().filter(|(_, look)| look.object != 0) {
            let kept = match document.get(look.object) {
                Some(Thing::Kept(kept)) if kept.what == "place" => kept,
                Some(Thing::Nth { .. }) => { if let Some(name) = document.originals.get(&look.object) { all.entry(format!("{CAPTION}{name}")).or_insert(Mark { paragraph, part: Some(range) }); } continue; }
                _ => continue,
            };
            let Some(tag) = first(&kept.file) else { continue };
            let own = |sign: &str| format!("{sign}{}", owned(&tag, "name"));
            let sign = if tag.name.starts_with(b"text:reference-mark") { "@" } else { "" };
            match tag.name {
                b"w:bookmarkStart" => { let name = own(sign); open.insert(owned(&tag, "id"), (name.clone(), paragraph, range.end)); all.entry(name).or_insert(Mark { paragraph, part: None }); }
                b"text:bookmark-start" | b"text:reference-mark-start" => { let name = own(sign); open.insert(name.clone(), (name.clone(), paragraph, range.end)); all.entry(name).or_insert(Mark { paragraph, part: None }); }
                b"text:bookmark" | b"text:reference-mark" => { all.entry(own(sign)).or_insert(Mark { paragraph, part: None }); }
                b"w:bookmarkEnd" | b"text:bookmark-end" | b"text:reference-mark-end" => {
                    let key = if tag.name == b"w:bookmarkEnd" { owned(&tag, "id") } else { own(sign) };
                    let Some((name, begins, from)) = open.remove(&key) else { continue };
                    if let Some(mark) = all.get_mut(&name).filter(|mark| begins == paragraph && mark.paragraph == paragraph && mark.part.is_none()) { mark.part = Some(from..range.start.max(from)); }
                }
                _ => {}
            }
        }
    }
    all
}

/// Whether a place has around it what is said so of a paragraph.
fn covers(document: &Document, mark: &Mark, by: By) -> bool {
    let Some(part) = &mark.part else { return by == By::Page };
    let paragraph = &document.paragraphs[mark.paragraph];
    let nothing = |from: usize, to: usize| from >= to || said(document, paragraph, from..to, true).is_empty();
    let after = || nothing(part.end, paragraph.rich.text.len());
    match by {
        By::Page => return true,
        By::Words => return nothing(0, part.start) && after(),
        _ => {}
    }
    let Some(number) = number(document, paragraph) else { return false };
    let all = || part.start <= number.start && number.end <= part.end && nothing(number.end, part.end);
    match by {
        By::Number => all() && nothing(0, part.start),
        By::Digits => all() && nothing(part.start, number.start),
        _ => {
            let words = said(document, paragraph, part.start..part.end, true);
            part.start >= number.end && after() && parted(&words) == words && parted(&said(document, paragraph, number.end..part.start, true)).is_empty()
        }
    }
}
/// Whether the number of a heading has those of all that it stands under.
fn full(document: &Document, paragraph: &Paragraph) -> bool { ranked(paragraph).is_some_and(|level| level == 0 || document.styles.numbers[level].is_some_and(|rule| (1..=level + 1).all(|nth| rule.text.text().contains(&format!("%{nth}"))))) }

/// Which paragraph one of a file leads to, and what it says of that, if it can be said here.
fn leads(document: &Document, marks: &BTreeMap<String, Mark>, heads: &BTreeMap<usize, String>, to: &str, by: By) -> Option<(usize, By)> {
    let (name, whole) = to.strip_suffix(WHOLE).map_or((to, false), |name| (name, true));
    let mark = marks.get(name)?;
    let paragraph = &document.paragraphs[mark.paragraph];
    let heading = matches!(paragraph.kind, Kind::Heading(_));
    let by = match by {
        _ if name.starts_with(CAPTION) => { if heading && !matches!(by, By::Words | By::Page) || number(document, paragraph) != mark.part { return None; } by }
        By::Page => by,
        By::Number => { if !heading || whole && !full(document, paragraph) { return None; } by }
        _ if heading => Some(By::Words).filter(|by| covers(document, mark, *by))?,
        _ => [By::Words, By::Number, By::Digits, By::Rest].into_iter().find(|by| covers(document, mark, *by))?,
    };
    told(document, mark.paragraph, by, heads).map(|_| (mark.paragraph, by))
}

/// What the references of a file that was just read lead to gets a name, and they say what that is now. If some of them can be none
/// here, nothing is done, and those that can be are given: with these it is to be read again.
pub fn resolved(document: &mut Document) -> Option<Known> {
    if !any(document) { return None; }
    let used = used(document);
    let there: Known = used.iter().filter_map(|id| match document.get(*id) { Some(Thing::Refer { to, by, .. }) => Some((to.clone(), *by)), _ => None }).collect();
    let (marks, numbers) = (marks(document), numbers(document));
    let all: BTreeMap<(String, By), (usize, By)> = there.iter().filter_map(|one| Some((one.clone(), leads(document, &marks, &numbers, &one.0, one.1)?))).collect();
    if all.len() < there.len() { return Some(all.into_keys().collect()); }
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for ((to, _), (nth, _)) in &all {
        if !document.paragraphs[*nth].name.is_empty() { continue; }
        let own = named(to.trim_start_matches([CAPTION, MARK]).trim_end_matches(WHOLE));
        let name = core::iter::once(own.clone()).chain((2..).map(|nth: u32| named(&format!("{nth}-{own}")))).find(|name| !taken.contains(name)).unwrap_or_default();
        taken.insert(name.clone());
        document.paragraphs[*nth].name = name.into();
    }
    for id in &used {
        let Some(Thing::Refer { to, by, .. }) = document.get(*id) else { continue };
        let Some((nth, way)) = all.get(&(to.clone(), *by)) else { continue };
        document.things[*id as usize - 1] = Thing::Refer { to: document.paragraphs[*nth].name.text(), by: *way, is: String::new() };
    }
    followed(document);
    let alike = |a: &str, b: &str| a.split_whitespace().eq(b.split_whitespace());
    let others = document.paragraphs.iter().flat_map(|p| &p.rich.runs).filter(|run| matches!(document.get(run.look.object), Some(Thing::Refer { by, is, .. }) if *by != By::Page && original(document, run.look.object).is_some_and(|(_, words)| !alike(words, is)))).count();
    if others > 0 { document.source.beside.push((OTHERS.into(), others)); }
    None
}
fn used(document: &Document) -> BTreeSet<Id> { document.paragraphs.iter().flat_map(|p| &p.rich.runs).map(|run| run.look.object).filter(|id| matches!(document.get(*id), Some(Thing::Refer { .. }))).collect() }

/// Where a caption's words are after what parts them from its number, which places of the file may stand in.
fn rest(document: &Document, paragraph: &Paragraph, from: usize) -> usize {
    for (range, look) in paragraph.rich.spans().filter(|(range, look)| range.end > from && !document.gone(look.change)) {
        if matches!(document.get(look.object), Some(Thing::Kept(kept)) if kept.stands != Stands::Words) { continue; }
        let words = parted(&paragraph.rich.text[range.start.max(from)..range.end]);
        if !words.is_empty() { return range.end - words.len(); }
    }
    paragraph.rich.text.len()
}

/// The references of a document become those of a file: each paragraph that one leads to has a place there, a new one if there is
/// none that serves. Gives which are references. `untouched`: the document is as its file has it, and all stays so.
pub fn fit(document: &Document, other: &mut Document, to: Format, untouched: bool, left: &mut Left, paged: Paged) -> Known {
    let mut known = Known::new();
    let used = if any(other) { used(other) } else { BTreeSet::new() };
    if !used.is_empty() {
        let ours = document.source.format == to;
        let (marks, counted) = (marks(other), numbers(other));
        let mut within: BTreeMap<usize, Vec<&String>> = BTreeMap::new();
        for (name, mark) in &marks { within.entry(mark.paragraph).or_default().push(name); }
        let mut names = Names::of(document, other, to);
        // Pages stay those of the file while its headings and its paper are.
        let still = ours && crate::sheets::stay(document) && sums(&heads(other)) == document.source.heads;
        let mut pages: Option<(Contents, Vec<Option<Folio>>)> = None;
        // The new places: which part of a paragraph each is around; and the names of captions.
        let mut new: BTreeMap<(usize, By), String> = BTreeMap::new();
        let mut called: BTreeMap<Id, String> = BTreeMap::new();
        let taken = if ours && to == Format::Odt { crate::odt::captions::called(&document.source.text) } else { BTreeSet::new() };
        let mut words: BTreeMap<Id, String> = BTreeMap::new();
        let mut fields: Vec<(Id, Field, bool)> = Vec::new();
        let there = places(other);
        for id in used {
            let Some(Thing::Refer { to: name, by, is }) = other.get(id) else { continue };
            let by = *by;
            let own = original(other, id).filter(|_| ours).and_then(|(says, words)| { let (to, by) = form(to, says)?; Some(Field { to, by, says: says.into(), words: words.into() }) });
            if let (true, Some(own)) = (untouched, &own) { fields.push((id, Field { to: own.to.clone(), by: own.by, says: own.says.clone(), words: own.words.clone() }, true)); continue; }
            let is = if by == By::Page && is != LOST {
                match own.as_ref().filter(|_| still) {
                    Some(own) => own.words.clone(),
                    None => {
                        let (contents, pages) = pages.get_or_insert_with(|| (Contents::new(document), paged(document)));
                        contents.named.get(name).and_then(|nth| *pages.get(*nth)?).map_or(UNKNOWN.into(), |page| page.to_string())
                    }
                }
            } else { tidy(&super::fitting::clean(is)) };
            let target = there.get(name.as_str()).copied().filter(|_| is != LOST && !is.is_empty());
            let own = own.filter(|own| target.is_some() && leads(other, &marks, &counted, &own.to, own.by) == target.map(|nth| (nth, by)));
            if let Some(own) = own {
                let same = own.words == is;
                fields.push((id, Field { words: is, ..own }, same));
                continue;
            }
            let field = target.and_then(|nth| {
                let paragraph = &other.paragraphs[nth];
                let heading = matches!(paragraph.kind, Kind::Heading(_));
                if by == By::Number && heading && !counted.contains_key(&nth) { return None; }
                let number = number(other, paragraph).filter(|_| !heading);
                // An .odt file names the captions themselves.
                if let (Format::Odt, Some(number)) = (to, &number) {
                    let object = paragraph.rich.look(number.start).object;
                    let own = other.originals.get(&object).filter(|name| ours && marks.get(&format!("{CAPTION}{name}")).is_some_and(|mark| mark.paragraph == nth && mark.part.as_ref() == Some(number)));
                    let name = match (own, called.get(&object)) {
                        (Some(name), _) | (None, Some(name)) => name.clone(),
                        _ => {
                            let of = match other.get(object) { Some(Thing::Nth { of, .. }) => of.as_str(), _ => "" };
                            let name = (called.len()..).map(|nth| format!("ref{of}{nth}")).find(|name| !taken.contains(name) && !marks.contains_key(&format!("{CAPTION}{name}")) && !called.values().any(|other| other == name)).unwrap_or_default();
                            called.insert(object, name.clone());
                            name
                        }
                    };
                    return Some((format!("{CAPTION}{name}"), by));
                }
                // Which part of the paragraph the place is around.
                let part = if heading || by == By::Page { By::Words } else { by };
                if number.is_none() && part != By::Words { return None; }
                let way = match by { By::Page | By::Number if heading || by == By::Page => by, _ => By::Words };
                let stays = |name: &&&String| !name.starts_with([CAPTION, MARK]) && !name.starts_with("_Toc") && !name.is_empty() && name.as_str() != "_GoBack" && !name.ends_with(WHOLE);
                if let Some(name) = within.get(&nth).and_then(|all| all.iter().filter(stays).find(|name| names.once(name) && covers(other, &marks[**name], part))) { return Some(((*name).clone(), way)); }
                let name = new.entry((nth, part)).or_insert_with(|| names.fresh((part == By::Words).then_some(paragraph.name.as_str())));
                Some((name.clone(), way))
            });
            match field {
                Some((place, way)) => { let says = if to == Format::Odt { crate::odt::refers::says(&place, way) } else { crate::docx::refers::says(&place, way) }; fields.push((id, Field { to: place, by: way, says, words: is }, false)); }
                None => { leave(left, if target.is_none() { "references that lead nowhere, which become their words" } else { "references to what the file has not, which become their words" }); words.insert(id, if is.is_empty() { LOST.into() } else { is }); }
            }
        }
        let mut fresh: BTreeSet<Id> = words.keys().copied().collect();
        for (id, field, same) in fields {
            if !same { fresh.insert(id); }
            known.insert((field.to.clone(), field.by));
            other.originals.insert(id, field.kept());
            other.things[id as usize - 1] = field.thing();
        }
        for (id, name) in called { other.originals.insert(id, name); fresh.insert(id); }
        // Something kept that was brought here and says the same as one of these is one.
        let field = |kept: &Kept| if to == Format::Odt { crate::odt::refers::field(&kept.file) } else { crate::docx::refers::field(&kept.file) };
        let kept: BTreeSet<Id> = other.paragraphs.iter().flat_map(|p| &p.rich.runs).map(|run| run.look.object).filter(|id| matches!(other.get(*id), Some(Thing::Kept(kept)) if kept.what == "field" && kept.stands == Stands::Words)).collect();
        for id in kept {
            let Some(field) = (match other.get(id) { Some(Thing::Kept(kept)) => field(kept), _ => None }).filter(|field| known.contains(&(field.to.clone(), field.by))) else { continue };
            other.originals.insert(id, field.kept());
            other.things[id as usize - 1] = field.thing();
        }
        for paragraph in &mut other.paragraphs {
            if !paragraph.rich.runs.iter().any(|run| fresh.contains(&run.look.object)) { continue; }
            paragraph.origin = None;
            if !paragraph.rich.runs.iter().any(|run| words.contains_key(&run.look.object)) { continue; }
            let mut rich = Rich::default();
            for (range, look) in paragraph.rich.spans() { match words.get(&look.object) { Some(words) => rich.push(words, Look { object: 0, ..look }), None => rich.push(&paragraph.rich.text[range], look) } }
            paragraph.rich = rich;
        }
        let mut each: BTreeMap<usize, Vec<(By, String)>> = BTreeMap::new();
        for ((nth, part), name) in new { each.entry(nth).or_default().push((part, name)); }
        for (nth, parts) in each { marked(other, nth, &parts, &mut names); }
    }
    for paragraph in &mut other.paragraphs { paragraph.name.clear(); }
    known
}

/// A paragraph gets places around these parts of it.
fn marked(document: &mut Document, nth: usize, parts: &[(By, String)], names: &mut Names) {
    let paragraph = &document.paragraphs[nth];
    let (length, number) = (paragraph.rich.text.len(), number(document, paragraph));
    // Where something is put in, ends before beginnings.
    let mut cuts: Vec<(usize, bool, String)> = Vec::new();
    for (by, name) in parts {
        let range = match (by, &number) { (By::Number, Some(number)) => 0..number.end, (By::Digits, Some(number)) => number.clone(), (By::Rest, Some(number)) => rest(document, paragraph, number.end)..length, _ => 0..length };
        let [begins, ends] = names.around(name);
        cuts.push((range.start, true, begins));
        cuts.push((range.end, range.is_empty(), ends));
    }
    cuts.sort_by_key(|cut| (cut.0, cut.1));
    let mut cuts = cuts.into_iter().map(|(at, _, file)| (at, Kept { what: "place".into(), words: String::new(), file, stands: Stands::Mark, drawn: None })).peekable();
    let (from, mut rich) = (core::mem::take(&mut document.paragraphs[nth].rich), Rich::default());
    let mut put = |rich: &mut Rich, kept: Kept| { let object = document.thing(Thing::Kept(kept)); rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, ..Look::default() }); };
    for (range, look) in from.spans() {
        let mut at = range.start;
        while let Some((cut, kept)) = cuts.next_if(|(cut, _)| *cut < range.end) {
            if cut > at { rich.push(&from.text[at..cut], look); at = cut; }
            put(&mut rich, kept);
        }
        rich.push(&from.text[at..range.end], look);
    }
    for (_, kept) in cuts { put(&mut rich, kept); }
    let paragraph = &mut document.paragraphs[nth];
    (paragraph.rich, paragraph.origin) = (rich, None);
}
