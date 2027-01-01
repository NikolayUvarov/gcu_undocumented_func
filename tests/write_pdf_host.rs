//! Host tests of `write`'s pages and of the PDF files it makes (write/src/pages, write/src/pdf, 258-APP-0343). The files are
//! read back by `read`'s own PDF code.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/write_pdf_host.rs -o <out> && <out>
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;

#[path = "../common/font16.rs"]
mod font16;
#[path = "../libmind/src/path.rs"]
mod path;
#[path = "../libmind/src/mime.rs"]
mod mime;
#[path = "../libmind/src/bmp.rs"]
mod bmp;
#[allow(dead_code)]
#[path = "../libmind/src/gif.rs"]
mod gif;
#[path = "../libmind/src/webp.rs"]
mod webp;
#[path = "../libmind/src/vp8.rs"]
mod vp8;
#[path = "../libmind/src/vp8_tables.rs"]
mod vp8_tables;
#[path = "../libmind/src/vp8l.rs"]
mod vp8l;
#[path = "../libmind/src/breaking.rs"]
mod breaking;
#[path = "../libmind/src/cff.rs"]
mod cff;
#[path = "../libmind/src/charset.rs"]
mod charset;
#[path = "../libmind/src/css.rs"]
mod css;
#[path = "../libmind/src/deflate.rs"]
mod deflate;
#[path = "../libmind/src/exif.rs"]
mod exif;
#[path = "../libmind/src/faces.rs"]
mod faces;
#[path = "../libmind/src/html.rs"]
mod html;
#[path = "../libmind/src/hyphen.rs"]
mod hyphen;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[path = "../libmind/src/letters.rs"]
mod letters;
#[path = "../libmind/src/md5.rs"]
mod md5;
#[path = "../libmind/src/numbers.rs"]
mod numbers;
#[path = "../libmind/src/metafile/mod.rs"]
mod metafile;
#[path = "metafile_files.rs"]
mod metafile_files;
#[path = "../libmind/src/opentype.rs"]
mod opentype;
#[path = "../libmind/src/outline.rs"]
mod outline;
#[path = "../libmind/src/package.rs"]
mod package;
#[path = "../libmind/src/picture.rs"]
mod picture;
#[path = "../libmind/src/png.rs"]
mod png;
#[path = "../libmind/src/raster.rs"]
mod raster;
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[path = "../libmind/src/shape.rs"]
mod shape;
#[path = "../libmind/src/xml.rs"]
mod xml;
#[path = "../libmind/src/zip.rs"]
mod zip;
#[path = "../libmind/src/voice"]
mod voice { pub mod math; }
#[path = "../write/src/attributes.rs"]
mod attributes;
#[path = "../write/src/blocks.rs"]
mod blocks;
#[path = "../write/src/changes.rs"]
mod changes;
#[path = "../write/src/recording.rs"]
mod recording;
#[path = "../write/src/clip.rs"]
mod clip;
#[path = "../write/src/comments.rs"]
mod comments;
#[path = "../write/src/containers.rs"]
mod containers;
#[path = "../write/src/paper.rs"]
mod paper;
#[path = "../write/src/contents.rs"]
mod contents;
#[path = "../write/src/series.rs"]
mod series;
#[path = "../write/src/ends.rs"]
mod ends;
#[path = "../write/src/stops.rs"]
mod stops;
#[path = "../write/src/styles.rs"]
mod styles;
#[path = "../write/src/usual.rs"]
mod usual;
#[path = "../write/src/doc.rs"]
mod doc;
#[path = "../write/src/dots.rs"]
mod dots;
#[path = "../write/src/pictures.rs"]
mod pictures;
#[path = "../write/src/editing.rs"]
mod editing;
#[path = "../write/src/elsewhere.rs"]
mod elsewhere;
#[path = "../write/src/files.rs"]
mod files;
#[path = "../write/src/web/mod.rs"]
mod web;
#[path = "../write/src/headings.rs"]
mod headings;
#[path = "../write/src/signs.rs"]
mod signs;
#[path = "../write/src/refers.rs"]
mod refers;
#[path = "../write/src/hypertext.rs"]
mod hypertext;
#[path = "../write/src/inline.rs"]
mod inline;
#[path = "../write/src/layers.rs"]
mod layers;
#[path = "../write/src/packed.rs"]
mod packed;
#[path = "../write/src/settled.rs"]
mod settled;
#[path = "../write/src/pose.rs"]
mod pose;
#[path = "../write/src/site.rs"]
mod site;
#[path = "../write/src/tables.rs"]
mod tables;
#[path = "../write/src/boxes.rs"]
mod boxes;
#[path = "../write/src/figure.rs"]
mod figure;
#[path = "../write/src/sheets.rs"]
mod sheets;
#[path = "../write/src/walls.rs"]
mod walls;
#[path = "../write/src/wire.rs"]
mod wire;
#[path = "../write/src/writing.rs"]
mod writing;
#[path = "../write/src/docx/mod.rs"]
mod docx;
#[path = "../write/src/odt/mod.rs"]
mod odt;
#[path = "../write/src/office/mod.rs"]
mod office;
#[path = "../write/src/pages/mod.rs"]
mod pages;
#[path = "../write/src/pdf/mod.rs"]
mod printed;
#[path = "../read/src/pdf/mod.rs"]
mod pdf;
#[path = "write_random.rs"]
mod random;

use doc::*;
use metafile_files::{Emf, Wmf};
use pdf::cmap::Map;
use pdf::draw::{letters, Store};
use pdf::pages::{Document as Pages, Spot, Target};
use pdf::value::{Dict, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// A picture of 40 by 24 dots.
const CAT: &[u8] = include_bytes!("data/images/rgba.png");

/// A document out of a file, as `write` opens it, and its pictures beside it.
fn opened(path: &str) -> Document {
    let bytes = std::fs::read(path).unwrap();
    let (mut document, _) = files::read(&bytes).unwrap_or_else(|why| panic!("{path}: {why}"));
    if package::is(&bytes) { document.source.package = bytes; }
    document
}
fn beside(path: &str) -> impl Fn(&str, usize) -> Option<Vec<u8>> {
    let dir = Path::new(path).parent().unwrap().to_path_buf();
    move |from: &str, most: usize| std::fs::read(dir.join(from)).ok().map(|mut bytes| { bytes.truncate(most); bytes })
}
/// The file made of a document, how many pages it has, and what is not in it.
fn made(document: &Document, load: printed::Load) -> (Vec<u8>, usize, Left) {
    let paper = printed::Paper::new(document, load);
    let mut out = Vec::new();
    let (pages, bytes) = paper.write("sample", Some(((2026, 12, 26), 3661)), &mut |part| { out.extend_from_slice(part); Ok(()) }).unwrap();
    assert_eq!(bytes, out.len() as u64);
    (out, pages, paper.left)
}

/// What stands for the page's number and for how many pages there are among the words that are wanted.
const COUNTS: [char; 2] = ['\u{E000}', '\u{E001}'];
/// The words that pages show of a document's text, a paragraph a line, without the signs of items and notes.
fn words_of(document: &Document, load: printed::Load) -> String {
    let paper = printed::Paper::new(document, load);
    let size = |from: &str| paper.size(from);
    let set = pages::Setting::new(document, &size);
    let mut out = String::new();
    // A note that no words name is on no page.
    let there = |nth: usize| !set.is_note(nth) || set.notes.values().any(|note| note.1.contains(&nth));
    // The words of a box are read before the paragraph that calls it.
    let mut shown: Vec<_> = boxes::shown(document).into_values().collect();
    shown.sort_by_key(|own| (own.paragraph, own.at));
    let order = (0..document.paragraphs.len()).filter(|&nth| boxes::of(&document.paragraphs[nth]).is_none()).flat_map(|nth| shown.iter().filter(move |own| own.paragraph == nth).flat_map(|own| own.range.clone()).chain([nth]));
    for nth in order.filter(|&nth| !pages::flow::unseen(&document.paragraphs[nth]) && ends::of(&document.paragraphs[nth]).is_none() && there(nth)) {
        let mut text = pages::text::Text::new(&set, nth, false, 1 << 19);
        for (at, count) in core::mem::take(&mut text.counts) { match count { pages::Told::Count(count) => text.chars[at] = COUNTS[count as usize], pages::Told::Refer(id) if refers::place(document, id).is_some_and(there) => text.chars[at] = COUNTS[0], _ => {} } }
        out.extend(text.chars.iter().filter(|&&c| c != OBJECT));
        out.push('\n');
        // The lines of a list of contents, each with a page's number.
        if let Some(levels) = contents::levels(&document.paragraphs[nth]) { for head in set.contents.heads.iter().filter(|head| head.level <= levels) { out.push_str(&format!("{}{}\n", head.line(), COUNTS[0])); } }
    }
    out
}

/// A PDF file as `read` has it, with what is marked on its pages: by the page's object and the mark, its tag and its words.
struct Told { book: Pages, marks: BTreeMap<(u32, usize), (String, String)>, parents: BTreeMap<usize, Value>, /** Marks and links that an element has. */ found: usize, seen: BTreeSet<(u32, usize)>, /** The words of all elements but signs. */ said: String }
impl Told {
    fn new(out: Vec<u8>) -> Self {
        let book = Pages::open(out, b"").unwrap_or_else(|_| panic!("it cannot be opened"));
        let (file, mut marks) = (&book.file, BTreeMap::new());
        for page in &book.pages {
            let list = file.get(page.resources.dict().unwrap(), "Font");
            let maps: BTreeMap<String, Map> = list.dict().unwrap().0.iter().map(|(name, font)| (String::from_utf8_lossy(name).into(), Map::new(file, &file.get(file.value(font).dict().unwrap(), "ToUnicode")).unwrap())).collect();
            let drawn = String::from_utf8(file.unpacked(file.get(&page.dict, "Contents").stream().unwrap(), usize::MAX).data).unwrap();
            let (mut open, mut map) = (None, None);
            for line in drawn.lines() {
                if let Some(said) = line.strip_suffix(">>BDC") {
                    let (tag, id) = said[1..].split_once("<</MCID ").unwrap();
                    assert!(open.is_none() && marks.insert((page.object, id.parse().unwrap()), (tag.into(), String::new())).is_none());
                    open = Some(id.parse().unwrap());
                } else if line == "EMC" { open = None; } else if line.ends_with(" Tf") { map = Some(&maps[&line[1..line.find(' ').unwrap()]]); } else if line.ends_with("TJ") {
                    let Some(id) = open else { continue };
                    let words = &mut marks.get_mut(&(page.object, id)).unwrap().1;
                    for part in line.split('<').skip(1) {
                        let hex = part.split('>').next().unwrap();
                        let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
                        let mut at = 0;
                        while at < bytes.len() { let (code, count) = map.unwrap().next(&bytes[at..]); words.push_str(&map.unwrap().text(code).unwrap_or_else(|| panic!("a letter that is none: {line}"))); at += count; }
                    }
                }
            }
        }
        let root = Self::root(&book);
        let nums = file.get(file.get(&root, "ParentTree").dict().unwrap(), "Nums");
        let parents = nums.list().unwrap().chunks(2).map(|pair| (pair[0].count().unwrap(), pair[1].clone())).collect();
        Self { book, marks, parents, found: 0, seen: BTreeSet::new(), said: String::new() }
    }
    fn root(book: &Pages) -> Dict {
        let file = &book.file;
        let catalog = (1..).find_map(|number| file.object(number).dict().filter(|dict| dict.get("Type").is("Catalog")).cloned()).unwrap();
        assert!(file.get(file.get(&catalog, "MarkInfo").dict().unwrap(), "Marked") == Value::Truth(true));
        file.get(&catalog, "StructTreeRoot").dict().unwrap().clone()
    }
    /// The elements in their order: a line for each, with the words of links in square brackets and pictures in curly ones.
    fn elements(&mut self) -> String {
        let root = Self::root(&self.book);
        let mut out = String::new();
        let first = root.get("K").object().unwrap();
        self.element(first, None, 0, &mut out);
        // Whatever is marked is of some element.
        assert_eq!(self.found, self.marks.len() + self.parents.values().filter(|value| self.book.file.value(value).list().is_none()).count());
        out
    }
    fn element(&mut self, number: u32, parent: Option<u32>, depth: usize, out: &mut String) -> String {
        let value = self.book.file.object(number);
        let dict = value.dict().unwrap();
        if parent.is_some() { assert_eq!(dict.get("P").object(), parent); }
        let kind = String::from_utf8(dict.get("S").name().unwrap().to_vec()).unwrap();
        let page = dict.get("Pg").object();
        let (mut words, mut under) = (String::new(), String::new());
        for kid in dict.get("K").list().unwrap() {
            let mut mark = |page: Option<u32>, id: usize| {
                let page = page.unwrap();
                let key = self.book.file.object(page).dict().unwrap().get("StructParents").count().unwrap();
                assert_eq!(self.book.file.value(&self.parents[&key]).list().unwrap()[id].object(), Some(number));
                self.found += 1;
                let (tag, said) = self.marks.get(&(page, id)).unwrap_or_else(|| panic!("no mark {id} on {page}"));
                assert_eq!(*tag, kind);
                assert!(self.seen.insert((page, id)), "{kind} has a mark twice: {said}");
                words.push_str(said);
                if kind != "Lbl" { self.said.push_str(said); }
            };
            match kid {
                Value::Number(id) => mark(page, *id as usize),
                Value::Dict(kid) if kid.get("Type").is("MCR") => mark(kid.get("Pg").object(), kid.get("MCID").count().unwrap()),
                Value::Dict(kid) => {
                    let link = self.book.file.value(kid.get("Obj"));
                    let key = link.dict().unwrap().get("StructParent").count().unwrap();
                    assert!(kid.get("Type").is("OBJR") && kind == "Link" && self.parents[&key].object() == Some(number));
                    self.found += 1;
                }
                kid => {
                    let kid = kid.object().unwrap();
                    let of = self.book.file.object(kid);
                    let of = of.dict().unwrap();
                    if of.get("S").is("Link") { let own = self.element(kid, Some(number), 0, &mut String::new()); words.push_str(&format!("[{own}]")); }
                    else if of.get("S").is("Figure") { self.element(kid, Some(number), 0, &mut String::new()); words.push_str(&format!("{{{}}}", pdf::pages::words(of.get("Alt").text().unwrap()))); }
                    else { self.element(kid, Some(number), depth + 1, &mut under); }
                }
            }
        }
        let more = match dict.get("A").dict() { None => String::new(), Some(more) => more.0.iter().filter(|(name, _)| **name != *b"O" && **name != *b"BBox").map(|(name, value)| format!(" {}={}", String::from_utf8_lossy(name), value.name().map_or_else(|| value.count().unwrap().to_string(), |name| String::from_utf8_lossy(name).into()))).collect() };
        out.push_str(&format!("{}{kind}{more}{}\n{under}", " ".repeat(depth), if words.is_empty() { String::new() } else { format!(" {words}") }));
        words
    }
}

const ALL: &str = "---\nwrite: 2\n---\n# Страница и её части

The **first** paragraph is *long* enough to be broken into several lines, so that the ends of the lines, the hyphens and the spaces between its words can be looked at: a [link that goes over the end of a line](https://example.org/a%20b?c=\"d\"&e=ю) and one [to a part](#another-part), <u>an old</u> tag.

## Another part

- one
  1. two
  2. three

- [x] done

> A quote.[^n]

```rust
fn main() {
\tprintln!(\"│\");
}
```

| Name | Price |
|:-----|------:|
| Tea | 2.50 |

---

{page-break}
![A cat](p.png)

### Third

[bad](javascript:x), [gone](#nowhere), ☃ and 中.

[^n]: Words of the note.
";

#[test]
fn a_document_becomes_pages() {
    let (document, _) = files::read(ALL.as_bytes()).unwrap();
    let cat = |from: &str, most: usize| (from == "p.png").then(|| CAT[..CAT.len().min(most)].to_vec());
    let (out, count, left) = made(&document, &cat);
    assert_eq!((count, left), (2, vec![(String::from("the look of letters that no font here has"), 1)]));
    let mut told = Told::new(out);
    let wanted = "Document
 H1 Страница и её части
 P The first paragraph is long enough to be broken into several lines, so that the ends of the lines, the hyphens and the spaces between its words can be looked at: a [link that goes over the end of a line] and one [to a part], an old tag.
 H2 Another part
 L ListNumbering=Disc
  LI
   Lbl •
   LBody
    P one
    L ListNumbering=Decimal
     LI
      Lbl 1.
      LBody
       P two
     LI
      Lbl 2.
      LBody
       P three
  LI
   Lbl ☑
   LBody
    P done
 BlockQuote
  P A quote.1
 Code Placement=Block fn main() {     println!(\"│\"); }
 Table
  TR
   TH Scope=Column
    P Name
   TH Scope=Column
    P Price
  TR
   TD
    P Tea
   TD
    P 2.50
 P {A cat}
 H3 Third
 P [bad], [gone], ☃ and 中.
 Note
  Lbl 1
  P Words of the note.
";
    let got = told.elements();
    assert_eq!(got, wanted, "{got}");
    // Where the links lead: a long one from both of its lines, none that runs a program or that leads nowhere.
    let links: Vec<Target> = told.book.links(0).into_iter().map(|(_, target)| target).collect();
    let outside = Target::Outside("https://example.org/a%20b?c=%22d%22&e=%D1%8E".into());
    assert!(links.len() == 3 && links[..2] == [outside.clone(), outside] && matches!(links[2], Target::Spot(Spot { page: 0, top: Some(_) })), "{links:?}");
    assert!(told.book.links(1).is_empty());
    // The list of the headings, each on its page and under the one before it.
    let heads: Vec<(String, usize, usize)> = told.book.contents().into_iter().map(|head| (head.title, head.depth, head.place.unwrap().page)).collect();
    assert_eq!(heads, [("Страница и её части".into(), 0, 0), ("Another part".into(), 1, 0), ("Third".into(), 2, 1)]);
    assert_eq!((told.book.told("Title"), told.book.told("Producer"), told.book.told("CreationDate")), ("Страница и её части".into(), "MIND write".into(), "D:20261226010101".into()));
}
/// Whether words are those that are wanted, a number of the page being any that there is.
fn said(words: &str, wanted: &str, count: usize) -> bool {
    let Some(at) = wanted.find(COUNTS) else { return words == wanted };
    let (Some(rest), Some(sign)) = (words.strip_prefix(&wanted[..at]), wanted[at..].chars().next()) else { return false };
    let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    (1..=digits).any(|to| rest[..to].parse().is_ok_and(|number: usize| if sign == COUNTS[0] { (1..=count).contains(&number) } else { number == count }) && said(&rest[to..], &wanted[at + sign.len_utf8()..], count))
}
/// What is wrong with the pages of a document: words that are lost or in another order, or letters outside of the margins.
fn wrong(document: &Document) -> Option<String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unlike(document))).unwrap_or_else(|why| Some(why.downcast_ref::<String>().cloned().unwrap_or_else(|| "a panic".into())))
}
/// The sheet of each page.
fn sheets_of(document: &Document, load: &dyn Fn(&str, usize) -> Option<Vec<u8>>) -> Vec<pages::Sheet> {
    let size = |from: &str| crate::pictures::size(&load(from, usize::MAX)?);
    let mut fonts = mind::faces::Fonts::new();
    let set = pages::Setting::new(document, &size).roomed(&mut fonts);
    let mut pager = pages::paging::Pager::new(&set);
    core::iter::from_fn(|| pager.next(&set, &mut fonts)).map(|page| page.sheet).collect()
}
fn unlike(document: &Document) -> Option<String> {
    // A part of it may have references to what is not in it.
    let document = &{ let mut document = document.clone(); refers::followed(&mut document); document };
    let cat = |_: &str, most: usize| Some(CAT[..CAT.len().min(most)].to_vec());
    let (out, count, _) = made(document, &cat);
    let mut told = Told::new(out);
    if told.book.pages.len() != count { return Some(format!("{} pages, not {count}", told.book.pages.len())); }
    told.elements();
    let bare = |text: &str| text.chars().filter(|&c| !c.is_whitespace() && !shape::unseen(c)).collect::<String>();
    let (words, wanted) = (bare(&told.said), bare(&words_of(document, &cat)));
    if !said(&words, &wanted, count) { return Some(format!("{words:?}, not {wanted:?}")); }
    let sheets = sheets_of(document, &cat);
    if sheets.len() != count { return Some(format!("{} sheets for {count} pages", sheets.len())); }
    let point = |n: i32| n as f32 / pages::POINT as f32;
    if let Some((page, sheet)) = told.book.pages.iter().zip(&sheets).find(|(page, sheet)| { let (wide, high) = page.size(); (wide as f32 - point(sheet.width)).abs() > 0.01 || (high as f32 - point(sheet.height)).abs() > 0.01 }) { return Some(format!("a sheet of {:?} points on {sheet:?}", page.size())); }
    // A head or a foot stands nearer to the sheet's edge than the text.
    let own = ends::Ends::new(document);
    let has = |foot: bool| [None, Some(1), Some(2)].into_iter().any(|number| own.on(&ends::Stands { section: 0, first: number == Some(1), number }, foot).is_some());
    // A list or a table in one of several columns, or on a narrow sheet, may be left with less room than a letter takes.
    let within = document.paragraphs.iter().any(|p| p.within.iter().position(|frame| matches!(frame, Frame::Cell(_))).is_some_and(|at| at + 1 < p.within.len()));
    // A table by itself may stand out into the margins, up to half a centimetre from the paper's edge.
    let out = document.paragraphs.iter().any(|p| matches!(p.within.iter().find(|frame| matches!(frame, Frame::Cell(_) | Frame::Note(_))), Some(Frame::Cell(cell)) if document.spread(cell.spread).is_some()));
    // A box may stand anywhere, beyond the sheet as well.
    let anywhere = !boxes::shown(document).is_empty();
    // And one letter may be larger than all the room there is, once it is chosen to be.
    let big = (0..styles::SORTS.len()).map(|sort| f32::from(document.styles.of(sort).size) / 20.0).fold(0.0, f32::max);
    let big = if big > 30.0 { big } else { 0.0 };
    // A line that is told to be lower than its letters are has them stand out of it.
    let low = document.paragraphs.iter().filter_map(|p| {
        let styles::Line::Exact(high) = document.styles.manner(p).line else { return None };
        p.rich.runs.iter().filter_map(|run| run.look.size).chain([usual::size(&document.styles, p)]).max().map(|size| f32::from(size.saturating_sub(high)) / 20.0)
    }).fold(0.0, f32::max);
    for (nth, (page, sheet)) in told.book.pages.iter().zip(&sheets).enumerate() {
        let upper = point(if has(false) { sheet.top.min(sheet.ends[0]) } else { sheet.top });
        let lower = point(sheet.number().unwrap_or(sheet.height - sheet.bottom).max(if has(true) { sheet.height - sheet.ends[1] } else { 0 }));
        let deep = within || point(sheet.width - sheet.left - sheet.right) < 100.0;
        for letter in letters(&told.book.file, page, &mut Store::default(), &|| true) {
            let ((x, y), end) = (letter.at, letter.at.0 + letter.along.0);
            let (left, right) = (point(sheet.left) - 0.1, point(sheet.width - sheet.right) + if deep { 12.0 } else { 2.5 } + big);
            let (left, right) = if out { (left.min(14.0), right.max(point(sheet.width) - 14.0)) } else { (left, right) };
            // A letter at a line's end stands a little nearer to the space after it than its width says; that of a mark over a
            // letter is not its own.
            if !anywhere && !letter.c.is_whitespace() && !matches!(letter.c, '\u{300}'..='\u{36F}') && (x < left || end > right || y < upper - 1.0 - low || y > lower + 0.1 + big + low) { return Some(format!("{:?} on page {} at {x}..{end}, {y}", letter.c, nth + 1)); }
        }
    }
    None
}

/// Documents of dice become pages that have all of their words in their order, and nothing outside of the margins.
#[test]
fn any_document_becomes_pages() {
    // The last two: a row with a large picture below its table's head, and one in a note that goes on over leaf.
    for seed in (0..random::rounds(400)).chain([2982, 4137]) {
        let document = random::any(seed);
        if let Some(why) = wrong(&document) {
            let least = random::least(document, |document| wrong(document).is_some());
            panic!("{seed}: {why} on {}\n{}\n{:?}", least.paper.told(), random::all(&least).join("\n"), wrong(&least));
        }
    }
}

/// The lines of a page from its top down, each with how far down it is.
fn lines_of(book: &Pages, nth: usize) -> Vec<(f32, String)> {
    let mut all: Vec<(f32, String)> = Vec::new();
    for letter in letters(&book.file, &book.pages[nth], &mut Store::default(), &|| true) {
        match all.iter_mut().find(|line| (line.0 - letter.at.1).abs() < 0.5) { Some(line) => line.1.push(letter.c), None => all.push((letter.at.1, letter.c.into())) }
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all
}

/// A document of more than a hundred pages: a table whose head is on each of its pages, a note longer than a page, a
/// paragraph longer than what is measured at once, and a number at the foot of each page.
#[test]
fn a_long_document_goes_over_pages() {
    let words = |from: usize, count: usize| (from..from + count).map(|n| format!("word{n} ")).collect::<String>();
    let mut text = String::new();
    for part in 0..60 {
        text.push_str(&format!("# Part {part}\n\n"));
        for nth in 0..12 { text.push_str(&format!("{}\n\n", words(part * 1000 + nth * 80, 60 + (part * 7 + nth * 13) % 40).trim())); }
        if part == 3 { text.push_str(&format!("A long note[^long] is here.\n\n[^long]: {}\n\n", words(900_000, 1500).trim())); }
        if part == 5 {
            text.push_str("| Name | Price |\n|---|---|\n");
            for row in 0..200 { text.push_str(&format!("| Thing {row} | {row} |\n")); }
            text.push('\n');
        }
        if part == 7 { text.push_str(&format!("{}\n\n", words(500_000, 4000).trim())); }
    }
    let (document, _) = files::read(text.as_bytes()).unwrap();
    assert_eq!(wrong(&document), None);
    let (out, count, left) = made(&document, &|_, _| None);
    assert!(left.is_empty() && count > 100, "{count}, {left:?}");
    let book = Pages::open(out, b"").unwrap_or_else(|_| panic!("it cannot be opened"));
    assert_eq!(book.pages.len(), count);
    let (mut tables, mut notes) = (0, 0);
    for nth in 0..count {
        let mut lines = lines_of(&book, nth);
        assert_eq!(lines.pop().map(|line| line.1), Some(format!("{}", nth + 1)));
        // The table's head is over its rows on each page, and only there.
        let row = lines.iter().position(|line| line.1.starts_with("Thing"));
        let head = lines.iter().position(|line| line.1 == "NamePrice");
        assert_eq!(row, head.map(|head| head + 1), "page {}", nth + 1);
        if head.is_some() { tables += 1; }
        // No heading is the last on its page, and no page but the last one of a part ends far above its foot.
        assert!(!lines.last().unwrap().1.starts_with("Part"), "page {}", nth + 1);
        if nth + 1 < count { assert!(lines.last().unwrap().0 > 700.0, "page {} ends at {}", nth + 1, lines.last().unwrap().0); }
        if lines.last().unwrap().1.contains("word90") { notes += 1; }
    }
    assert!(tables >= 4 && notes >= 2, "{tables} pages of the table, {notes} of the note");
    // The headings lead to where they are.
    let heads = book.contents();
    assert_eq!(heads.len(), 60);
    for (part, head) in heads.iter().enumerate() {
        let place = head.place.unwrap();
        let line = lines_of(&book, place.page).into_iter().find(|line| line.1 == format!("Part {part}")).unwrap_or_else(|| panic!("{} is not on page {}", head.title, place.page + 1));
        let down = line.0 as f64 - (book.pages[place.page].size().1 - place.top.unwrap());
        assert!((0.0..40.0).contains(&down), "{}: {down}", head.title);
    }
}

/// A list of contents (258-APP-0366): each of its lines says the page its heading is on, leads there, and is an entry of a list to a
/// program that reads aloud.
#[test]
fn a_list_of_contents_leads_to_its_headings() {
    let part = |n: usize| format!("# Part {n}\n\n{}## Inner {n}\n\nEnd.\n\n", "Some words of the text.\n\n".repeat(40));
    let text = format!("---\nwrite: 2\n---\n\n{{.contents levels=2}}\nContents\n\n{}### Deep\n\nx\n", (1..=3).map(part).collect::<String>());
    let (document, _) = files::read(text.as_bytes()).unwrap();
    let (out, count, left) = made(&document, &|_, _| None);
    assert!(left.is_empty() && count > 3, "{count}, {left:?}");
    let book = Pages::open(out.clone(), b"").unwrap_or_else(|_| panic!("it cannot be opened"));
    let on = |words: &str| (0..count).find(|&nth| lines_of(&book, nth).iter().skip(if nth == 0 { 7 } else { 0 }).any(|line| line.1 == words)).unwrap();
    let names: Vec<String> = (1..=3).flat_map(|n| [format!("Part {n}"), format!("Inner {n}")]).collect();
    let first = lines_of(&book, 0);
    assert_eq!(first[0].1, "Contents");
    for (line, name) in first[1..7].iter().zip(&names) { let said: String = line.1.chars().filter(|&c| c != '.').collect(); assert_eq!(said.replace(char::is_whitespace, ""), format!("{}{}", name.replace(' ', ""), on(name) + 1)); }
    // The links of the page: over their lines, each to the page of its heading.
    let links = book.links(0);
    assert_eq!(links.len(), 6);
    for (link, name) in links.iter().zip(&names) { assert!(matches!(&link.1, Target::Spot(place) if place.page == on(name)), "{name}"); }
    let mut told = Told::new(out);
    let elements = told.elements();
    let wanted: String = names.iter().map(|name| format!("  TOCI\n   Reference [{name} {}]\n", on(name) + 1)).collect();
    assert!(elements.starts_with(&format!("Document\n P Contents\n TOC\n{wanted} H1 Part 1\n")), "{elements}");
}

/// A disk that is full stops the writing with what it said, wherever that is.
#[test]
fn a_file_that_cannot_be_written() {
    let (document, _) = files::read(ALL.as_bytes()).unwrap();
    let paper = printed::Paper::new(&document, &|_, _| Some(CAT.to_vec()));
    let (_, whole) = paper.write("sample", None, &mut |_| Ok(())).unwrap();
    for most in [0, 1, 100, whole / 2, whole - 1] {
        let mut had = 0;
        let refused = paper.write("sample", None, &mut |part| { had += part.len() as u64; if had > most { Err("the disk is full".into()) } else { Ok(()) } });
        assert_eq!(refused, Err(String::from("the disk is full")), "{most} of {whole}");
    }
    // One picture that is gone since it was seen first.
    let load = |_: &str, most: usize| (most < usize::MAX).then(|| CAT.to_vec());
    let paper = printed::Paper::new(&document, &load);
    let gone = paper.write("sample", None, &mut |_| Ok(())).unwrap_err();
    assert!(gone.starts_with("p.png cannot be read"), "{gone}");
}

/// What a file has not is told before it is made.
#[test]
fn what_is_left_out_is_named() {
    let of = |text: &str| made(&files::read(text.as_bytes()).unwrap().0, &|from, most| match from { "text.png" => Some(b"no picture".to_vec()), "cat.png" => Some(CAT[..CAT.len().min(most)].to_vec()), _ => None }).2.into_iter().map(|one| one.0).collect::<Vec<_>>();
    assert!(of("Words, слова, Ελληνικά.\n\n<!-- unseen -->\n\n![](cat.png)\n").is_empty());
    assert_eq!(of("שלום\n"), ["the order of words that are read from right to left"]);
    assert_eq!(of("![a](text.png) and ![b](none.png)\n"), ["pictures of a kind it cannot hold, whose words stay", "pictures that were not found, whose words stay"]);
    assert_eq!(of("<div>\n\n<video>\n"), ["blocks of HTML"]);
}

/// A PNG of samples told by their place and colour, whose rows are filtered in each way there is.
fn png_of(colour: u8, depth: u8, size: (usize, usize), more: &[(&[u8; 4], Vec<u8>)], sample: &dyn Fn(usize, usize, usize) -> usize) -> Vec<u8> { png_in(&[(0, 0, 1, 1)], colour, depth, size, more, sample) }
/// The seven passes of an interlaced one.
const WOVEN: [(usize, usize, usize, usize); 7] = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];
fn png_in(passes: &[(usize, usize, usize, usize)], colour: u8, depth: u8, (w, h): (usize, usize), more: &[(&[u8; 4], Vec<u8>)], sample: &dyn Fn(usize, usize, usize) -> usize) -> Vec<u8> {
    let count = match colour { 2 => 3, 4 => 2, 6 => 4, _ => 1 };
    let step = (count * depth as usize).div_ceil(8);
    let (mut packer, mut packed) = (deflate::Deflate::new(), vec![0x78, 0x9C]);
    for &(first, top, across, down) in passes {
        let long = ((w - first).div_ceil(across) * count * depth as usize).div_ceil(8);
        let mut above = vec![0u8; long];
        for (y, own) in (top..h).step_by(down).enumerate() {
            let mut row = vec![0u8; long];
            for (x, from) in (first..w).step_by(across).enumerate() { for c in 0..count {
                let (value, at) = (sample(from, own, c) & ((1 << depth) - 1), (x * count + c) * depth as usize);
                if depth == 16 { row[at / 8] = (value >> 8) as u8; row[at / 8 + 1] = value as u8; } else { row[at / 8] |= (value << (8 - depth as usize - at % 8)) as u8; }
            } }
            let kind = (y % 5) as u8;
            let filtered: Vec<u8> = (0..long).map(|i| {
                let (left, up, corner) = (if i >= step { row[i - step] } else { 0 }, above[i], if i >= step { above[i - step] } else { 0 });
                row[i].wrapping_sub(match kind { 0 => 0, 1 => left, 2 => up, 3 => ((left as u16 + up as u16) / 2) as u8, _ => png::paeth(left, up, corner) })
            }).collect();
            packer.write(&[kind], &mut packed);
            packer.write(&filtered, &mut packed);
            above = row;
        }
    }
    packer.finish(&mut packed);
    // Neither these sums nor those of the parts are read by the decoder.
    packed.extend([0; 4]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut part = |name: &[u8; 4], data: &[u8]| { out.extend((data.len() as u32).to_be_bytes()); out.extend(name); out.extend(data); out.extend([0; 4]); };
    part(b"IHDR", &[&(w as u32).to_be_bytes()[..], &(h as u32).to_be_bytes(), &[depth, colour, 0, 0, u8::from(passes.len() > 1)]].concat());
    for (name, data) in more { part(name, data); }
    // In two parts, as large ones are.
    let (one, other) = packed.split_at(packed.len() / 3);
    part(b"IDAT", one);
    part(b"IDAT", other);
    part(b"IEND", &[]);
    out
}

/// Pictures of every kind are on the page dot by dot as they are in their files, turned as their cameras say.
#[test]
fn pictures_are_as_they_were() {
    let mut all: Vec<(String, Vec<u8>)> = Vec::new();
    for name in ["rgb.png", "rgba.png", "grey.png", "grey16.png", "palette.png", "big.png", "stored.png", "halves.png", "woven1.png", "woven4.png", "woven8.png", "woven16.png", "few.gif", "clear.gif", "noise.gif", "moving.gif", "exact.webp", "smooth.webp", "few.webp", "two.webp", "clear.webp", "moves.webp", "usual.webp", "sharp.webp", "veiled.webp", "thin.webp", "444.jpg", "big.jpg", "grey.jpg", "restart.jpg", "progressive.jpg", "halvesprog.jpg", "exif.jpg", "bmp1.bmp", "bmp4.bmp", "bmp8.bmp", "bmp8grey.bmp", "bmp24.bmp", "bmp24down.bmp", "bmp32.bmp", "bmp555.bmp", "bmp565.bmp"] {
        all.push((name.into(), std::fs::read(format!("tests/data/images/{name}")).unwrap()));
    }
    // Every way a JPEG can be turned: its EXIF says 6, a quarter to the right.
    let exif = std::fs::read("tests/data/images/exif.jpg").unwrap();
    let at = exif.windows(8).position(|part| part == [0x12, 0x01, 0x03, 0x00, 0x01, 0, 0, 0] || part == [0x01, 0x12, 0x00, 0x03, 0, 0, 0, 1]).unwrap() + 8;
    for way in 1..=8u8 {
        let mut turned = exif.clone();
        for byte in &mut turned[at..at + 2] { if *byte != 0 { assert_eq!(*byte, 6); *byte = way; } }
        all.push((format!("turned{way}.jpg"), turned));
    }
    // A WebP's too, though it is told behind its dots; one with so much before that, that it is not among its first bytes (000-APP-0398).
    let exif = std::fs::read("tests/data/images/exif.webp").unwrap();
    let at = exif.windows(4).position(|part| part == b"EXIF").unwrap();
    let way_at = at + exif[at..].windows(8).position(|part| part == [0x12, 0x01, 0x03, 0x00, 0x01, 0, 0, 0] || part == [0x01, 0x12, 0x00, 0x03, 0, 0, 0, 1]).unwrap() + 8;
    for (way, much) in (1..=8u8).map(|way| (way, 0)).chain([(6, 600 << 10)]) {
        let mut turned = exif.clone();
        for byte in &mut turned[way_at..way_at + 2] { if *byte != 0 { assert_eq!(*byte, 6); *byte = way; } }
        if much > 0 {
            turned.splice(at..at, b"JUNK".iter().copied().chain((much as u32).to_le_bytes()).chain(vec![0; much]));
            let size = turned.len() as u32 - 8;
            turned[4..8].copy_from_slice(&size.to_le_bytes());
            assert!(exif::read(&turned[..crate::pictures::HEAD]).turn == exif::Turn::default() && exif::behind(&turned[..crate::pictures::HEAD]) && exif::read(&turned).turn == exif::Turn::of(6));
        }
        all.push((format!("turned{way}{}.webp", if much > 0 { "far" } else { "" }), turned));
    }
    let palette: Vec<u8> = (0..16).flat_map(|n| [n * 17, 255 - n * 9, n * 5]).collect();
    let size = (37, 23);
    for (passes, way) in [(&[(0, 0, 1, 1)][..], ""), (&WOVEN[..], "woven")] { for depth in [1u8, 2, 4, 8, 16] {
        let sample = move |x: usize, y: usize, c: usize| if depth == 16 { x * 1700 + y * 300 + c * 20_000 } else { x + 3 * y + c * 5 };
        all.push((format!("gray{depth}{way}.png"), png_in(passes, 0, depth, size, &[], &sample)));
        all.push((format!("gray{depth}key{way}.png"), png_in(passes, 0, depth, size, &[(b"tRNS", vec![0, 1])], &sample)));
        if depth <= 4 {
            let few = palette[..3 << depth].to_vec();
            all.push((format!("list{depth}{way}.png"), png_in(passes, 3, depth, size, &[(b"PLTE", few.clone())], &sample)));
            all.push((format!("list{depth}clear{way}.png"), png_in(passes, 3, depth, size, &[(b"PLTE", few), (b"tRNS", vec![0, 128])], &sample)));
        }
        if depth >= 8 {
            all.push((format!("rgb{depth}{way}.png"), png_in(passes, 2, depth, size, &[], &sample)));
            all.push((format!("rgb{depth}key{way}.png"), png_in(passes, 2, depth, size, &[(b"tRNS", vec![0, 8, 0, 13, 0, 18])], &sample)));
            all.push((format!("through{depth}{way}.png"), png_in(passes, 4, depth, size, &[], &sample)));
            all.push((format!("rgba{depth}{way}.png"), png_in(passes, 6, depth, size, &[], &|x, y, c| if c == 3 { (x * 7) << (depth - 8) } else { sample(x, y, c) })));
        }
    } }
    let text: String = all.iter().map(|(name, _)| format!("![]({name})\n\n")).collect();
    let (document, _) = files::read(text.as_bytes()).unwrap();
    let load = |from: &str, most: usize| all.iter().find(|one| one.0 == from).map(|one| one.1[..most.min(one.1.len())].to_vec());
    let (out, pages, left) = made(&document, &load);
    assert!(left.is_empty(), "{left:?}");
    let told = Told::new(out);
    // A dot of a picture is three quarters of a point.
    let scale = 4.0 / 3.0;
    let mut seen = 0;
    for page in &told.book.pages {
        let drawn = String::from_utf8(told.book.file.unpacked(told.book.file.get(&page.dict, "Contents").stream().unwrap(), usize::MAX).data).unwrap();
        for line in drawn.lines().filter(|line| line.contains(" Do")) {
            let matrix: Vec<f64> = line.split(' ').filter_map(|part| part.parse().ok()).collect();
            let (name, data) = &all[seen];
            seen += 1;
            let own = picture::Picture::decode(data, 0xFF_FFFF, (4096, 4096), &mut || ()).unwrap();
            let turn = exif::read(data).turn;
            let (w, h) = turn.size((own.width, own.height));
            let way = turn.way((own.width, own.height));
            // The page is cut to the picture.
            let (left, foot) = (matrix[4] + matrix[0].min(0.0) + matrix[2].min(0.0), matrix[5] + matrix[1].min(0.0) + matrix[3].min(0.0));
            let shown = [left, foot, left + (matrix[0] + matrix[2]).abs(), foot + (matrix[1] + matrix[3]).abs()];
            assert!((shown[2] - left - w as f64 * 0.75).abs() < 0.02 && (shown[3] - foot - h as f64 * 0.75).abs() < 0.02, "{name}: {matrix:?}, not {w} by {h}");
            let page = pdf::pages::Page { shown, ..page.clone() };
            let (layer, lacking) = pdf::draw::page(&told.book.file, &page, scale, [0, 0, w as i32, h as i32], &mut Store::default(), &|| true);
            assert!(lacking.is_empty(), "{lacking:?}");
            let worst = (0..w * h).map(|i| {
                let (got, want) = (layer.pixels[i] & 0xFF_FFFF, own.dots[(way.first + (i % w) as isize * way.across + (i / w) as isize * way.down) as usize]);
                ([16, 8, 0].iter().map(|n| (got >> n & 255).abs_diff(want >> n & 255)).max().unwrap(), i, got, want)
            }).max().unwrap();
            // A WebP that is no exact one is a JPEG here: near to it on the whole (000-APP-0391).
            if webp::size(data).is_some() && webp::Pictures::open(data, 4096).unwrap().next().unwrap().is_some_and(|one| !one.exact()) {
                let far: u32 = (0..w * h).map(|i| [16, 8, 0].iter().map(|n| (layer.pixels[i] >> n & 255).abs_diff(own.dots[(way.first + (i % w) as isize * way.across + (i / w) as isize * way.down) as usize] >> n & 255)).sum::<u32>()).sum();
                assert!(far as usize <= 3 * 3 * w * h, "{name}: {}", far as f64 / (3 * w * h) as f64);
                continue;
            }
            assert!(worst.0 <= if data[1] == 0xD8 { 2 } else { 1 }, "{name}: {:06x}, not {:06x}, at {}, {}", worst.2, worst.3, worst.1 % w, worst.1 / w);
        }
    }
    assert_eq!(seen, all.len());
    assert!(pages > 2);
}

/// One that is stretched, cut, mirrored or turned is drawn so where it stands, and nothing of it is beside its room (000-APP-0386).
#[test]
fn pictures_are_drawn_as_they_are_posed() {
    let four = [0xE01010u32, 0x10B010, 0x1010E0, 0xE0D010];
    let file = png_of(2, 8, (40, 20), &[], &|x, y, c| (four[usize::from(x >= 20) + 2 * usize::from(y >= 10)] >> (16 - 8 * c) & 255) as usize);
    let load = |_: &str, most: usize| Some(file[..file.len().min(most)].to_vec());
    let own = pose::Pose::default();
    let [red, green, blue, yellow] = four;
    for (says, pose, seen) in [
        ("stretch=300%", pose::Pose { high: 3000, ..own }, four), ("mirrored", pose::Pose { mirrored: true, ..own }, [green, red, yellow, blue]), ("turn=90deg", pose::Pose { turn: 900, ..own }, four), ("turn=33deg", pose::Pose { turn: 330, ..own }, four),
        ("mirrored turn=200.5deg", pose::Pose { mirrored: true, turn: 2005, ..own }, [green, red, yellow, blue]), ("cut=50,0,0,0%", pose::Pose { cut: [500, 0, 0, 0], ..own }, [blue, yellow, blue, yellow]), ("cut=0,50,0,0% stretch=200% turn=315deg", pose::Pose { cut: [0, 500, 0, 0], high: 2000, turn: 3150, ..own }, [red, red, blue, blue]),
        ("cut=0,0,-100,-100%", pose::Pose { cut: [0, 0, -1000, -1000], ..own }, [0xFF_FFFF, red, 0xFF_FFFF, 0xFF_FFFF]), ("cut=0,0,-100,-100% mirrored turn=270deg", pose::Pose { cut: [0, 0, -1000, -1000], mirrored: true, turn: 2700, ..own }, [green, 0xFF_FFFF, 0xFF_FFFF, 0xFF_FFFF]),
    ] {
        let (out, pages, left) = made(&files::read(format!("---\nwrite: 2\n---\n\n![A cat](q.png){{width=40% {says}}}\n").as_bytes()).unwrap().0, &load);
        assert!(pages == 1 && left.is_empty(), "{left:?}");
        let mut told = Told::new(out);
        assert_eq!(told.elements(), "Document\n P {A cat}\n");
        let page = told.book.pages[0].clone();
        let (wide, high) = page.size();
        // Two dots are a point; it begins where the text does.
        let (across, down) = ((wide * 2.0) as i32, (high * 2.0) as i32);
        let (layer, lacking) = pdf::draw::page(&told.book.file, &page, 2.0, [0, 0, across, down], &mut Store::default(), &|| true);
        assert!(lacking.is_empty(), "{lacking:?}");
        let sides = { let ((w, h), wide) = (pose.shown((40, 20)), 0.4 * 165.0 / 25.4 * 144.0); (wide, wide * h / w) };
        let (w, h) = pose.around(sides);
        let (x, y) = (25.0 / 25.4 * 144.0, 20.0 / 25.4 * 144.0);
        let (sin, cos) = pose.sines();
        let dot = |x: f32, y: f32| layer.pixels[y as usize * across as usize + x as usize] & 0xFF_FFFF;
        let got = [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)].map(|(a, b)| { let by = if pose.cut[2] < 0 { 0.125 } else { 0.0 }; let (a, b) = ((a - by) * sides.0, (b - by) * sides.1); dot(x + w / 2.0 + a * cos - b * sin, y + h / 2.0 + a * sin + b * cos) });
        assert_eq!(got.map(|dot| format!("{dot:06x}")), seen.map(|dot| format!("{dot:06x}")), "{says}");
        let beside = (0..across * down).filter(|at| layer.pixels[*at as usize] & 0xFF_FFFF != 0xFF_FFFF).map(|at| ((at % across) as f32, (at / across) as f32)).find(|(a, b)| *a < x - 1.5 || *b < y - 1.5 || *a > x + w + 1.5 || *b > y + h + 1.5);
        assert_eq!(beside, None, "{says}: {w} by {h}");
    }
}

/// What a file has drawn is on the page as the file has it: its colours, how much of what is behind it is seen, its lines and their dashes;
/// who has the page read aloud hears of it (000-APP-0406).
#[test]
fn figures_are_drawn_as_they_are() {
    use figure::{Figure, Line, Part, Step, Tint, POINT};
    const RED: [u8; 3] = [0xE0, 0x10, 0x10];
    const BLUE: [u8; 3] = [0x10, 0x10, 0xE0];
    let through = |points: &[(i32, i32)], closed: bool| -> Vec<Step> { points.iter().enumerate().map(|(nth, &(x, y))| { let at = [x * POINT, y * POINT]; if nth == 0 { Step::Move(at) } else { Step::Line(at) } }).chain(closed.then_some(Step::Close)).collect() };
    let square = |x: i32| through(&[(x, 0), (x + 40, 0), (x + 40, 40), (x, 40)], true);
    let line = Line { tint: Tint::whole(BLUE), thick: 4 * POINT, dash: 0, round: false, sharp: true };
    // Two squares of 40 points over each other by a half, the second of which lets half through, and a line of dashes under them.
    let parts = vec![Part { steps: square(0), ground: Some(Tint::whole(RED)), line: None }, Part { steps: square(20), ground: Some(Tint { ink: BLUE, there: 128 }), line: None }, Part { steps: through(&[(0, 60), (100, 60)], false), ground: None, line: Some(Line { dash: 2, ..line }) }, Part { steps: through(&[(70, 5), (95, 5), (95, 35), (70, 35)], true), ground: Some(Tint::whole(RED)), line: Some(line) }];
    let own = Figure { wide: 100 * POINT, high: 64 * POINT, lower: 0, site: None, parts, inner: Vec::new(), whole: true };
    let begun = |figure: Figure| {
        let (mut document, _) = files::read(b"---\nwrite: 2\n---\n\nx\n").unwrap();
        let object = document.thing(Thing::Kept(Kept { what: "shapes".into(), words: String::new(), file: "<w:pict/>".into(), stands: Stands::Object, drawn: Some(std::rc::Rc::new(figure)) }));
        document.paragraphs[0].rich = Rich::default();
        document.paragraphs[0].rich.push(&OBJECT.to_string(), Look { object, ..Look::default() });
        document
    };
    // As large as it is, and one wider than the text, which is made smaller.
    let far = Figure { wide: 1000 * POINT, high: 640 * POINT, parts: own.parts.iter().cloned().map(|part| Part { steps: part.steps.iter().map(|step| match *step { Step::Move(p) => Step::Move(p.map(|n| n * 10)), Step::Line(p) => Step::Line(p.map(|n| n * 10)), step => step }).collect(), line: part.line.map(|line| Line { thick: line.thick * 10, ..line }), ..part }).collect(), ..own.clone() };
    for (figure, scale) in [(own.clone(), 1.0), (far, 165.0 / 25.4 * 72.0 / 100.0)] {
        let (out, pages, left) = made(&begun(figure), &|_, _| None);
        assert!(pages == 1 && left.is_empty(), "{left:?}");
        let mut told = Told::new(out);
        assert_eq!(told.elements(), "Document\n P {shapes}\n");
        let page = told.book.pages[0].clone();
        let (wide, high) = page.size();
        let (across, down) = ((wide * 2.0) as i32, (high * 2.0) as i32);
        let (layer, lacking) = pdf::draw::page(&told.book.file, &page, 2.0, [0, 0, across, down], &mut Store::default(), &|| true);
        assert!(lacking.is_empty(), "{lacking:?}");
        // It begins where the text does, at 25 and 20 mm.
        let dot = |x: f64, y: f64| format!("{:06x}", layer.pixels[((20.0 / 25.4 * 72.0 + y * scale) * 2.0) as usize * across as usize + ((25.0 / 25.4 * 72.0 + x * scale) * 2.0) as usize] & 0xFF_FFFF);
        for (x, y, is) in [(10.0, 20.0, "e01010"), (-2.0, 20.0, "ffffff"), (10.0, 42.0, "ffffff"), (65.0, 20.0, "ffffff"), (80.0, 20.0, "e01010"), (71.5, 20.0, "1010e0"), (68.5, 20.0, "1010e0"), (67.0, 20.0, "ffffff"), (69.0, 4.0, "1010e0")] { assert_eq!(dot(x, y), is, "{x} {y}"); }
        // Half of blue over white, and over red.
        let near = |x: f64, is: [u8; 3]| { let got = u32::from_str_radix(&dot(x, 20.0), 16).unwrap().to_be_bytes(); assert!(got[1..].iter().zip(is).all(|(a, b)| a.abs_diff(b) < 4), "{got:?} {is:?}"); };
        near(50.0, [0x87, 0x87, 0xEF]);
        near(30.0, [0x78, 0x10, 0x78]);
        // Dashes of 16 and gaps of 12.
        assert_eq!([4.0, 14.0, 20.0, 26.0, 30.0, 42.0, 46.0].map(|x| dot(x, 60.0) == "1010e0"), [true, true, false, false, true, true, false]);
        assert_eq!([57.0, 59.0, 61.0, 63.0].map(|y| dot(5.0, y) == "1010e0"), [false, true, true, false]);
    }
    // One that stands behind the words is drawn before them, and what is not whole is told.
    let mut document = begun(Figure { site: Some(site::Site { across: site::Across::At(200), down: site::Down::Lower(50), wrap: site::Wrap::Behind }), whole: false, ..own });
    document.paragraphs[0].rich.push("words", Look::default());
    let (out, _, left) = made(&document, &|_, _| None);
    assert_eq!(left, [("shapes".to_string(), 1)]);
    let mut told = Told::new(out);
    assert_eq!(told.elements(), "Document\n P {shapes}words\n");
    let page = told.book.pages[0].clone();
    let drawn = String::from_utf8(told.book.file.unpacked(told.book.file.get(&page.dict, "Contents").stream().unwrap(), usize::MAX).data).unwrap();
    assert!(drawn.find("f*").unwrap() < drawn.find("BT").unwrap() && drawn.contains("/T128 gs\n") && drawn.contains("[16 12] 0 d\n"), "{drawn}");
    // 45 mm from the sheet's edge.
    let at: Vec<f64> = drawn.lines().find(|line| line.ends_with(" cm") && line.starts_with("q 1 0 0 1 ")).unwrap().split(' ').filter_map(|part| part.parse().ok()).collect();
    assert!((at[4] - 45.0 / 25.4 * 72.0).abs() < 0.2, "{at:?}");
}

/// The words and the pictures in a figure are where it has them, and turned as it says; nothing in it is told beside the figure itself
/// (000-APP-0407).
#[test]
fn words_and_pictures_in_figures_are_drawn() {
    use figure::{Figure, Inner, Inside, Part, Step, Tint, Words, POINT};
    let (inner, _) = files::read(b"---\nwrite: 2\n---\n\nIt[^box-1]{align=right width=60mm lines=none room=1.3,2.5,1.3,2.5mm}\n\n[^box-1]: Said **in** a [shape](https://example.org/)\n").unwrap();
    let id = inner.things.iter().position(|thing| matches!(thing, Thing::Box(_))).unwrap() as u32 + 1;
    let (inner, blue) = (std::rc::Rc::new(inner), [0x10, 0x10, 0xE0]);
    let steps = |x: i32, y: i32, wide: i32, high: i32| { let at = |x: i32, y: i32| [x * POINT, y * POINT]; vec![Step::Move(at(x, y)), Step::Line(at(x + wide, y)), Step::Line(at(x + wide, y + high)), Step::Line(at(x, y + high)), Step::Close] };
    let words = |place: [i32; 4], turn: u16, ground: Option<[u8; 3]>| Inside::Words(Words { of: inner.clone(), id, place: place.map(|n| n * POINT), turn, long: false, ground });
    let picture = |place: [i32; 4], pose: pose::Pose| Inside::Picture { from: "p.png".into(), place: place.map(|n| n * POINT), pose };
    let figure = Figure {
        wide: 300 * POINT, high: 200 * POINT, lower: 0, site: None, whole: true, parts: vec![Part { steps: steps(0, 0, 150, 50), ground: Some(Tint::whole(blue)), line: None }, Part { steps: steps(0, 100, 20, 20), ground: Some(Tint::whole(blue)), line: None }],
        inner: vec![Inner { after: 1, what: words([0, 0, 150, 50], 0, Some(blue)) }, Inner { after: 1, what: picture([0, 100, 40, 20], pose::Pose::default()) }, Inner { after: 2, what: picture([200, 100, 40, 20], pose::Pose { turn: 900, ..Default::default() }) }, Inner { after: 2, what: words([200, 0, 100, 50], 900, None) }],
    };
    let (mut document, _) = files::read(b"---\nwrite: 2\n---\n\nx\n").unwrap();
    let object = document.thing(Thing::Kept(Kept { what: "shapes".into(), words: "Said in a shape".into(), file: "<w:pict/>".into(), stands: Stands::Object, drawn: Some(std::rc::Rc::new(figure)) }));
    document.paragraphs[0].rich = Rich::default();
    document.paragraphs[0].rich.push(&OBJECT.to_string(), Look { object, ..Look::default() });
    let cat = |_: &str, most: usize| Some(CAT[..CAT.len().min(most)].to_vec());
    let (out, pages, left) = made(&document, &cat);
    assert!(pages == 1 && left.is_empty(), "{left:?}");
    let mut told = Told::new(out);
    assert_eq!(told.elements(), "Document\n P {Said in a shape}\n");
    // The upright words are read as a line, as those of the text are.
    assert!(lines_of(&told.book, 0).iter().any(|line| line.1.contains("Said in a shape")), "{:?}", lines_of(&told.book, 0));
    let page = told.book.pages[0].clone();
    let drawn = String::from_utf8(told.book.file.unpacked(told.book.file.get(&page.dict, "Contents").stream().unwrap(), usize::MAX).data).unwrap();
    // What is of the figure is within its marks, and has none itself.
    let (from, to) = (drawn.find("/Figure").unwrap(), drawn.rfind("EMC").unwrap());
    assert!(drawn[from..to].matches("BDC").count() == 1 && !drawn[from..to].contains("BMC") && !drawn[from..to].contains("EMC") && drawn[from..to].matches(" Do").count() == 2, "{drawn}");
    assert_eq!(drawn.matches("q ").count() + drawn.matches("q\n").count(), drawn.matches("Q\n").count(), "{drawn}");
    let (wide, high) = page.size();
    let (across, down) = ((wide * 2.0) as i32, (high * 2.0) as i32);
    let (layer, lacking) = pdf::draw::page(&told.book.file, &page, 2.0, [0, 0, across, down], &mut Store::default(), &|| true);
    assert!(lacking.is_empty(), "{lacking:?}");
    // Which of the dots in a part of the figure are so, from the least to the most, in points.
    let spread = |[x, y, wide, high]: [i32; 4], of: &dyn Fn(u32) -> bool| {
        let at = |x: f64, y: f64| layer.pixels[((20.0 / 25.4 * 72.0 + y) * 2.0) as usize * across as usize + ((25.0 / 25.4 * 72.0 + x) * 2.0) as usize] & 0xFF_FFFF;
        let all: Vec<(i32, i32)> = (0..high * 2).flat_map(|b| (0..wide * 2).map(move |a| (a, b))).filter(|&(a, b)| of(at(f64::from(x) + f64::from(a) / 2.0 + 0.25, f64::from(y) + f64::from(b) / 2.0 + 0.25))).collect();
        [all.iter().map(|at| at.0).min(), all.iter().map(|at| at.1).min(), all.iter().map(|at| at.0).max(), all.iter().map(|at| at.1).max()].map(|n| n.map_or(-1, |n| n / 2))
    };
    // White ones on the dark ground, in one line at the top; the link after them is blue.
    let [left, top, right, low] = spread([1, 1, 148, 48], &|dot| dot >> 8 & 0xFF > 0x90);
    assert!((6..10).contains(&left) && (3..10).contains(&top) && (40..55).contains(&right) && low < 22, "{left} {top} {right} {low}");
    // The same words turned by a quarter around the middle of their place, 250 and 25: they go down from its upper end, at its right.
    let [a, b, c, d] = spread([200, -30, 100, 110], &|dot| dot >> 8 & 0xFF < 0x70 && dot & 0xFF < 0x90);
    assert!((d - b).abs_diff(right - left) < 3 && c - a < 12 && (60..75).contains(&c) && (8..18).contains(&b), "{a} {b} {c} {d}");
    // The upright picture under the second part, the turned one around the same middle.
    let picture = |place| spread(place, &|dot| dot != 0xFF_FFFF);
    let near = |got: [i32; 4], is: [i32; 4]| assert!(got.iter().zip(is).all(|(a, b)| a.abs_diff(b) <= 1), "{got:?} {is:?}");
    near(picture([-10, 90, 60, 40]), [10, 10, 49, 29]);
    near(picture([190, 80, 60, 60]), [20, 10, 39, 49]);
}

/// A metafile is in the file as the outlines that it has, so that it is sharp in any size; one whose dots turn what is under them is there
/// as dots.
#[test]
fn metafiles_are_outlines() {
    let (red, green) = (0xC8_141E, 0x00_A000);
    let mut plain = Wmf::new();
    plain.say(0x1E, &[]).say(0x416, &[500, 2000, 0, 0]).brush(0, green).pen(1, 5, 0, 0).say(0x418, &[1000, 2000, 0, 0]).say(0x127, &[-1]).brush(2, red).say(0x41B, &[1000, 2000, 500, 1000]);
    let mut turned = Emf::new();
    turned.bare().brush(1, 0xFF_FFFF ^ red).say(20, &[7]).say(43, &[500, 250, 1000, 500]);
    let mut clear = Emf::new();
    clear.bare().dots(114, 0x01FF_0000, [500, 250, 500, 250], (2, 2), &[0xFF00_0000 | red, 0x8000_0000, 0, 0xFF00_0000 | green]);
    for (nth, file) in [plain.file(), turned.file(), clear.file()].into_iter().enumerate() {
        let load = |_: &str, most: usize| Some(file[..file.len().min(most)].to_vec());
        let (out, pages, left) = made(&files::read(b"---\nwrite: 2\n---\n\n![A sign](a.wmf){width=100%}\n").unwrap().0, &load);
        assert!(pages == 1 && left.is_empty(), "{left:?}");
        let mut told = Told::new(out);
        assert_eq!(told.elements(), "Document\n P {A sign}\n");
        let (page, file) = (told.book.pages[0].clone(), &told.book.file);
        let list = file.get(page.resources.dict().unwrap(), "XObject");
        let (_, own) = list.dict().unwrap().0.iter().next().unwrap();
        let own = file.value(own).clone();
        let own = own.stream().unwrap();
        let kind = |name: &str| match file.get(&own.dict, name) { Value::Name(name) => String::from_utf8_lossy(&name).into_owned(), _ => String::new() };
        assert_eq!(kind("Subtype"), if nth == 1 { "Image" } else { "Form" }, "{nth}");
        if nth == 0 {
            let drawn = String::from_utf8(file.unpacked(own, usize::MAX).data).unwrap();
            assert!(drawn.contains(" c\n") && drawn.matches("W").count() >= 1 && drawn.contains(" rg"), "{drawn}");
        }
        // As our own reader of such files draws it.
        let (wide, high) = page.size();
        let (across, down) = ((wide * 2.0) as i32, (high * 2.0) as i32);
        let (layer, lacking) = pdf::draw::page(file, &page, 2.0, [0, 0, across, down], &mut Store::default(), &|| true);
        assert!(lacking.is_empty(), "{nth}: {lacking:?}");
        let (left, top, long) = (25.0 / 25.4 * 72.0, 20.0 / 25.4 * 72.0, 165.0 / 25.4 * 72.0);
        let at = |x: f64, y: f64| layer.pixels[((top + long / 2.0 * y) * 2.0) as usize * across as usize + ((left + long * x) * 2.0) as usize] & 0xFF_FFFF;
        let seen = [(0.25, 0.25), (0.02, 0.05), (0.25, 0.75), (0.75, 0.25), (0.6, 0.6), (0.9, 0.6), (0.6, 0.9), (0.9, 0.9)].map(|(x, y)| at(x, y));
        let white = 0xFF_FFFF;
        match nth {
            0 => assert_eq!(seen, [green, white, white, green, red, red, red, red]),
            1 => assert_eq!(seen, [white, white, white, white, red, red, red, red]),
            _ => { assert_eq!([seen[0], seen[4], seen[6], seen[7]], [white, red, white, green], "{seen:06x?}"); assert!((0x70..=0x90).contains(&(seen[5] & 0xFF)), "{seen:06x?}"); }
        }
    }
}

/// A picture behind the words is drawn before them, one over them after them; who has the page read aloud hears of it before its paragraph
/// (000-APP-0381).
#[test]
fn pictures_are_behind_the_words_or_over_them() {
    let cat = |_: &str, most: usize| Some(CAT[..CAT.len().min(most)].to_vec());
    for (wrap, first) in [("behind", true), ("over", false), ("both", false)] {
        let text = format!("---\nwrite: 2\n---\n\nBefore it ![A cat](p.png){{from-left=20mm lower=5mm wrap={wrap} width=30%}} and after it, some more words.\n");
        let (out, pages, left) = made(&files::read(text.as_bytes()).unwrap().0, &cat);
        assert!(pages == 1 && left.is_empty(), "{left:?}");
        let mut told = Told::new(out);
        let page = told.book.pages[0].clone();
        let drawn = String::from_utf8(told.book.file.unpacked(told.book.file.get(&page.dict, "Contents").stream().unwrap(), usize::MAX).data).unwrap();
        let (picture, words) = (drawn.find(" Do").unwrap(), drawn.find("BT").unwrap());
        assert!(wrap == "both" || (picture < words) == first, "{wrap}: {drawn}");
        assert_eq!(told.elements(), "Document\n P {A cat}Before it  and after it, some more words.\n", "{wrap}");
        // 45 mm from the sheet's edge, 30 % of 165 mm wide.
        let matrix: Vec<f64> = drawn.lines().find(|line| line.contains(" Do")).unwrap().split(' ').filter_map(|part| part.parse().ok()).collect();
        assert!((matrix[4] - 45.0 / 25.4 * 72.0).abs() < 0.2 && (matrix[0] - 0.3 * 165.0 / 25.4 * 72.0).abs() < 0.2, "{matrix:?}");
    }
}

/// Words shown as capitals, or as small ones (000-APP-0410): the letters of the page are capitals, the small ones are four fifths as
/// large, and a line under them goes on at one height.
#[test]
fn capitals_are_shown() {
    let text = "---\nwrite: 2\n---\n\nA [word]{.caps} and [Straße Ann]{.smallcaps .underline}.\n";
    let (out, _, left) = made(&files::read(text.as_bytes()).unwrap().0, &|_, _| None);
    assert!(left.is_empty(), "{left:?}");
    let mut told = Told::new(out);
    let page = told.book.pages[0].clone();
    let all = letters(&told.book.file, &page, &mut Store::default(), &|| true);
    let sizes: Vec<(char, i32)> = all.iter().filter(|letter| !letter.c.is_whitespace()).map(|letter| (letter.c, (letter.up.1.abs() * 10.0).round() as i32)).collect();
    let want: Vec<(char, i32)> = [("A", 110), ("WORD", 110), ("and", 110), ("S", 110), ("TRASSE", 88), ("A", 110), ("NN", 88), (".", 110)].iter().flat_map(|(words, size)| words.chars().map(|c| (c, *size))).collect();
    assert_eq!(sizes, want);
    assert!(all.iter().all(|letter| letter.at.1 == all[0].at.1));
    let drawn = String::from_utf8(told.book.file.unpacked(told.book.file.get(&page.dict, "Contents").stream().unwrap(), usize::MAX).data).unwrap();
    let lines: BTreeSet<Vec<&str>> = drawn.lines().filter(|line| line.contains(" re")).map(|line| { let all: Vec<&str> = line.split(' ').collect(); vec![all[1], all[3]] }).collect();
    assert_eq!(lines.len(), 1, "{drawn}");
    assert_eq!(told.elements(), "Document\n P A WORD and STRASSE ANN.\n");
}

/// Letters farther apart than their font has them stand so on the page, those after them as much farther on (000-APP-0422).
#[test]
fn letters_stand_apart() {
    let places = |text: &str| {
        let (out, _, left) = made(&files::read(format!("---\nwrite: 2\n---\n\n{text}\n").as_bytes()).unwrap().0, &|_, _| None);
        assert!(left.is_empty(), "{left:?}");
        let told = Told::new(out);
        letters(&told.book.file, &told.book.pages[0], &mut Store::default(), &|| true).iter().filter(|letter| !letter.c.is_whitespace()).map(|letter| (letter.c, letter.at.0)).collect::<Vec<_>>()
    };
    let plain = places("words end");
    for (says, apart) in [("3pt", 3.0), ("-0.5pt", -0.5), ("0.35pt", 0.35)] {
        let wide = places(&format!("[words]{{spacing={says}}} end"));
        assert_eq!(wide.len(), plain.len());
        for (nth, (a, b)) in plain.iter().zip(&wide).enumerate() { assert!(a.0 == b.0 && (b.1 - a.1 - apart * nth.min(5) as f32).abs() < 0.06, "{says}: {plain:?}\n{wide:?}"); }
    }
}

/// The same by the kind of a paragraph, whose number has it too (000-APP-0412); a picture among them is not underlined.
#[test]
fn capitals_of_a_kind_are_shown() {
    let text = "---\nwrite: 2\nwrite-heading-1: small-capitals=yes underlined=yes bold=no size=10pt number=\"Part %1\"\nwrite-body: size=10pt\n---\n\n# Ab ![x](a.png)[c]{.caps}\n\n{small-capitals=no underlined=no}\n# Ab\n\nAb\n";
    let document = files::read(text.as_bytes()).unwrap().0;
    assert_eq!(writing::write(&document).text, text);
    let (out, _, left) = made(&document, &|_, _| None);
    assert!(left.iter().all(|(what, _)| what.contains("picture")), "{left:?}");
    let told = Told::new(out);
    let page = told.book.pages[0].clone();
    let all = letters(&told.book.file, &page, &mut Store::default(), &|| true);
    let line = |nth: usize| -> Vec<(char, i32)> {
        let mut heights: Vec<i32> = all.iter().map(|letter| letter.at.1.round() as i32).collect();
        heights.dedup();
        all.iter().filter(|letter| letter.at.1.round() as i32 == heights[nth] && !letter.c.is_whitespace()).map(|letter| (letter.c, (letter.up.1.abs() * 10.0).round() as i32)).collect()
    };
    assert_eq!(line(0)[..6], [('P', 100), ('A', 80), ('R', 80), ('T', 80), ('1', 100), ('A', 100)]);
    assert!(line(0)[6] == ('B', 80) && line(0).last() == Some(&('C', 100)), "{:?}", line(0));
    assert_eq!((line(1), line(2)), ("Part2Ab".chars().map(|c| (c, 100)).collect(), vec![('A', 100), ('b', 100)]));
    let drawn = String::from_utf8(told.book.file.unpacked(told.book.file.get(&page.dict, "Contents").stream().unwrap(), usize::MAX).data).unwrap();
    assert!(drawn.lines().filter(|line| line.contains(" re")).count() > 0, "{drawn}");
}

/// Makes a PDF file of MIND_FILE, or of each file named in MIND_FILES into the directory MIND_TO.
#[test]
#[ignore]
fn turned() {
    let to = std::env::var("MIND_TO").unwrap();
    let one = std::env::var("MIND_FILE").ok();
    let all: Vec<String> = match &one { Some(path) => vec![path.clone()], None => std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().map(String::from).collect() };
    for path in all {
        let started = std::time::Instant::now();
        let bytes = std::fs::read(&path).unwrap();
        let Ok((mut document, _)) = files::read(&bytes) else { continue };
        if package::is(&bytes) { document.source.package = bytes; }
        let read = started.elapsed();
        let (out, pages, left) = made(&document, &beside(&path));
        let name = if one.is_some() { to.clone() } else { format!("{to}/{}.pdf", path.rsplit('/').next().unwrap()) };
        println!("{path}: {pages} pages, {} bytes, read in {read:?}, made in {:?}; {:?}", out.len(), started.elapsed() - read, left);
        if let Ok(words) = std::env::var("MIND_WORDS") { std::fs::write(format!("{words}/{}.txt", path.rsplit('/').next().unwrap()), words_of(&document, &beside(&path))).unwrap(); }
        std::fs::write(name, out).unwrap();
    }
}
