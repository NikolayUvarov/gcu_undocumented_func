//! The pages of a PDF file (ISO 32000-1, 7.7), what it tells of itself, its contents and the links on its pages (12.3, 12.5).
use super::file::{File, Refused};
use super::value::{Dict, Value};
use alloc::borrow::Cow;
use alloc::collections::BTreeSet;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// What a file may have.
const PAGES: usize = 100_000;
const ENTRIES: usize = 20_000;
const DEEPEST: usize = 64;
/// Links on one page.
const LINKS: usize = 4096;
/// Points of an inch: a page without a size is a letter's.
const LETTER: [f64; 4] = [0.0, 0.0, 612.0, 792.0];

/// A page: its dictionary, and what it has from those above it.
#[derive(Clone)]
pub struct Page {
    /// Its number as an object, 0 for one that is none.
    pub object: u32,
    pub dict: Rc<Dict>,
    pub resources: Value,
    /// What of it is shown, in points: left, bottom, right, top.
    pub shown: [f64; 4],
    /// Quarters of a turn to the right.
    pub turned: u8,
    /// Points that a unit of the page has.
    pub unit: f64,
}

impl Page {
    /// Its size in points as it is shown.
    pub fn size(&self) -> (f64, f64) {
        let [left, bottom, right, top] = self.shown;
        let (width, height) = ((right - left) * self.unit, (top - bottom) * self.unit);
        if self.turned % 2 == 1 { (height, width) } else { (width, height) }
    }
}

/// A line of the contents. `None`: it leads nowhere.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry { pub title: String, pub depth: usize, pub place: Option<Spot> }

/// A page by its order, and how high on it in its own units, if that is said.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot { pub page: usize, pub top: Option<f64> }

#[derive(Clone, Debug, PartialEq)]
pub enum Target { Spot(Spot), Outside(String) }

pub struct Document { pub file: File, pub pages: Vec<Page>, /** Objects of pages, and their order. */ order: Vec<(u32, usize)> }

#[derive(Clone)]
struct Above { resources: Value, media: Value, crop: Value, turned: Value }

impl Document {
    pub fn open(data: impl Into<Cow<'static, [u8]>>, password: &[u8]) -> Result<Self, Refused> {
        let file = File::open(data, password)?;
        let root = file.get(&file.trailer, "Root");
        let mut pages = Vec::new();
        let none = Above { resources: Value::Null, media: Value::Null, crop: Value::Null, turned: Value::Null };
        if let Some(root) = root.dict() { below(&file, root.get("Pages"), &none, &mut Vec::new(), &mut 0, &mut pages); }
        // A tree that is lost: whatever says it is a page, in the order of their numbers.
        if pages.is_empty() {
            for number in file.numbers() {
                let value = file.object(number);
                if value.dict().is_some_and(|dict| file.get(dict, "Type").is("Page")) && pages.len() < PAGES { page(&file, number, &value, &none, &mut pages); }
            }
        }
        if pages.is_empty() { return Err(Refused::Damaged); }
        let mut order: Vec<(u32, usize)> = pages.iter().enumerate().filter(|one| one.1.object != 0).map(|(nth, page)| (page.object, nth)).collect();
        order.sort_unstable();
        Ok(Self { file, pages, order })
    }

    fn root(&self) -> Value { self.file.get(&self.file.trailer, "Root") }

    /// What the file says of itself under a name: `Title`, `Author`.
    pub fn told(&self, name: &str) -> String {
        let info = self.file.get(&self.file.trailer, "Info");
        info.dict().and_then(|info| self.file.get(info, name).text().map(words)).unwrap_or_default()
    }

    pub fn contents(&self) -> Vec<Entry> {
        let root = self.root();
        let mut all = Vec::new();
        let outlines = root.dict().map(|root| self.file.get(root, "Outlines")).unwrap_or_default();
        if let Some(first) = outlines.dict().map(|outlines| outlines.get("First").clone()) { self.lines(first, 0, &mut BTreeSet::new(), &mut all); }
        all
    }

    fn lines(&self, first: Value, depth: usize, seen: &mut BTreeSet<u32>, all: &mut Vec<Entry>) {
        let mut next = first;
        while let Value::Object(number) = next {
            if all.len() >= ENTRIES || !seen.insert(number) { return; }
            let value = self.file.object(number);
            let Some(dict) = value.dict() else { return };
            let title = self.file.get(dict, "Title").text().map(words).unwrap_or_default();
            all.push(Entry { title: title.split_whitespace().collect::<Vec<_>>().join(" "), depth, place: match self.leads(dict) { Some(Target::Spot(spot)) => Some(spot), _ => None } });
            if depth < DEEPEST { self.lines(dict.get("First").clone(), depth + 1, seen, all); }
            next = dict.get("Next").clone();
        }
    }

    // Where a line of the contents or a link leads: by a destination, or by an action that only goes somewhere.
    fn leads(&self, dict: &Dict) -> Option<Target> {
        let place = self.file.get(dict, "Dest");
        if !place.is_null() { return self.spot(&place, 0).map(Target::Spot); }
        let action = self.file.get(dict, "A");
        let action = action.dict()?;
        match self.file.get(action, "S").name()? {
            b"GoTo" => self.spot(&self.file.get(action, "D"), 0).map(Target::Spot),
            b"URI" => self.file.get(action, "URI").text().map(|link| Target::Outside(words(link))),
            b"GoToR" => { let file = self.file.get(action, "F"); let file = file.dict().map(|dict| self.file.get(dict, "F")).unwrap_or(file); file.text().map(|name| Target::Outside(words(name))) }
            _ => None,
        }
    }

    fn spot(&self, place: &Value, deep: usize) -> Option<Spot> {
        if deep > 4 { return None; }
        match place {
            Value::List(list) => {
                let page = match list.first()? {
                    Value::Object(number) => self.order.binary_search_by_key(number, |one| one.0).ok().map(|at| self.order[at].1)?,
                    // Some writers give the page's order.
                    number => number.count().filter(|&nth| nth < self.pages.len())?,
                };
                let top = match list.get(1).and_then(Value::name) { Some(b"XYZ") => list.get(3), Some(b"FitH" | b"FitBH") => list.get(2), Some(b"FitR") => list.get(5), _ => None };
                Some(Spot { page, top: top.and_then(|top| self.file.value(top).number()) })
            }
            Value::Dict(dict) => self.spot(&self.file.get(dict, "D"), deep + 1),
            Value::Name(name) => { let root = self.root(); let all = self.file.get(root.dict()?, "Dests"); let found = self.file.get(all.dict()?, core::str::from_utf8(name).ok()?); self.spot(&found, deep + 1) }
            Value::Text(name) => {
                let root = self.root();
                let names = self.file.get(root.dict()?, "Names");
                let found = self.named(&names.dict()?.get("Dests").clone(), name, 0)?;
                self.spot(&found, deep + 1)
            }
            _ => None,
        }
    }

    // A name's value in a tree of names, whose parts tell the first and the last name in them.
    fn named(&self, tree: &Value, name: &[u8], deep: usize) -> Option<Value> {
        if deep > DEEPEST { return None; }
        let tree = self.file.value(tree);
        let tree = tree.dict()?;
        if let Some(two) = self.file.get(tree, "Limits").list().filter(|_| deep > 0) {
            if let [first, last] = two { if let (Some(first), Some(last)) = (self.file.value(first).text(), self.file.value(last).text()) { if name < first || name > last { return None; } } }
        }
        if let Some(names) = self.file.get(tree, "Names").list() { if let Some(two) = names.chunks_exact(2).find(|two| self.file.value(&two[0]).text() == Some(name)) { return Some(self.file.value(&two[1])); } }
        let kids = self.file.get(tree, "Kids");
        kids.list()?.iter().find_map(|kid| self.named(kid, name, deep + 1))
    }

    /// The links of a page: where on it, in its units, and where they lead.
    pub fn links(&self, page: usize) -> Vec<([f64; 4], Target)> {
        let Some(page) = self.pages.get(page) else { return Vec::new() };
        let notes = self.file.get(&page.dict, "Annots");
        notes.list().unwrap_or(&[]).iter().take(LINKS).filter_map(|note| {
            let note = self.file.value(note);
            let note = note.dict()?;
            if !self.file.get(note, "Subtype").is("Link") { return None; }
            Some((four(&self.file, &self.file.get(note, "Rect"))?, self.leads(note)?))
        }).collect()
    }
}

// The pages below a part of the tree, in their order.
fn below(file: &File, tree: &Value, above: &Above, path: &mut Vec<u32>, seen: &mut usize, pages: &mut Vec<Page>) {
    *seen += 1;
    if path.len() > DEEPEST || *seen > 2 * PAGES || pages.len() >= PAGES { return; }
    // A page may be there twice, but no part of the tree is below itself.
    let number = tree.object().unwrap_or(0);
    if number != 0 && path.contains(&number) { return; }
    let value = file.value(tree);
    let Some(dict) = value.dict() else { return };
    let kids = file.get(dict, "Kids");
    let Some(kids) = kids.list().filter(|_| !file.get(dict, "Type").is("Page")) else { if !file.get(dict, "Type").is("Pages") { page(file, number, &value, above, pages); } return };
    let here = inherited(file, dict, above);
    path.push(number);
    for kid in kids { below(file, kid, &here, path, seen, pages); }
    path.pop();
}

fn inherited(file: &File, dict: &Dict, above: &Above) -> Above {
    let of = |name: &str, above: &Value| { let own = dict.get(name); if file.value(own).is_null() { above.clone() } else { own.clone() } };
    Above { resources: of("Resources", &above.resources), media: of("MediaBox", &above.media), crop: of("CropBox", &above.crop), turned: of("Rotate", &above.turned) }
}

fn page(file: &File, object: u32, value: &Value, above: &Above, pages: &mut Vec<Page>) {
    let Some(dict) = value.dict() else { return };
    let all = inherited(file, dict, above);
    let media = four(file, &file.value(&all.media)).unwrap_or(LETTER);
    // What is cut of the page is within it.
    let crop = four(file, &file.value(&all.crop)).map(|c| [c[0].max(media[0]), c[1].max(media[1]), c[2].min(media[2]), c[3].min(media[3])]).filter(|c| c[2] > c[0] && c[3] > c[1]);
    let turned = (file.value(&all.turned).whole().unwrap_or(0).rem_euclid(360) / 90) as u8;
    let unit = file.get(dict, "UserUnit").number().filter(|&n| n > 0.0 && n <= 75_000.0).unwrap_or(1.0);
    pages.push(Page { object, dict: Rc::new(dict.clone()), resources: all.resources, shown: crop.unwrap_or(media), turned, unit });
}

/// A rectangle with its lesser corner first; none for one without a size.
pub fn four(file: &File, value: &Value) -> Option<[f64; 4]> {
    let list = value.list()?;
    let mut all = [0.0; 4];
    for (to, from) in all.iter_mut().zip(list.get(..4)?) { *to = file.value(from).number()?; }
    let [a, b, c, d] = all;
    Some([a.min(c), b.min(d), a.max(c), b.max(d)]).filter(|f| f[2] > f[0] && f[3] > f[1])
}

/// A text of the file for people: in UTF-16 or UTF-8 with a mark, or else in the format's own encoding (Annex D.3).
pub fn words(text: &[u8]) -> String {
    let wide = |big: bool| char::decode_utf16(text[2..].chunks_exact(2).map(|two| if big { u16::from_be_bytes([two[0], two[1]]) } else { u16::from_le_bytes([two[0], two[1]]) })).map(|c| c.unwrap_or('\u{FFFD}')).collect::<String>();
    let said = if text.starts_with(b"\xFE\xFF") { wide(true) } else if text.starts_with(b"\xFF\xFE") { wide(false) } else if text.starts_with(b"\xEF\xBB\xBF") { String::from_utf8_lossy(&text[3..]).into_owned() } else { text.iter().map(|&byte| plain(byte)).collect() };
    // An escape tells the language of what follows.
    let mut out = String::new();
    let mut within = false;
    for c in said.chars() { if c == '\u{1B}' { within = !within; } else if !within && !(c.is_control() && !matches!(c, '\n' | '\t' | '\r')) { out.push(c); } }
    out
}

fn plain(byte: u8) -> char {
    const LOW: [char; 8] = ['\u{2D8}', '\u{2C7}', '\u{2C6}', '\u{2D9}', '\u{2DD}', '\u{2DB}', '\u{2DA}', '\u{2DC}'];
    const HIGH: [char; 31] = ['•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚', '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž'];
    match byte { 0x18..=0x1F => LOW[byte as usize - 0x18], 0x80..=0x9E => HIGH[byte as usize - 0x80], 0xA0 => '€', _ => byte as char }
}
