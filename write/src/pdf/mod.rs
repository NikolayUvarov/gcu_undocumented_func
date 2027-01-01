//! A document as a PDF file with its fonts in it (258-APP-0343; ISO 32000-1, PDF 1.7): its pages, with links that lead,
//! the list of its headings, and what every part of the text is. It is written as it is made, so that a long one needs little
//! memory. No system calls: tested on the host by tests/write_pdf_host.rs.
mod drawing;
mod figures;
pub mod file;
pub mod letters;
pub mod pictures;
mod sheets;
mod tree;

use crate::contents::Contents;
use crate::doc::*;
use crate::ends::Folio;
use crate::figure::{Figure, Inside};
use crate::files::When;
use crate::office::xml;
use crate::pages::paging::{leads, Pager};
use crate::pages::Setting;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use drawing::{side, Drawing, Pictures, Spot};
use file::{words, File, Sink};
use mind::faces::{Fonts, Shape, Way};
use pictures::Picture;

pub use crate::pictures::{Load, HEAD};

fn figures_of(document: &Document) -> impl Iterator<Item = &Figure> { document.things.iter().filter_map(|thing| if let Thing::Kept(kept) = thing { kept.drawn.as_deref() } else { None }) }
// A document and those that words in its figures are of, each once.
fn within<'a>(document: &'a Document, all: &mut Vec<&'a Document>) {
    all.push(document);
    for one in figures_of(document).flat_map(Figure::documents) { if !all.iter().any(|other| core::ptr::eq(*other, &**one)) { within(one, all); } }
}

// How many pages there are, and on which of them each heading is.
fn counted(set: &Setting, fonts: &mut Fonts) -> (usize, Rc<[Option<Folio>]>) {
    let (mut pager, mut begins) = (Pager::new(set), Vec::new());
    while let Some(page) = pager.next(set, fonts) { begins.push((page.begins(set), page.known())); }
    (begins.len(), leads(set, begins.iter().map(|(begins, page)| (begins, *page))))
}

/// On which page each heading of a document with a list of contents is, and what references say the page of, as it is shown and in a file made here: its changes accepted.
pub fn pages(document: &Document, load: Load) -> Vec<Option<Folio>> {
    let clean = crate::changes::clean(document);
    Contents::new(document).follow(&Contents::new(&clean), &Paper::new(&clean, load).pages()).to_vec()
}

/// A document, and what is known of its pictures before it is written.
pub struct Paper<'a> { document: &'a Document, load: Load<'a>, known: BTreeMap<&'a str, Picture>, /** What the file will not have of the document. */ pub left: Left }

impl<'a> Paper<'a> {
    pub fn new(document: &'a Document, load: Load<'a>) -> Self {
        let mut paper = Self { document, load, known: BTreeMap::new(), left: crate::files::unshown(document) };
        // Those that words in figures are of too.
        let mut all = Vec::new();
        within(document, &mut all);
        let seen = |document: &'a Document| document.paragraphs.iter().filter(|p| !crate::pages::flow::unseen(p));
        let pictures = all.iter().flat_map(|&of| {
            let named = seen(of).flat_map(|p| &p.rich.runs).filter_map(|run| if let Some(Thing::Image { from, .. }) = of.get(run.look.object) { Some(from) } else { None });
            named.chain(figures_of(of).flat_map(|figure| &figure.inner).filter_map(|one| if let Inside::Picture { from, .. } = &one.what { Some(from) } else { None }))
        });
        for from in pictures {
            if paper.known.contains_key(from.as_str()) { continue; }
            let head = match document.source.picture(from, HEAD) { Some(bytes) => Some(Picture::of(&bytes).map(Picture::lying)), None => crate::pictures::head(&|most| load(from, most)).map(|bytes| Picture::of(&bytes)) };
            match head {
                Some(Ok(picture)) => { paper.known.insert(from, picture); }
                Some(Err(_)) => leave(&mut paper.left, "pictures of a kind it cannot hold, whose words stay"),
                None => leave(&mut paper.left, "pictures that were not found, whose words stay"),
            }
        }
        let rare: BTreeSet<char> = all.iter().flat_map(|&of| seen(of)).flat_map(|p| p.text().chars()).filter(|&c| !matches!(c, SOFT | HARD | OBJECT | ' '..='~' | 'А'..='я')).collect();
        // Hebrew, Arabic and the like, with their forms of old.
        if rare.iter().any(|c| matches!(c, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}')) { leave(&mut paper.left, "the order of words that are read from right to left"); }
        let mut fonts = Fonts::new();
        if rare.iter().any(|&c| fonts.set(&[c], &|_| Way { size: 16, ..Way::default() }).0.iter().any(|set| matches!(set.shape, Shape::Cell(c) if letters::missing(c)))) { leave(&mut paper.left, "the look of letters that no font here has"); }
        paper
    }

    /// How large a picture is, by its address in the document.
    pub fn size(&self, from: &str) -> Option<(u32, u32)> { self.known.get(from).map(Picture::size) }

    /// On which page each of `Contents` is, from 1, in their order; nothing for a document that says no page.
    pub fn pages(&self) -> Vec<Option<Folio>> {
        let size = |from: &str| self.size(from);
        let mut fonts = Fonts::new();
        let set = Setting::new(self.document, &size).roomed(&mut fonts);
        if set.contents.paged() { counted(&set, &mut fonts).1.to_vec() } else { Vec::new() }
    }

    /// Writes it; `name`: what it is called if it does not say so itself. Gives how many pages and bytes there are.
    pub fn write(&self, name: &str, when: When, sink: &mut Sink) -> Result<(usize, u64), String> {
        let document = self.document;
        let size = |from: &str| self.size(from);
        let mut fonts = Fonts::new();
        let mut set = Setting::new(document, &size).roomed(&mut fonts);
        let load = |from: &str| document.source.picture(from, usize::MAX).or_else(|| (self.load)(from, usize::MAX));
        let places = places(document);
        let number = |nth: usize, words: String| match set.numbers.head(nth) { Some(number) if !words.trim().is_empty() => crate::headings::before(number, &words), _ => words };
        let heads: Vec<(u8, String, usize)> = document.paragraphs.iter().enumerate().filter(|(_, p)| crate::ends::of(p).is_none()).filter_map(|(nth, p)| match p.kind { Kind::Heading(level) => Some((level, number(nth, crate::clip::words(document, p).replace('\n', " ")), nth)), _ => None }).filter(|head| !head.1.trim().is_empty()).collect();
        let named: BTreeMap<String, usize> = { let wanted = crate::refers::wanted(document); crate::refers::places(document).into_iter().filter(|(name, _)| wanted.contains(name)).map(|(name, nth)| (name.into(), nth)).collect() };
        let wanted: BTreeSet<usize> = places.values().chain(named.values()).copied().chain(heads.iter().map(|head| head.2)).collect();
        // How many pages there are is said on the first one only when all were made once before, and so is on which of them a heading is.
        let mut pages = None;
        if set.ends.counts || set.contents.paged() {
            let (count, heads) = counted(&set, &mut fonts);
            (pages, set.leads) = (Some(count), heads);
        }
        let mut pager = Pager::new(&set);
        let mut page = pager.next(&set, &mut fonts);
        let mut next = pager.next(&set, &mut fonts);
        let pictures = Pictures { known: self.known.clone(), load: &load };
        let mut drawing = Drawing::new(&set, File::new(sink)?, pictures, wanted, next.is_some());
        (drawing.tree.places, drawing.tree.named) = (places, named);
        while let Some(now) = page {
            drawing.page(&now.dressed(&set, pages, &mut fonts))?;
            page = next;
            next = if page.is_some() { pager.next(&set, &mut fonts) } else { None };
        }
        let Drawing { mut file, letters, list, tree, spots, pages, holders, .. } = drawing;
        letters.write(&fonts, &mut file, list)?;
        let root = file.number();
        for (holder, pages) in holders.iter().zip(pages.chunks(100)) { file.object(*holder, &format!("<</Type/Pages/Parent {root} 0 R/Count {}/Kids[{}]>>", pages.len(), all(pages)))?; }
        let sheet = set.sheet;
        file.object(root, &format!("<</Type/Pages/Count {}/MediaBox[0 0 {} {}]/Kids[{}]>>", pages.len(), side(sheet.width), side(sheet.height), all(&holders)))?;
        let mut catalog = format!("/Type/Catalog/Pages {root} 0 R/MarkInfo<</Marked true>>/StructTreeRoot {} 0 R", tree.write(document, &mut file)?);
        let place = |spot: &Spot| format!("[{} 0 R/XYZ 0 {} null]", spot.page, side(spot.up));
        if !spots.is_empty() {
            let mut names: Vec<(String, String)> = spots.iter().map(|(paragraph, spot)| (format!("p{paragraph}"), place(spot))).collect();
            names.sort();
            let names: String = names.iter().map(|(name, place)| format!("({name}){place}")).collect();
            catalog.push_str(&format!("/Names<</Dests<</Names[{names}]>>>>"));
        }
        if let Some(outline) = outline(&heads, &spots, &place, &mut file)? { catalog.push_str(&format!("/Outlines {outline} 0 R/PageMode/UseOutlines")); }
        if let Some(language) = language(document) { catalog.push_str(&format!("/Lang({language})")); }
        catalog.push_str("/ViewerPreferences<</DisplayDocTitle true>>");
        let own = document.paragraphs.iter().find(|p| p.kind == Kind::Title).map(|p| crate::clip::words(document, p).replace('\n', " ")).filter(|title| !title.trim().is_empty());
        let title = own.as_deref().or_else(|| heads.iter().find(|head| head.0 == 1).map(|head| head.1.as_str())).unwrap_or(name).trim();
        let made = when.map_or(String::new(), |((year, month, day), second)| format!("/CreationDate(D:{year:04}{month:02}{day:02}{:02}{:02}{:02})", second / 3600, second / 60 % 60, second % 60));
        let info = file.new_object(&format!("<</Title{}/Producer(MIND write){made}>>", words(title)))?;
        let catalog = file.new_object(&format!("<<{catalog}>>"))?;
        let count = pages.len();
        file.finish(&format!("/Root {catalog} 0 R/Info {info} 0 R")).map(|bytes| (count, bytes))
    }
}

fn all(numbers: &[u32]) -> String { let mut out = String::new(); for number in numbers { if !out.is_empty() { out.push(' '); } out.push_str(&format!("{number} 0 R")); } out }

/// Where the document's own links lead: to places its file had names for, or to headings by their words.
fn places(document: &Document) -> BTreeMap<String, usize> {
    let mut wanted: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for thing in &document.things {
        let Thing::Link { to, .. } = thing else { continue };
        let Some(name) = to.strip_prefix('#').filter(|name| !name.is_empty()) else { continue };
        let words = name.replace("%20", " ");
        // LibreOffice's own way to name a heading: its number and its words.
        let words = words.strip_suffix("|outline").map_or_else(|| words.to_lowercase(), |words| slug(words.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.')));
        for key in [String::from(name), words] { let names = wanted.entry(key).or_default(); if !names.contains(&name) { names.push(name); } }
    }
    let mut out = BTreeMap::new();
    if wanted.is_empty() { return out; }
    // A place that has the very name comes before a heading of such words.
    for (nth, paragraph) in document.paragraphs.iter().enumerate() {
        for run in &paragraph.rich.runs {
            let Some(Thing::Kept(kept)) = document.get(run.look.object) else { continue };
            if kept.what != "place" { continue; }
            let Some(name) = xml::first(&kept.file).map(|tag| mind::package::owned(&tag, "name")) else { continue };
            for &name in wanted.get(&name).into_iter().flatten().filter(|&&wanted| wanted == name) { out.entry(String::from(name)).or_insert(nth); }
        }
    }
    for (nth, paragraph) in document.paragraphs.iter().enumerate() {
        if !matches!(paragraph.kind, Kind::Title | Kind::Heading(_)) { continue; }
        for &name in wanted.get(&slug(&crate::clip::words(document, paragraph))).into_iter().flatten() { out.entry(String::from(name)).or_insert(nth); }
    }
    out
}

/// The list of headings, each under the last one of a higher level.
fn outline(heads: &[(u8, String, usize)], spots: &BTreeMap<usize, Spot>, place: &dyn Fn(&Spot) -> String, file: &mut File) -> Result<Option<u32>, String> {
    let heads: Vec<(u8, &str, &Spot)> = heads.iter().filter_map(|(level, words, nth)| Some((*level, words.as_str(), spots.get(nth)?))).collect();
    if heads.is_empty() { return Ok(None); }
    let root = file.number();
    let numbers: Vec<u32> = heads.iter().map(|_| file.number()).collect();
    // The heading each is under, and those that are under each; the last is the whole list.
    let mut under: Vec<Vec<usize>> = alloc::vec![Vec::new(); heads.len() + 1];
    let (mut above, mut open): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    for (nth, head) in heads.iter().enumerate() {
        while open.last().is_some_and(|&last| heads[last].0 >= head.0) { open.pop(); }
        above.push(open.last().copied().unwrap_or(heads.len()));
        under[above[nth]].push(nth);
        open.push(nth);
    }
    let number = |nth: usize| numbers.get(nth).copied().unwrap_or(root);
    let ends = |of: usize| match (under[of].first(), under[of].last()) { (Some(&first), Some(&last)) => format!("/First {} 0 R/Last {} 0 R", number(first), number(last)), _ => String::new() };
    let mut at = alloc::vec![0; heads.len() + 1];
    for (nth, (_, title, spot)) in heads.iter().enumerate() {
        let (of, row) = (above[nth], at[above[nth]]);
        at[of] += 1;
        let mut entries = format!("/Title{}/Parent {} 0 R/Dest{}{}", words(title), number(of), place(spot), ends(nth));
        if row > 0 { entries.push_str(&format!("/Prev {} 0 R", number(under[of][row - 1]))); }
        if let Some(&next) = under[of].get(row + 1) { entries.push_str(&format!("/Next {} 0 R", number(next))); }
        // What is under it is shown when it is opened.
        if !under[nth].is_empty() { entries.push_str(&format!("/Count -{}", under[nth].len())); }
        file.object(numbers[nth], &format!("<<{entries}>>"))?;
    }
    file.object(root, &format!("<</Type/Outlines{}/Count {}>>", ends(heads.len()), under[heads.len()].len()))?;
    Ok(Some(root))
}

/// The language of the most words, if it is one that is known here by its small words.
fn language(document: &Document) -> Option<&'static str> {
    let (mut all, mut russian, mut english) = (0usize, 0usize, 0usize);
    for word in document.paragraphs.iter().filter(|p| !p.raw()).flat_map(|p| p.text().split(|c: char| !c.is_alphabetic())).filter(|word| !word.is_empty()) {
        all += 1;
        match word { "и" | "в" | "не" | "на" | "что" | "с" | "как" => russian += 1, "the" | "of" | "and" | "is" | "to" | "a" => english += 1, _ => {} }
    }
    // No other tongue has so many of them.
    if russian * 25 > all && russian > english { Some("ru") } else if english * 12 > all { Some("en") } else { None }
}
