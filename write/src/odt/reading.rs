//! An OpenDocument text read (258-APP-0341). What a document here has no place for is kept as the file has it, or is told of
//! the block it stands in: that block stays as it is while nobody changes it.
use super::blank::SPACES;
use super::styles::{Dress, Family, Styles};
use super::{address, DOCUMENT};
use crate::comments::COMMENT;
use crate::doc::*;
use crate::office::xml::{attributes, put, text as written, usual, value};
use crate::office::{boxed, narrowed, spaced, Has, Says, LARGEST};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::package::{owned, said, Files};
use mind::xml::{local, unescape, Event, Reader as Xml, Tag};

type Done<T = ()> = Result<T, &'static str>;
const DAMAGED: &str = "the file is damaged";
/// How deep containers, and words in words, stand in each other at most.
const DEEP: usize = 60;
/// How many cells a table has at most, with what stands in those that are repeated.
const CELLS: usize = 200_000;
/// How much is told of the words in something kept.
const SHORT: usize = 60;

/// The document in a file's bytes, without the file itself.
pub fn read(bytes: &[u8]) -> Result<Document, &'static str> {
    let files = Files::open(bytes, LARGEST, "this is no whole .odt file")?;
    if let Some(kind) = files.read("mimetype")?.filter(|kind| !kind.trim_ascii().starts_with(DOCUMENT.as_bytes())) {
        return Err(if kind.starts_with(b"application/vnd.oasis.opendocument.spreadsheet") { "this is a workbook, which calc opens" } else { "this is a file of another kind than a text" });
    }
    let manifest = text(files.read("META-INF/manifest.xml")?.unwrap_or_default())?;
    if manifest.contains("encryption-data") { return Err("the file is locked with a password"); }
    let content = usual(text(files.read("content.xml")?.ok_or("this is no .odt file")?)?, &SPACES);
    let named = usual(text(files.read("styles.xml")?.unwrap_or_default())?, &SPACES);
    let mut document = parsed(content, &named, &manifest, &|name| files.has(name))?;
    super::remarks::gather(&mut document);
    if files.archive.entries().any(|entry| entry.name.starts_with("Basic/") || entry.name.starts_with("Scripts/")) { leave(&mut document.source.beside, "programs of its own"); }
    Ok(document)
}

/// The document in the parts of a package.
pub fn parsed(content: String, named: &str, manifest: &str, has: Has) -> Result<Document, &'static str> {
    let mut styles = Styles::default();
    styles.read(named, false);
    styles.read(&content, true);
    let mut reader = Reader {
        xml: Xml::new(content.as_bytes()), text: &content, styles: &styles, has, document: Document::default(), within: Vec::new(), notes: Vec::new(), rich: Rich::default(), gap: true,
        met: BTreeMap::new(), dresses: BTreeMap::new(), kinds: kinds(manifest), numbered: BTreeMap::new(), quote: None, code: false, coded: false, note: false, fragile: Vec::new(), odd: 0,
    };
    reader.whole()?;
    let Reader { mut document, notes, odd, .. } = reader;
    document.paragraphs.extend(notes);
    if document.paragraphs.is_empty() { document.paragraphs.push(Paragraph::default()); }
    let mut beside = beside(named, core::mem::take(&mut document.source.beside));
    if odd > 0 { beside.push(("paragraphs with fonts, sizes or margins of their own".into(), odd)); }
    (document.source.format, document.source.beside, document.source.text) = (Format::Odt, beside, content);
    Ok(document)
}

fn text(mut bytes: Vec<u8>) -> Done<String> {
    if bytes.starts_with(b"\xEF\xBB\xBF") { bytes.drain(..3); }
    String::from_utf8(bytes).map_err(|_| "the file is in another encoding than UTF-8")
}

/// What the parts of the package are, by their names.
fn kinds(manifest: &str) -> BTreeMap<String, String> {
    let (mut all, mut xml) = (BTreeMap::new(), Xml::new(manifest.as_bytes()));
    while let Some(event) = xml.next() { if let Event::Start(tag) = event { if local(tag.name) == b"file-entry" { all.insert(String::from(owned(&tag, "full-path").trim_end_matches('/')), owned(&tag, "media-type")); } } }
    all
}

/// What the file has beside its text.
fn beside(named: &str, mut left: Left) -> Left {
    let (mut xml, mut master) = (Xml::new(named.as_bytes()), false);
    while let Some(event) = xml.next() {
        match event {
            Event::Start(tag) => match local(tag.name) { b"master-styles" => master = true, b"header" | b"footer" | b"header-left" | b"footer-left" | b"header-first" | b"footer-first" if master && !tag.empty => leave(&mut left, "headers and footers of pages"), _ => {} },
            Event::End(name) if local(name) == b"master-styles" => break,
            _ => {}
        }
    }
    left
}

/// How words look where the reader is: `names` are the styles around them.
#[derive(Clone, Default)]
struct Pen { says: Says, names: String, link: Id }

struct Reader<'a> {
    xml: Xml<'a>,
    text: &'a str,
    styles: &'a Styles,
    has: Has<'a>,
    document: Document,
    /// The containers around, the paragraphs of the notes met, and the words of the paragraph that is being read.
    within: Vec<Frame>,
    notes: Vec<Paragraph>,
    rich: Rich,
    /// A space here is one with the one before it.
    gap: bool,
    /// Styles by their names, and what they make of a paragraph.
    met: BTreeMap<String, Id>,
    dresses: BTreeMap<String, Dress>,
    kinds: BTreeMap<String, String>,
    /// The last number of the lists with a style, by its name and the level, and of the lists with a name of their own.
    numbered: BTreeMap<(String, usize), u32>,
    /// The quote the paragraph before stood in; whether it was a program's text that may go on, and the one before a block so.
    quote: Option<Id>,
    code: bool,
    coded: bool,
    /// A note is being read: those in it have none.
    note: bool,
    fragile: Vec<String>,
    /// Paragraphs with something of their own that has no place here.
    odd: usize,
}

fn number<T: core::str::FromStr>(tag: &Tag, name: &str) -> Option<T> { said(tag, name)?.trim().parse().ok() }

impl<'a> Reader<'a> {
    // --- The document ---

    fn whole(&mut self) -> Done {
        loop {
            match self.xml.next() { Some(Event::Start(tag)) if tag.name.starts_with(b"office:") && local(tag.name) == b"text" => { if tag.empty { return Err("this is no .odt file"); } break; } Some(_) => {} None => return Err("this is no .odt file") }
        }
        let mut sections = 0;
        loop {
            let first = self.document.paragraphs.len();
            let event = self.xml.next().ok_or(DAMAGED)?;
            let from = self.xml.start;
            match event {
                Event::Start(tag) => match local(tag.name) {
                    b"soft-page-break" => { self.skip(tag)?; continue; }
                    b"forms" | b"tracked-changes" | b"variable-decls" | b"sequence-decls" | b"user-field-decls" | b"dde-connection-decls" | b"calculation-settings" | b"content-validations" | b"label-ranges" | b"named-expressions" | b"database-ranges" | b"alphabetical-index-auto-mark-file" => {
                        if local(tag.name) == b"tracked-changes" && !tag.empty { leave(&mut self.document.source.beside, "tracked changes"); }
                        let range = self.skip(tag)?;
                        self.document.source.ahead.push(range);
                        continue;
                    }
                    b"section" if !tag.empty => { sections += 1; self.alone("section", owned(&tag, "name"), from..self.xml.at()); }
                    _ => self.element(tag, 0)?,
                },
                Event::End(name) if local(name) == b"section" && sections > 0 => { sections -= 1; self.alone("end of the section", String::new(), from..self.xml.at()); }
                Event::End(name) if local(name) == b"text" && sections == 0 => break,
                Event::End(_) => return Err(DAMAGED),
                _ => continue,
            }
            self.block(first, from..self.xml.at());
        }
        if self.xml.damaged > 0 { return Err(DAMAGED); }
        Ok(())
    }

    // The paragraphs from `first` on were read of one block; those of its notes come after them.
    fn block(&mut self, first: usize, bytes: core::ops::Range<usize>) {
        let blocks = &mut self.document.source.blocks;
        // A line more of a program's text.
        if self.document.paragraphs.len() == first && core::mem::take(&mut self.coded) { if let Some(last) = blocks.last_mut() { last.bytes.end = bytes.end; last.whole.end = bytes.end; } } else {
            self.coded = false;
            let block = blocks.len();
            let mine = self.document.paragraphs[first..].iter_mut().chain(self.notes.iter_mut().rev().take_while(|p| p.origin.is_none()).collect::<Vec<_>>().into_iter().rev());
            let mut count = 0;
            for (nth, paragraph) in mine.enumerate() { paragraph.origin = Some(Origin { block, nth }); count = nth + 1; }
            blocks.push(Block { whole: bytes.clone(), bytes, paragraphs: count, bullet: 0 });
        }
        let block = self.document.source.blocks.len() - 1;
        self.document.source.fragile.extend(self.fragile.drain(..).map(|what| (block, what)));
    }

    // Past the element that begins with a tag, to its end; the bytes it takes.
    fn skip(&mut self, tag: Tag<'a>) -> Done<core::ops::Range<usize>> {
        let from = self.xml.start;
        if tag.empty { return Ok(from..self.xml.at()); }
        let mut open = alloc::vec![tag.name];
        while let Some(&last) = open.last() {
            match self.xml.next().ok_or(DAMAGED)? { Event::Start(tag) => if !tag.empty { open.push(tag.name); }, Event::End(name) => if name == last { open.pop(); } else { return Err(DAMAGED); }, _ => {} }
        }
        Ok(from..self.xml.at())
    }

    fn style(&mut self, name: &str) -> Id {
        if name.is_empty() { return 0; }
        if let Some(&id) = self.met.get(name) { return id; }
        let id = self.document.thing(Thing::Style(name.into()));
        self.met.insert(name.into(), id);
        id
    }
    fn dress(&mut self, name: &str) -> Dress {
        if let Some(dress) = self.dresses.get(name) { return *dress; }
        let dress = self.styles.dress(name);
        self.dresses.insert(name.into(), dress);
        dress
    }
    fn fragile(&mut self, what: &str) { self.fragile.push(what.into()); }

    fn add(&mut self, paragraph: Paragraph) { (self.quote, self.code) = (None, false); self.to().push(paragraph); }
    // Where paragraphs go: a note's stand at the end of the document.
    fn to(&mut self) -> &mut Vec<Paragraph> { if self.note { &mut self.notes } else { &mut self.document.paragraphs } }

    // Something that stands between paragraphs, kept as it is.
    fn alone(&mut self, what: &str, words: String, bytes: core::ops::Range<usize>) {
        let id = self.document.thing(Thing::Kept(Kept { what: what.into(), words, file: self.text[bytes].into(), stands: Stands::Block }));
        let mut rich = Rich::default();
        rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object: id, ..Look::default() });
        let within = self.within.clone();
        self.add(Paragraph { kind: Kind::Kept, rich, within, ..Paragraph::default() });
    }

    // --- Blocks ---

    /// What stands in an element until its end.
    fn content(&mut self, name: &'a [u8], deep: usize) -> Done {
        if deep > DEEP { return Err("the file is nested too deep"); }
        loop {
            match self.xml.next().ok_or(DAMAGED)? { Event::Start(tag) => self.element(tag, deep + 1)?, Event::End(end) => return if end == name { Ok(()) } else { Err(DAMAGED) }, _ => {} }
        }
    }

    fn element(&mut self, tag: Tag<'a>, deep: usize) -> Done {
        match local(tag.name) {
            b"p" | b"h" => return self.paragraph(tag, deep),
            b"list" => { (self.quote, self.code) = (None, false); return self.list(tag, "", 0, deep); }
            b"table" => { (self.quote, self.code) = (None, false); return self.table(tag, deep); }
            b"soft-page-break" => return self.skip(tag).map(drop),
            b"section" if !tag.empty => {
                self.alone("section", owned(&tag, "name"), self.xml.start..self.xml.at());
                self.content(tag.name, deep)?;
                self.alone("end of the section", String::new(), self.xml.start..self.xml.at());
                return Ok(());
            }
            _ => {}
        }
        let what = match local(tag.name) {
            b"table-of-content" => "contents",
            b"illustration-index" | b"table-index" | b"object-index" | b"user-index" | b"alphabetical-index" => "index",
            b"bibliography" => "bibliography",
            b"change" | b"change-start" | b"change-end" => "change",
            other => shape(other).unwrap_or("something else"),
        };
        let bytes = self.skip(tag)?;
        let words = short(&self.text[bytes.clone()]);
        self.alone(what, words, bytes);
        Ok(())
    }

    fn paragraph(&mut self, tag: Tag<'a>, deep: usize) -> Done {
        let name = owned(&tag, "style-name");
        let mut dress = self.dress(&name);
        if local(tag.name) == b"h" {
            let level = number(&tag, "outline-level").unwrap_or(1u8).max(1);
            (dress.kind, dress.quote) = (Kind::Heading(level.min(6)), false);
            if level > 6 || ["restart-numbering", "start-value", "is-list-header"].iter().any(|name| said(&tag, name).is_some()) { self.fragile("levels and numbers of headings"); }
        }
        let face = self.style(&name);
        self.odd += usize::from(self.styles.more(Family::Paragraph, &name));
        // A note in it has words of its own.
        let (rich, gap) = (core::mem::take(&mut self.rich), core::mem::replace(&mut self.gap, true));
        let (quote, code) = (self.quote, self.code);
        if !tag.empty { self.words(tag.name, &Pen { says: dress.says, ..Pen::default() }, deep + 1)?; }
        let mut words = core::mem::replace(&mut self.rich, rich);
        self.gap = gap;
        let align = if matches!(dress.kind, Kind::Code | Kind::Rule) { Align::Own } else { dress.align };
        let within = self.within.clone();
        if dress.kind == Kind::Rule && !words.text.is_empty() { dress.kind = Kind::Body; }
        if dress.kind == Kind::Code {
            if words.runs.iter().any(|run| run.look.object != 0 || run.look.link != 0 || !run.look.plain()) { self.fragile("looks and objects in a program's text"); }
            let line: String = words.text.chars().filter(|c| *c != OBJECT).map(|c| if c == HARD { '\n' } else { c }).collect();
            let more = code && !dress.page;
            let to = self.to();
            match to.last_mut().filter(|last| more && last.within == within) {
                Some(last) => { last.rich.text.push('\n'); last.rich.text.push_str(&line); let len = last.rich.text.len(); last.rich.runs = alloc::vec![Run { len, look: Look::default() }]; self.coded = true; }
                None => to.push(Paragraph { kind: Kind::Code, rich: Rich::plain(&line), within, page: dress.page, face, ..Paragraph::default() }),
            }
            (self.quote, self.code) = (None, !dress.ends);
            return Ok(());
        }
        let mut within = within;
        self.code = false;
        self.quote = None;
        if dress.quote && dress.kind == Kind::Body {
            let id = quote.unwrap_or_else(|| self.document.number());
            within.push(Frame::Quote(id));
            self.quote = Some(id);
        }
        // Words in a heading of a table's column say so.
        if words.text.is_empty() { words.runs.clear(); }
        self.to().push(Paragraph { kind: dress.kind, rich: words, within, align, page: dress.page, face, ..Paragraph::default() });
        Ok(())
    }

    // --- Lists ---

    fn list(&mut self, tag: Tag<'a>, around: &str, level: usize, deep: usize) -> Done {
        if deep > DEEP { return Err("the file is nested too deep"); }
        if tag.empty { return Ok(()); }
        let own = owned(&tag, "style-name");
        let style = String::from(if own.is_empty() { around } else { &own });
        let of = |styles: &Styles, name: &str| styles.list(name).and_then(|levels| levels.get(level).or(levels.last())).copied();
        let signed = of(self.styles, &style);
        let mut list = self.document.number();
        self.document.containers.insert(list, String::from(written(&attributes(&tag)).trim_start()));
        let goes = said(&tag, "continue-numbering") == Some("true") || said(&tag, "continue-list").is_some();
        let before = said(&tag, "continue-list").and_then(|name| self.numbered.get(&(format!("#{name}"), 0))).or(self.numbered.get(&(style.clone(), level))).copied();
        let mut next = signed.filter(|level| level.numbered).map(|level| if goes { before.map_or(level.start, |last| last.saturating_add(1)) } else { level.start });
        let mut from = next;
        let name = owned(&tag, "id");
        let first = self.to().len();
        let mut lists = alloc::vec![list];
        // The style its items have now.
        let mut now = style.clone();
        loop {
            match self.xml.next().ok_or(DAMAGED)? {
                Event::Start(item) if matches!(local(item.name), b"list-item" | b"list-header") => {
                    if local(item.name) == b"list-header" { self.fragile("paragraphs of a list without a sign"); }
                    // So do signs of its own.
                    let wanted = said(&item, "style-override").filter(|name| !name.is_empty()).map_or(style.clone(), String::from);
                    if wanted != now {
                        next = of(self.styles, &wanted).filter(|level| level.numbered).map(|level| level.start);
                        from = next;
                        if self.to().len() > first { list = self.document.number(); lists.push(list); }
                        let mut own = attributes(&tag);
                        put(&mut own, "text:style-name", &wanted);
                        self.document.containers.insert(list, String::from(written(&own).trim_start()));
                        now = wanted;
                    }
                    // A number of its own begins another list.
                    if let Some(start) = number::<u32>(&item, "start-value").filter(|_| next.is_some()) {
                        if next != from { list = self.document.number(); lists.push(list); let said = self.document.containers[&lists[lists.len() - 2]].clone(); self.document.containers.insert(list, said); }
                        (next, from) = (Some(start), Some(start));
                    }
                    let id = self.document.number();
                    self.within.push(Frame::Item(Item { list, item: id, from, loose: false, ticked: None }));
                    let begins = self.to().len();
                    if !item.empty { self.items(item.name, &style, level, deep + 1)?; }
                    if self.to().len() == begins { let within = self.within.clone(); self.add(Paragraph { within, ..Paragraph::default() }); }
                    self.within.pop();
                    if let Some(next) = &mut next { *next = next.saturating_add(1); }
                }
                Event::Start(other) => { self.fragile("something else in a list"); self.skip(other)?; }
                Event::End(end) => if end == tag.name { break; } else { return Err(DAMAGED); },
                _ => {}
            }
            (self.quote, self.code) = (None, false);
        }
        if let Some(next) = next {
            let last = next.saturating_sub(1);
            if !name.is_empty() { self.numbered.insert((format!("#{name}"), 0), last); }
            self.numbered.insert((style, level), last);
        }
        let depth = self.within.len();
        let things = &self.document.things;
        let table = &self.dresses;
        let apart = |p: &Paragraph| (p.face as usize).checked_sub(1).and_then(|at| things.get(at)).and_then(|thing| match thing { Thing::Style(name) => table.get(name), _ => None }).is_some_and(|dress| dress.apart);
        let read = if self.note { &mut self.notes } else { &mut self.document.paragraphs };
        spaced(&mut read[first..], depth, apart);
        boxed(&mut read[first..], depth);
        Ok(())
    }
    fn items(&mut self, name: &'a [u8], style: &str, level: usize, deep: usize) -> Done {
        loop {
            match self.xml.next().ok_or(DAMAGED)? {
                Event::Start(tag) if local(tag.name) == b"list" => { (self.quote, self.code) = (None, false); self.list(tag, style, level + 1, deep + 1)?; }
                Event::Start(tag) if local(tag.name) == b"number" => { self.skip(tag)?; }
                Event::Start(tag) => self.element(tag, deep + 1)?,
                Event::End(end) => return if end == name { Ok(()) } else { Err(DAMAGED) },
                _ => {}
            }
        }
    }

    // --- Tables ---

    fn table(&mut self, tag: Tag<'a>, deep: usize) -> Done {
        if deep > DEEP { return Err("the file is nested too deep"); }
        let begins = self.xml.start;
        let id = self.document.number();
        let depth = self.within.len();
        let mut table = Rows { id, row: 0, taken: Vec::new(), cells: 0, ahead: String::new(), columns: 0 };
        let first = self.to().len();
        if !tag.empty { self.rows(tag.name, &mut table, false, deep + 1)?; }
        if self.to().len() == first { self.alone("table", String::new(), begins..self.xml.at()); return Ok(()); }
        let own = attributes(&tag);
        let page = value(&own, "table:style-name").is_some_and(|name| self.styles.page(name));
        self.document.containers.insert(id, format!("{}\n{}\n{}", written(&own).trim_start(), table.columns, table.ahead));
        let heads: Vec<bool> = self.to()[first..].iter().map(|p| p.face).collect::<Vec<_>>().into_iter().map(|face| match self.document.get(face) { Some(Thing::Style(name)) => self.dresses.get(name).is_some_and(|dress| dress.head), _ => false }).collect();
        let to = self.to();
        for at in first..to.len() {
            let begins = at == first || shared(&to[at - 1].within, &to[at].within) <= depth;
            let Some(Frame::Cell(cell)) = to[at].within.get(depth).copied() else { continue };
            // A cell's first paragraph says that it is a head, and the others with it.
            let head = if begins { cell.head || (heads[at - first] && to[at].within.len() == depth + 1) } else { matches!(to[at - 1].within.get(depth), Some(Frame::Cell(before)) if before.head) };
            if let Some(Frame::Cell(cell)) = to[at].within.get_mut(depth) { cell.head = head; }
        }
        let mut whole = to.split_off(first);
        // No cell reaches further down than there are rows.
        for paragraph in &mut whole { if let Some(Frame::Cell(cell)) = paragraph.within.get_mut(depth) { cell.down = u32::from(cell.down).min(table.row - cell.row).max(1) as u16; } }
        let mut whole = crate::tables::filled(whole, depth);
        narrowed(&mut whole, depth);
        if page { whole[0].page = true; }
        self.to().extend(whole);
        (self.quote, self.code) = (None, false);
        Ok(())
    }

    fn rows(&mut self, name: &'a [u8], table: &mut Rows, head: bool, deep: usize) -> Done {
        loop {
            match self.xml.next().ok_or(DAMAGED)? {
                Event::Start(tag) => match local(tag.name) {
                    b"table-row" => self.row(tag, table, head, deep + 1)?,
                    group @ (b"table-header-rows" | b"table-rows" | b"table-row-group") => {
                        if group == b"table-row-group" { self.fragile("groups of a table's rows"); }
                        if deep > DEEP { return Err("the file is nested too deep"); }
                        if !tag.empty { self.rows(tag.name, table, head || group == b"table-header-rows", deep + 1)?; }
                    }
                    b"soft-page-break" => { self.skip(tag)?; }
                    _ => {
                        let bytes = self.skip(tag)?;
                        if table.row > 0 { self.fragile("something else in a table"); continue; }
                        let raw = &self.text[bytes];
                        let mut inside = Xml::new(raw.as_bytes());
                        while let Some(event) = inside.next() { if let Event::Start(tag) = event { if local(tag.name) == b"table-column" { table.columns = table.columns.saturating_add(number(&tag, "number-columns-repeated").unwrap_or(1)); } } }
                        table.ahead.push_str(raw);
                    }
                },
                Event::End(end) => return if end == name { Ok(()) } else { Err(DAMAGED) },
                _ => {}
            }
        }
    }

    fn row(&mut self, tag: Tag<'a>, table: &mut Rows, head: bool, deep: usize) -> Done {
        let mut own = attributes(&tag);
        let again = number(&tag, "number-rows-repeated").unwrap_or(1usize).max(1);
        own.retain(|(name, _)| name != "table:number-rows-repeated");
        let own = written(&own);
        let first = self.to().len();
        // `behind`: places after the last cell that it takes itself.
        let (mut column, mut behind) = (0usize, 0usize);
        while !tag.empty {
            match self.xml.next().ok_or(DAMAGED)? {
                Event::Start(cell) if local(cell.name) == b"covered-table-cell" => {
                    let more = number(&cell, "number-columns-repeated").unwrap_or(1usize);
                    let own = more.min(behind);
                    behind -= own;
                    column = column.saturating_add(more - own);
                    let bytes = self.skip(cell)?;
                    if !short(&self.text[bytes]).is_empty() { self.fragile("words in cells that others cover"); }
                }
                Event::Start(cell) if local(cell.name) == b"table-cell" => {
                    let (across, down) = (number(&cell, "number-columns-spanned").unwrap_or(1u16).max(1), number(&cell, "number-rows-spanned").unwrap_or(1u16).max(1));
                    let more = number(&cell, "number-columns-repeated").unwrap_or(1usize).max(1);
                    let mut says = attributes(&cell);
                    says.retain(|(name, _)| !matches!(name.as_str(), "table:number-columns-spanned" | "table:number-rows-spanned" | "table:number-columns-repeated"));
                    let face = self.style(&format!("{}\n{}", own.trim_start(), written(&says).trim_start()));
                    // Where it finds a place: not in one that a cell above takes.
                    while table.taken.get(column).is_some_and(|&until| until > table.row) { column += 1; }
                    let across = (0..usize::from(across)).take_while(|more| table.taken.get(column + more).is_none_or(|&until| until <= table.row)).count().max(1);
                    let begins = self.to().len();
                    let of = |column: usize| u16::try_from(column).map_err(|_| "the file has too large a table");
                    self.within.push(Frame::Cell(Cell { table: table.id, row: table.row, column: of(column)?, down, across: of(across)?, head, align: Align::Own, face }));
                    if !cell.empty { self.content(cell.name, deep + 1)?; }
                    if self.to().len() == begins { let within = self.within.clone(); self.add(Paragraph { within, ..Paragraph::default() }); }
                    self.within.pop();
                    (self.quote, self.code) = (None, false);
                    let depth = self.within.len();
                    let ends = self.to().len();
                    let much = weight(&self.to()[begins..]);
                    for nth in 0..more {
                        if table.cells >= CELLS { return Err("the file has too large a table"); }
                        table.cells += 1 + if nth > 0 { much } else { 0 };
                        if nth > 0 { let copies = self.copied(begins..ends, depth, |cell| cell.column = cell.column.saturating_add((nth * across).min(65535) as u16))?; self.to().extend(copies); }
                        if table.taken.len() < column + across { table.taken.resize(column + across, 0); }
                        table.taken[column..column + across].fill(table.row + u32::from(down));
                        column += across;
                        behind = across - 1;
                        of(column)?;
                    }
                }
                Event::Start(other) => { self.fragile("something else in a table"); self.skip(other)?; }
                Event::End(end) => if end == tag.name { break; } else { return Err(DAMAGED); },
                _ => {}
            }
        }
        let last = self.to().len();
        let much = weight(&self.to()[first..]).max(table.taken.len()).max(1);
        for nth in 1..again {
            table.cells += much;
            if table.cells >= CELLS { return Err("the file has too large a table"); }
            let depth = self.within.len();
            let copies = self.copied(first..last, depth, |cell| cell.row += nth as u32)?;
            self.to().extend(copies);
        }
        table.row += again as u32;
        Ok(())
    }
    // The last cell or row once more, elsewhere: only what stands in it once can be.
    fn copied(&mut self, range: core::ops::Range<usize>, depth: usize, change: impl Fn(&mut Cell)) -> Done<Vec<Paragraph>> {
        let paragraphs = self.to()[range].to_vec();
        let mut ids = BTreeMap::new();
        Ok(paragraphs.into_iter().map(|mut p| {
            for (at, frame) in p.within.iter_mut().enumerate().skip(depth) {
                let mut other = |id: Id| *ids.entry(id).or_insert_with(|| { let new = self.document.number(); if let Some(said) = self.document.containers.get(&id).cloned() { self.document.containers.insert(new, said); } new });
                match frame { Frame::Cell(cell) if at == depth => change(cell), Frame::Cell(cell) => cell.table = other(cell.table), Frame::Item(item) => (item.list, item.item) = (other(item.list), other(item.item)), Frame::Quote(id) => *id = other(*id), Frame::Note(_) => {} }
            }
            p
        }).collect())
    }

    // --- Words ---

    fn push(&mut self, text: &str, pen: &Pen, object: Id) {
        if text.is_empty() { return; }
        let face = self.style(&pen.names);
        self.rich.push(text, Look { marks: pen.says.on, colour: pen.says.colour.flatten(), behind: pen.says.behind.flatten(), link: pen.link, object, face, said: 0 });
    }
    fn thing(&mut self, thing: Thing, pen: &Pen) -> Id {
        let id = self.document.thing(thing);
        self.push(OBJECT.encode_utf8(&mut [0; 4]), pen, id);
        self.gap = false;
        id
    }
    fn say(&mut self, text: &str, pen: &Pen) {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            match c {
                ' ' | '\t' | '\n' | '\r' => { if !self.gap { out.push(' '); } self.gap = true; continue; }
                OBJECT => out.push('\u{FFFD}'),
                c => out.push(c),
            }
            self.gap = false;
        }
        self.push(&out, pen, 0);
    }

    // The words of an element until its end.
    fn words(&mut self, name: &'a [u8], pen: &Pen, deep: usize) -> Done {
        if deep > 2 * DEEP { return Err("the file is nested too deep"); }
        loop {
            let event = self.xml.next().ok_or(DAMAGED)?;
            let tag = match event {
                Event::Text(text) => { let mut out = String::new(); unescape(core::str::from_utf8(text).map_err(|_| DAMAGED)?, &mut out); self.say(&out, pen); continue; }
                Event::Data(text) => { self.say(core::str::from_utf8(text).map_err(|_| DAMAGED)?, pen); continue; }
                Event::End(end) => return if end == name { Ok(()) } else { Err(DAMAGED) },
                Event::Start(tag) => tag,
            };
            match local(tag.name) {
                b"span" => {
                    let style = owned(&tag, "style-name");
                    if tag.empty { continue; }
                    let mut inner = pen.clone();
                    inner.says = pen.says.with(self.styles.look(&style));
                    if !style.is_empty() && !style.contains(' ') { if !inner.names.is_empty() { inner.names.push(' '); } inner.names.push_str(&style); }
                    self.words(tag.name, &inner, deep + 1)?;
                }
                b"a" => {
                    if tag.empty { continue; }
                    let own = attributes(&tag);
                    let mut title = String::new();
                    unescape(value(&own, "office:title").or(value(&own, "office:name")).unwrap_or(""), &mut title);
                    let link = self.document.thing(Thing::Link { to: address(&owned(&tag, "href"), self.has), title });
                    self.document.originals.insert(link, written(&own).trim_start().into());
                    self.words(tag.name, &Pen { link, ..pen.clone() }, deep + 1)?;
                }
                b"s" => { let count = number(&tag, "c").unwrap_or(1usize).min(1000); self.skip(tag)?; self.push(&" ".repeat(count), pen, 0); self.gap = false; }
                b"tab" => { self.skip(tag)?; self.push("\t", pen, 0); self.gap = false; }
                b"line-break" => { self.skip(tag)?; self.push(HARD.encode_utf8(&mut [0; 4]), pen, 0); self.gap = false; }
                b"soft-page-break" => { self.skip(tag)?; }
                b"note" if !self.note && !tag.empty => self.foot(tag, pen, deep + 1)?,
                b"meta" if !tag.empty => { self.fragile("what is said of words for programs"); self.words(tag.name, pen, deep + 1)?; }
                b"frame" if !tag.empty => self.frame(tag, pen)?,
                _ => self.keep(tag, pen)?,
            }
        }
    }

    // What stands among words and has no place here.
    fn keep(&mut self, tag: Tag<'a>, pen: &Pen) -> Done {
        let name = local(tag.name);
        let bytes = self.skip(tag)?;
        let file = &self.text[bytes];
        let words = short(file);
        let (what, stands) = match name {
            b"bookmark" | b"bookmark-start" | b"bookmark-end" | b"reference-mark" | b"reference-mark-start" | b"reference-mark-end" => ("place", Stands::Mark),
            b"change" | b"change-start" | b"change-end" => ("change", Stands::Mark),
            b"annotation" | b"annotation-end" => (COMMENT, Stands::Mark),
            _ if name.ends_with(b"-mark") || name.ends_with(b"-mark-start") || name.ends_with(b"-mark-end") => if words.is_empty() { ("place", Stands::Mark) } else { ("field", Stands::Words) },
            other => match shape(other) { Some(what) => (what, Stands::Object), None if tag.name.starts_with(b"text:") || tag.name.starts_with(b"loext:") || tag.name.starts_with(b"presentation:") => ("field", if words.is_empty() { Stands::Mark } else { Stands::Words }), None => ("something else", Stands::Object) },
        };
        // The words of a field are the text's, whole.
        let words = if stands == Stands::Words { plain(file, usize::MAX) } else if what == COMMENT { String::new() } else { words };
        // A mark is not a letter: spaces around it are one.
        let gap = self.gap && stands == Stands::Mark && name != b"annotation";
        self.thing(Thing::Kept(Kept { what: what.into(), words, file: file.into(), stands }), pen);
        self.gap = gap;
        Ok(())
    }

    fn frame(&mut self, tag: Tag<'a>, pen: &Pen) -> Done {
        let bytes = self.skip(tag)?;
        let file = &self.text[bytes];
        if let Some(image) = image(file, self.has) { let id = self.thing(image, pen); self.document.originals.insert(id, file.into()); return Ok(()); }
        let what = within(file).into_iter().find(|(name, _)| matches!(name.as_slice(), b"object" | b"object-ole")).map_or("frame", |(_, href)| self.object(&href));
        self.thing(Thing::Kept(Kept { what: what.into(), words: short(file), file: file.into(), stands: Stands::Object }), pen);
        Ok(())
    }
    // What an object inside the file is.
    fn object(&self, href: &str) -> &'static str {
        let kind = self.kinds.get(href.trim_start_matches("./").trim_end_matches('/')).map_or("", String::as_str);
        if kind.ends_with("formula") { "formula" } else if kind.ends_with("chart") { "chart" } else if kind.ends_with("spreadsheet") { "sheet" } else { "object" }
    }

    fn foot(&mut self, tag: Tag<'a>, pen: &Pen, deep: usize) -> Done {
        let begins = self.xml.start;
        let mut file = String::new();
        let id = self.document.thing(Thing::Note(String::new()));
        let within = core::mem::replace(&mut self.within, alloc::vec![Frame::Note(id)]);
        let around = (self.quote, self.code, self.gap);
        let first = self.notes.len();
        self.note = true;
        loop {
            match self.xml.next().ok_or(DAMAGED)? {
                Event::Start(body) if local(body.name) == b"note-body" => { file = self.text[begins..self.xml.start].into(); if !body.empty { (self.quote, self.code) = (None, false); let rich = core::mem::take(&mut self.rich); self.content(body.name, deep)?; self.rich = rich; } }
                Event::Start(other) => { self.skip(other)?; }
                Event::End(end) => if end == tag.name { break; } else { return Err(DAMAGED); },
                _ => {}
            }
        }
        if self.notes.len() == first { self.notes.push(Paragraph { within: alloc::vec![Frame::Note(id)], ..Paragraph::default() }); }
        self.note = false;
        self.within = within;
        (self.quote, self.code, self.gap) = around;
        // Notes are known by their numbers, as they stand.
        let count = self.document.things.iter().filter(|thing| matches!(thing, Thing::Note(_))).count();
        self.document.things[id as usize - 1] = Thing::Note(format!("{count}"));
        self.document.originals.insert(id, file);
        self.push(OBJECT.encode_utf8(&mut [0; 4]), pen, id);
        self.gap = false;
        Ok(())
    }
}

/// How much paragraphs are, for what says that they stand many times.
fn weight(paragraphs: &[Paragraph]) -> usize { paragraphs.iter().map(|p| 1 + p.rich.text.len() / 64 + p.rich.runs.len() / 4).sum() }

/// A table that is being read: its rows so far, until which row each column is taken by a cell above, what stands before its
/// rows, and how many columns that says it has.
struct Rows { id: Id, row: u32, taken: Vec<u32>, cells: usize, ahead: String, columns: usize }

fn shape(name: &[u8]) -> Option<&'static str> {
    Some(match name {
        b"frame" => "frame",
        b"custom-shape" | b"rect" | b"line" | b"ellipse" | b"circle" | b"polygon" | b"polyline" | b"regular-polygon" | b"path" | b"connector" | b"caption" | b"measure" | b"scene" => "shape",
        b"g" => "shapes",
        b"control" => "control",
        b"a" => "frame",
        _ => return None,
    })
}

/// What stands right in an element: the names, and where each leads.
fn within(file: &str) -> Vec<(Vec<u8>, String)> {
    let (mut depth, mut all, mut xml) = (0, Vec::new(), Xml::new(file.as_bytes()));
    while let Some(event) = xml.next() {
        match event {
            Event::Start(tag) => { if depth == 1 { all.push((local(tag.name).to_vec(), owned(&tag, "href"))); } depth += i32::from(!tag.empty); }
            Event::End(_) => depth -= 1,
            _ => {}
        }
    }
    all
}

/// The picture a frame is, if there is nothing else in it.
pub fn image(file: &str, has: Has) -> Option<Thing> {
    let Some(Event::Start(tag)) = Xml::new(file.as_bytes()).next() else { return None };
    let inside = within(file);
    if inside.iter().any(|(name, _)| !matches!(name.as_slice(), b"image" | b"title" | b"desc" | b"contour-polygon" | b"contour-path" | b"glue-point")) { return None; }
    let (_, from) = inside.iter().find(|(name, _)| name == b"image").filter(|(_, from)| !from.is_empty())?;
    // A title alone is the words of a picture.
    let (title, words) = match (element(file, b"title"), element(file, b"desc")) { (Some(title), Some(words)) => (title, words), (Some(title), None) => (String::new(), title), (None, words) => (String::new(), words.unwrap_or_default()) };
    let width = said(&tag, "rel-width").and_then(|width| width.strip_suffix('%')?.trim().parse::<u8>().ok()).filter(|width| (1..=100).contains(width)).unwrap_or(0);
    Some(Thing::Image { from: address(from, has), words, title, width })
}

/// The words in something of the file: of a comment and of a frame those of all paragraphs, up to so many.
fn plain(file: &str, most: usize) -> String {
    let (mut out, mut gap, mut xml) = (String::new(), true, Xml::new(file.as_bytes()));
    let mut hidden = 0;
    while let Some(event) = xml.next() {
        match event {
            Event::Start(tag) => match local(tag.name) {
                b"s" => for _ in 0..number(&tag, "c").unwrap_or(1usize).min(100) { out.push(' '); },
                b"tab" | b"line-break" => { out.push(' '); gap = true; }
                b"p" | b"h" => if !gap { out.push(' '); gap = true; },
                // What is not seen, and when it was written.
                b"date" | b"title" | b"desc" | b"note-citation" | b"date-string" | b"creator-initials" if !tag.empty && !file[..].starts_with("<text:") => hidden += 1,
                _ => {}
            },
            Event::End(name) => if matches!(local(name), b"date" | b"title" | b"desc" | b"note-citation" | b"date-string" | b"creator-initials") && !file.starts_with("<text:") { hidden -= 1; } else if local(name) == b"creator" && !gap { out.push_str(": "); gap = true; },
            Event::Text(text) | Event::Data(text) if hidden == 0 => {
                let mut said = String::new();
                unescape(core::str::from_utf8(text).unwrap_or(""), &mut said);
                for c in said.chars() { if c.is_whitespace() { if !gap { out.push(' '); } gap = true; } else { out.push(if c == OBJECT { '\u{FFFD}' } else { c }); gap = false; } }
            }
            _ => {}
        }
        if out.len() > most { break; }
    }
    out
}
fn short(file: &str) -> String {
    let words = plain(file, 4 * SHORT);
    let words = words.trim();
    if words.chars().count() <= SHORT { return words.into(); }
    let mut out: String = words.chars().take(SHORT - 1).collect();
    out.push('…');
    out
}
/// The words of the first element of a name.
fn element(file: &str, name: &[u8]) -> Option<String> {
    let (mut out, mut inside, mut xml) = (None, false, Xml::new(file.as_bytes()));
    while let Some(event) = xml.next() {
        match event {
            Event::Start(tag) if out.is_none() && local(tag.name) == name => { out = Some(String::new()); if tag.empty { break; } inside = true; }
            Event::End(end) if inside && local(end) == name => break,
            Event::Text(text) if inside => if let Some(out) = &mut out { unescape(core::str::from_utf8(text).unwrap_or(""), out); },
            _ => {}
        }
    }
    out
}
