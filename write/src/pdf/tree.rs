//! What the words of a PDF file's pages are (ISO 32000-1, 14.7 and 14.8): headings, paragraphs, lists, tables and pictures in
//! the document's order, for programs that read it aloud or copy it. No system calls: tested on the host by
//! tests/write_pdf_host.rs.
use super::drawing::tag_of;
use super::file::{words, File};
use crate::containers::List;
use crate::doc::*;
use crate::pages::flow::Of;
use crate::signs::Signs;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::numbers::Form;

/// What an element is made of.
#[derive(Clone, Copy)]
enum Kid { /** Marked words: the page, and which of its marks. */ Marked(u32, u32), /** What leads somewhere, and its page. */ Object(u32, u32), Element(u32) }

struct Figure { words: String, place: String, kids: Vec<Kid> }

#[derive(Default)]
pub struct Tree { /** Where the document's own links lead: the names of its places, and their paragraphs. */ pub places: BTreeMap<String, usize>, /** Where references lead, in the same way. */ pub named: BTreeMap<String, usize>, /** The elements of the pages' marks, a list for each page, and of what leads somewhere. */ parents: Vec<u32>, paragraphs: BTreeMap<usize, (u32, Vec<Kid>)>, links: BTreeMap<u32, (Id, Vec<Kid>)>, /** The lines of lists of contents: by the list's paragraph and the heading. */ entries: BTreeMap<(usize, usize), (u32, Vec<Kid>)>, figures: BTreeMap<u32, Figure>, signs: BTreeMap<Of, (u32, Vec<Kid>)> }

/// An element that is not whole yet.
struct Open { number: u32, says: String, kids: Vec<Kid> }

// An element as the file has it.
fn written(file: &mut File, number: u32, says: &str, parent: u32, kids: &[Kid]) -> Result<(), String> {
    let page = kids.iter().find_map(|kid| match kid { Kid::Marked(page, _) | Kid::Object(_, page) => Some(*page), Kid::Element(_) => None });
    let mut all = String::new();
    for kid in kids {
        if !all.is_empty() && !all.ends_with('>') { all.push(' '); }
        match kid {
            Kid::Marked(of, id) if Some(*of) == page => all.push_str(&format!("{id}")),
            Kid::Marked(of, id) => all.push_str(&format!("<</Type/MCR/Pg {of} 0 R/MCID {id}>>")),
            Kid::Object(object, of) => all.push_str(&format!("<</Type/OBJR/Pg {of} 0 R/Obj {object} 0 R>>")),
            Kid::Element(number) => all.push_str(&format!("{number} 0 R")),
        }
    }
    let page = page.map_or(String::new(), |page| format!("/Pg {page} 0 R"));
    file.object(number, &format!("<</S/{says}/P {parent} 0 R{page}/K[{all}]>>"))
}

// How a list begins its items, by the names there are for it (ISO 32000-1, 14.8).
fn listed(signs: Option<&Signs>, numbered: bool) -> &'static str {
    match (signs, numbered) {
        (None, true) => "Decimal",
        (None, false) => "Disc",
        (Some(signs), true) => match signs.form { Form::Decimal | Form::Zero => "Decimal", Form::Roman => "UpperRoman", Form::LowerRoman => "LowerRoman", Form::Letter => "UpperAlpha", Form::LowerLetter => "LowerAlpha", _ => "None" },
        (Some(signs), false) => match signs.text.text() { "•" | "●" => "Disc", "○" => "Circle", "▪" | "■" => "Square", _ => "None" },
    }
}

impl Tree {
    /// The place of an element among those that marks and links belong to.
    pub fn parent(&mut self, element: u32) -> usize { self.parents.push(element); self.parents.len() - 1 }

    fn part(&mut self, paragraph: usize, file: &mut File) -> &mut (u32, Vec<Kid>) { self.paragraphs.entry(paragraph).or_insert_with(|| (file.number(), Vec::new())) }
    pub fn paragraph(&mut self, paragraph: usize, file: &mut File) -> u32 { self.part(paragraph, file).0 }
    /// A link of a paragraph, which goes on over the ends of lines.
    pub fn link(&mut self, paragraph: usize, id: Id, file: &mut File) -> u32 {
        if let Some(&Kid::Element(last)) = self.part(paragraph, file).1.last() { if self.links.get(&last).is_some_and(|link| link.0 == id) { return last; } }
        let number = file.number();
        self.links.insert(number, (id, Vec::new()));
        self.part(paragraph, file).1.push(Kid::Element(number));
        number
    }
    /// Words of a paragraph, or of the link `element` in it.
    pub fn marks(&mut self, paragraph: usize, element: u32, page: u32, id: u32) {
        let kid = Kid::Marked(page, id);
        if let Some(link) = self.links.get_mut(&element) { link.1.push(kid); } else if let Some(part) = self.paragraphs.get_mut(&paragraph) { part.1.push(kid); }
    }
    /// What on a page leads where a link does; gives its place among all that belong to elements.
    pub fn leads(&mut self, paragraph: usize, id: Id, page: u32, object: u32, file: &mut File) -> usize {
        let number = self.link(paragraph, id, file);
        if let Some(link) = self.links.get_mut(&number) { link.1.push(Kid::Object(object, page)); }
        self.parent(number)
    }
    /// The link that a line of a list of contents is.
    pub fn entry(&mut self, paragraph: usize, head: usize, file: &mut File) -> u32 { self.entries.entry((paragraph, head)).or_insert_with(|| (file.number(), Vec::new())).0 }
    pub fn marks_entry(&mut self, paragraph: usize, head: usize, page: u32, id: u32) { if let Some(entry) = self.entries.get_mut(&(paragraph, head)) { entry.1.push(Kid::Marked(page, id)); } }
    pub fn leads_entry(&mut self, paragraph: usize, head: usize, page: u32, object: u32, file: &mut File) -> usize {
        let number = self.entry(paragraph, head, file);
        if let Some(entry) = self.entries.get_mut(&(paragraph, head)) { entry.1.push(Kid::Object(object, page)); }
        self.parent(number)
    }
    // The lines of a list of contents, after its title.
    fn listed(&mut self, all: &mut Vec<Open>, paragraph: usize, file: &mut File) -> Result<(), String> {
        let mut rest = self.entries.split_off(&(paragraph, 0));
        let mut next = rest.split_off(&(paragraph + 1, 0));
        self.entries.append(&mut next);
        if rest.is_empty() { return Ok(()); }
        self.open(all, String::from("TOC"), file);
        for (number, kids) in rest.into_values() {
            self.open(all, String::from("TOCI"), file);
            self.open(all, String::from("Reference"), file);
            let of = all.last_mut().map_or(0, |open| { open.kids.push(Kid::Element(number)); open.number });
            written(file, number, "Link", of, &kids)?;
            self.close(all, file)?;
            self.close(all, file)?;
        }
        self.close(all, file)
    }
    pub fn figure(&mut self, paragraph: usize, words: &str, place: &str, file: &mut File) -> u32 {
        let number = file.number();
        self.figures.insert(number, Figure { words: words.into(), place: place.into(), kids: Vec::new() });
        self.part(paragraph, file).1.push(Kid::Element(number));
        number
    }
    pub fn marks_figure(&mut self, element: u32, page: u32, id: u32) { if let Some(figure) = self.figures.get_mut(&element) { figure.kids.push(Kid::Marked(page, id)); } }
    /// What an item or a note begins with.
    pub fn sign(&mut self, of: Of, file: &mut File) -> u32 { self.signs.entry(of).or_insert_with(|| (file.number(), Vec::new())).0 }
    pub fn marks_sign(&mut self, of: Of, page: u32, id: u32) { if let Some(sign) = self.signs.get_mut(&of) { sign.1.push(Kid::Marked(page, id)); } }

    fn open(&mut self, all: &mut Vec<Open>, says: String, file: &mut File) { all.push(Open { number: file.number(), says, kids: Vec::new() }); }
    fn close(&mut self, all: &mut Vec<Open>, file: &mut File) -> Result<(), String> {
        let Some(one) = all.pop() else { return Ok(()) };
        let parent = match all.last_mut() { Some(parent) => { parent.kids.push(Kid::Element(one.number)); parent.number } None => 0 };
        written(file, one.number, &one.says, parent, &one.kids)
    }
    fn labelled(&mut self, all: &mut [Open], of: Of, file: &mut File) -> Result<(), String> {
        let (Some((number, kids)), Some(parent)) = (self.signs.remove(&of), all.last_mut()) else { return Ok(()) };
        parent.kids.push(Kid::Element(number));
        written(file, number, "Lbl", parent.number, &kids)
    }

    /// Writes all of it; gives its root.
    pub fn write(mut self, document: &Document, file: &mut File) -> Result<u32, String> {
        let root = file.number();
        // What is open: the document, then for each container its elements.
        let mut all: Vec<Open> = Vec::new();
        self.open(&mut all, String::from("Document"), file);
        let whole = all[0].number;
        let mut frames: Vec<(Frame, usize)> = Vec::new();
        // What stands in the margins is no part of the text; a box is read before the paragraph that calls it, among what that stands in.
        let mut boxes: BTreeMap<usize, Vec<core::ops::Range<usize>>> = BTreeMap::new();
        let mut shown: Vec<_> = crate::boxes::shown(document).into_values().collect();
        shown.sort_by_key(|own| own.at);
        for own in shown { boxes.entry(own.paragraph).or_default().push(own.range); }
        let paragraphs = &document.paragraphs;
        let order = paragraphs.iter().enumerate().filter(|(_, p)| crate::ends::of(p).is_none() && crate::boxes::of(p).is_none()).flat_map(|(nth, p)| {
            let own = boxes.get(&nth).into_iter().flatten().flat_map(|range| range.clone()).map(|of| (of, [&p.within[..], &paragraphs[of].within[..]].concat()));
            own.chain(core::iter::once((nth, p.within.clone()))).collect::<Vec<(usize, Vec<Frame>)>>()
        });
        for (nth, within) in order {
            let paragraph = &paragraphs[nth];
            let before: Vec<Frame> = frames.iter().map(|frame| frame.0).collect();
            let same = shared(&before, &within);
            while frames.len() > same {
                let Some((frame, mut count)) = frames.pop() else { break };
                // A list or a table goes on with another item or cell.
                let next = within.get(same).filter(|next| frames.len() == same && next.akin(&frame));
                let stays = match (frame, next) { (Frame::Item(_), Some(_)) => 1, (Frame::Cell(a), Some(Frame::Cell(b))) => 1 + usize::from(a.row == b.row), _ => 0 };
                while count > stays { self.close(&mut all, file)?; count -= 1; }
                if stays > 0 { frames.push((frame, stays)); break; }
            }
            for depth in same..within.len() {
                let frame = within[depth];
                let open = frames.get(depth).map_or(0, |frame| frame.1);
                frames.truncate(depth);
                let first = all.len() - open;
                match frame {
                    Frame::Quote(_) => self.open(&mut all, String::from("BlockQuote"), file),
                    Frame::Box(_) => self.open(&mut all, String::from("Div"), file),
                    Frame::End(_) => {}
                    Frame::Note(id) => { self.open(&mut all, String::from("Note"), file); self.labelled(&mut all, Of::Note(id), file)?; }
                    Frame::Item(item) => {
                        if open == 0 { self.open(&mut all, format!("L/A<</O/List/ListNumbering/{}>>", listed(document.signs(item.signs).filter(|_| item.ticked.is_none()), List::of(&item) == List::Numbers)), file); }
                        self.open(&mut all, String::from("LI"), file);
                        self.labelled(&mut all, Of::Item(item.item), file)?;
                        self.open(&mut all, String::from("LBody"), file);
                    }
                    Frame::Cell(cell) => {
                        if open == 0 { self.open(&mut all, String::from("Table"), file); }
                        if open < 2 { self.open(&mut all, String::from("TR"), file); }
                        let mut says = String::from(if cell.head { "TH/A<</O/Table/Scope/Column" } else { "TD" });
                        if cell.across > 1 || cell.down > 1 {
                            if !cell.head { says.push_str("/A<</O/Table"); }
                            if cell.across > 1 { says.push_str(&format!("/ColSpan {}", cell.across)); }
                            if cell.down > 1 { says.push_str(&format!("/RowSpan {}", cell.down)); }
                        }
                        if says.len() > 2 { says.push_str(">>"); }
                        self.open(&mut all, says, file);
                    }
                }
                frames.push((frame, all.len() - first));
            }
            let Some((number, kids)) = self.paragraphs.remove(&nth) else { self.listed(&mut all, nth, file)?; continue };
            for kid in &kids {
                let Kid::Element(element) = *kid else { continue };
                if let Some((_, kids)) = self.links.remove(&element) { written(file, element, "Link", number, &kids)?; }
                if let Some(figure) = self.figures.remove(&element) { written(file, element, &format!("Figure/Alt{}/A<</O/Layout/BBox[{}]>>", words(&figure.words), figure.place), number, &figure.kids)?; }
            }
            let parent = all.last_mut().map_or(whole, |open| { open.kids.push(Kid::Element(number)); open.number });
            let tag = tag_of(paragraph.kind);
            written(file, number, if tag == "Code" { "Code/A<</O/Layout/Placement/Block>>" } else { tag }, parent, &kids)?;
            self.listed(&mut all, nth, file)?;
        }
        while all.len() > 1 { self.close(&mut all, file)?; }
        let Some(open) = all.pop() else { return Ok(root) };
        written(file, open.number, &open.says, root, &open.kids)?;
        let mut parents = String::new();
        for (nth, element) in self.parents.iter().enumerate() { parents.push_str(&format!("{nth} {element} 0 R ")); }
        file.object(root, &format!("<</Type/StructTreeRoot/K {whole} 0 R/RoleMap<</Title/P>>/ParentTree<</Nums[{}]>>/ParentTreeNextKey {}>>", parents.trim_end(), self.parents.len()))?;
        Ok(root)
    }
}
