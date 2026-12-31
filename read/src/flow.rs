//! What the adapters of books share (266-APP-0278): the texts of a document gathered into blocks, a page of what a book
//! says of itself, and the names its titles and pictures give. No system calls: tested on the host by tests/read_host.rs.
use crate::book::{Block, Look, Span, Tone, PICTURE, PICTURE_END};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::picture;

/// What stands for a picture with no words of its own.
pub const NAMELESS: &str = "[picture]";
/// Characters of a title in the contents, and of a string that has a line of its own.
pub const TITLE: usize = 200;
pub const STRING: usize = 400;
/// People of one kind a book names, at most.
pub const PEOPLE: usize = 16;
/// The part of a picture's file its size is looked for in first.
const HEAD: usize = 4 * 1024;

/// Blocks made one after another, the last of them not ended yet.
#[derive(Default)]
pub struct Flow { pub blocks: Vec<Block>, /** Characters of the blocks before the one begun. */ pub count: usize, pub block: Option<Block>, /** Characters of the one begun. */ pub length: usize }

impl Flow {
    pub fn open(&mut self, block: Block) { self.block = Some(Block { at: self.count, ..block }); self.length = 0; }

    /// Ends the block begun; one that has no text is left out, and given back.
    pub fn close(&mut self) -> Option<Block> {
        let mut block = self.block.take()?;
        if !block.fixed && block.text.ends_with(' ') { block.text.pop(); self.length -= 1; }
        if self.length == 0 { return Some(block); }
        for span in &mut block.spans { span.to = span.to.min(self.length); }
        block.spans.retain(|span| span.from < span.to);
        self.count += self.length + 1;
        self.blocks.push(block);
        None
    }

    /// Characters as they are.
    pub fn plain(&mut self, text: &str) { if let Some(block) = &mut self.block { block.text.push_str(text); self.length += text.chars().count(); } }

    /// A text's characters, its spaces and ends of lines as one space where some are together.
    pub fn text(&mut self, text: &str) {
        let Some(block) = &mut self.block else { return };
        for ch in text.chars() {
            match ch {
                ' ' | '\t' | '\r' | '\n' => { if block.text.is_empty() || block.text.ends_with(' ') { continue; } block.text.push(' '); }
                _ if hidden(ch) => continue,
                _ => block.text.push(ch),
            }
            self.length += 1;
        }
    }

    /// A character put in before the one at `at`.
    pub fn insert(&mut self, at: usize, ch: char) {
        let Some(block) = &mut self.block else { return };
        block.text.insert(block.text.char_indices().nth(at).map_or(block.text.len(), |ch| ch.0), ch);
        for span in &mut block.spans { span.from += (span.from >= at) as usize; span.to += (span.to > at) as usize; }
        self.length += 1;
    }

    /// The characters of the block begun from `at` on.
    pub fn since(&self, at: usize) -> impl Iterator<Item = char> + '_ { self.block.iter().flat_map(move |block| block.text.chars().skip(at)) }

    /// The text of a picture that `link` leads to, in the block begun.
    pub fn picture(&mut self, words: Option<String>, link: usize) {
        let from = self.length;
        self.plain(&match words { Some(words) => format!("{}{}{}", PICTURE, words, PICTURE_END), None => String::from(NAMELESS) });
        let to = self.length;
        if let Some(block) = &mut self.block { block.spans.push(Span { from, to, tone: Tone::Link(link) }); }
    }

    /// A block of one text, unless there is none.
    pub fn line(&mut self, text: &str, look: Look, gap: bool) {
        if text.is_empty() { return; }
        self.open(Block { look, gap, ..Block::default() });
        self.plain(text);
        self.close();
    }
}

/// Not shown: controls, marks without a width, and those that turn the direction of what follows.
pub fn hidden(ch: char) -> bool { ch.is_control() || matches!(ch, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}') }

/// `text` added to a line of STRING characters at most, spaces that follow one another as one.
pub fn add(out: &mut String, text: &str) {
    for ch in text.chars().filter(|&ch| ch.is_whitespace() || !hidden(ch)) {
        if out.len() > STRING * 2 { break; }
        if !ch.is_whitespace() || ch == '\u{A0}' { out.push(ch); } else if !out.is_empty() && !out.ends_with(' ') { out.push(' '); }
    }
}

/// The line of the contents that the blocks of a title make.
pub fn titled(blocks: &[Block]) -> String {
    let mut title = String::new();
    // An ornament above a title is no part of it.
    let named = blocks.iter().any(|block| block.text != NAMELESS);
    for block in blocks.iter().filter(|block| !named || block.text != NAMELESS) {
        if !title.is_empty() { title.push_str(if title.ends_with(['.', '!', '?', ':', '…']) { " " } else { ". " }); }
        title.extend(block.text.chars().take(TITLE));
        if title.chars().count() >= TITLE { break; }
    }
    title.chars().take(TITLE).collect()
}

/// Gives a block that is a picture alone its size; `file`: the first bytes of the picture a link leads to, at most so many.
pub fn sized(block: &mut Block, file: impl Fn(usize, usize) -> Option<Vec<u8>>) {
    let &[Span { from: 0, to, tone: Tone::Link(link) }] = &block.spans[..] else { return };
    if to != block.text.chars().count() { return; }
    let Some(head) = file(link, HEAD) else { return };
    block.look = Look::Picture;
    block.picture = picture::size(&head).or_else(|| picture::size(&file(link, usize::MAX)?)).map(|(_, size)| size).filter(|size| size.0 > 0 && size.1 > 0);
}

/// What a book says of itself.
#[derive(Default)]
pub struct About { pub title: String, pub authors: Vec<String>, pub translators: Vec<String>, pub series: Vec<String>, pub date: String }

impl About {
    pub fn is_empty(&self) -> bool { self.title.is_empty() && self.authors.is_empty() }
    /// Its title and author on one line.
    pub fn name(&self) -> String {
        let authors = self.authors.join(", ");
        if self.title.is_empty() || authors.is_empty() { return format!("{}{}", self.title, authors); }
        format!("{} — {}", self.title, authors)
    }
    /// Its first page, up to what the book is about; `cover`: the link to its picture.
    pub fn page(&self, flow: &mut Flow, cover: Option<usize>) {
        if let Some(link) = cover { flow.open(Block { look: Look::Picture, ..Block::default() }); flow.picture(None, link); flow.close(); }
        flow.line(&self.authors.join(", "), Look::Subtitle, cover.is_some());
        flow.line(&self.title, Look::Title, true);
        flow.line(&self.series.join("; "), Look::Subtitle, true);
        if !self.translators.is_empty() { flow.line(&format!("Translated by {}", self.translators.join(", ")), Look::Subtitle, true); }
        flow.line(&self.date, Look::Subtitle, true);
    }
}
