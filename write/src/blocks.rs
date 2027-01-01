//! Markdown read into the blocks it is made of, as CommonMark 0.31.2 says, with the tables, the ticked items and the
//! footnotes of GitHub's Markdown and, in a file of `write`'s own, what docs/write/format.md adds (258-APP-0338).
use crate::attributes::{self, Attributes};
use crate::doc::*;
use crate::walls::{self, Known, Told, Walls};
use crate::inline::{self, blank, folded, Context};
use crate::containers::levels;
use crate::ends::End;
use crate::paper::Paper;
use crate::signs;
use crate::stops;
use crate::styles::{allowed, Says, Styles};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// The format's version, which a file of `write`'s own names in its first lines.
pub const FORMAT: u32 = 2;
/// Containers within one another; what is deeper is text.
pub const DEEPEST: usize = 32;
/// The most columns of a table, and the most cells of all the tables.
const COLUMNS: usize = 256;
const CELLS: usize = 400_000;

#[derive(Clone, Debug, PartialEq)]
enum Is {
    Document, Quote, List(Marker), /** The columns its contents are set in by. */ Item(usize), Note(String), Paragraph, Heading(u8), Rule, Html(u8), /** What the block on the next line is dressed in; a paragraph, if there is none. */ Dress,
    Code(Option<Fence>), /** Its columns. */ Table(Vec<Align>),
    /** A table of blocks, in a file of our own: a `row` or a `cell` ends the one before. */ Grid, Row(bool), Cell(Attributes),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Marker { from: Option<u32>, sign: u8 }

#[derive(Clone, Copy, Debug, PartialEq)]
struct Fence { sign: u8, length: usize, indent: usize }

struct Node { is: Is, open: bool, parent: usize, children: Vec<usize>, text: String, first: usize, last: usize, /** The line its text begins in: the one after its attributes. */ from: usize, attributes: Attributes }

struct Reader<'a> {
    nodes: Vec<Node>,
    tip: usize,
    old_tip: usize,
    matched: usize,
    all_closed: bool,
    line: &'a str,
    number: usize,
    offset: usize,
    column: usize,
    /// A tab of which some columns are taken.
    partly: bool,
    next: usize,
    next_column: usize,
    blank: bool,
    own: bool,
    definitions: Vec<(String, String, String, usize)>,
    /// How many lines each takes.
    lines: Vec<usize>,
    known: BTreeMap<String, usize>,
}

enum Starts { No, Container, Leaf }

impl Is {
    fn leaf(&self) -> bool { matches!(self, Is::Paragraph | Is::Heading(_) | Is::Rule | Is::Html(_) | Is::Code(_) | Is::Dress | Is::Table(_)) }
    fn takes_lines(&self) -> bool { matches!(self, Is::Paragraph | Is::Html(_) | Is::Code(_)) }
    fn holds(&self, other: &Is) -> bool {
        match self {
            Is::List(_) => matches!(other, Is::Item(_)),
            Is::Grid => matches!(other, Is::Row(_)),
            Is::Row(_) => matches!(other, Is::Cell(_)),
            _ if self.leaf() => false,
            _ => !matches!(other, Is::Item(_) | Is::Row(_) | Is::Cell(_)),
        }
    }
}

fn space(byte: Option<&u8>) -> bool { matches!(byte, Some(b' ' | b'\t')) }

impl<'a> Reader<'a> {
    fn new(own: bool) -> Self {
        let document = Node { is: Is::Document, open: true, parent: 0, children: Vec::new(), text: String::new(), first: 0, last: 0, from: 0, attributes: Attributes::default() };
        Self { nodes: alloc::vec![document], tip: 0, old_tip: 0, matched: 0, all_closed: true, line: "", number: 0, offset: 0, column: 0, partly: false, next: 0, next_column: 0, blank: false, own, definitions: Vec::new(), lines: Vec::new(), known: BTreeMap::new() }
    }

    fn rest(&self) -> &'a str { &self.line[self.next..] }
    fn indent(&self) -> usize { self.next_column - self.column }
    fn indented(&self) -> bool { self.indent() >= 4 }

    fn look(&mut self) {
        let bytes = self.line.as_bytes();
        (self.next, self.next_column) = (self.offset, self.column);
        while let Some(byte) = bytes.get(self.next) {
            match byte { b' ' => self.next_column += 1, b'\t' => self.next_column += 4 - self.next_column % 4, _ => break }
            self.next += 1;
        }
        self.blank = self.next >= bytes.len();
    }

    fn go(&mut self, mut count: usize, columns: bool) {
        let bytes = self.line.as_bytes();
        while count > 0 && self.offset < bytes.len() {
            if bytes[self.offset] == b'\t' {
                let left = 4 - self.column % 4;
                if columns {
                    self.partly = left > count;
                    let taken = left.min(count);
                    self.column += taken;
                    self.offset += !self.partly as usize;
                    count -= taken;
                } else { self.partly = false; self.column += left; self.offset += 1; count -= 1; }
            } else { self.partly = false; self.offset += 1; self.column += 1; count -= 1; }
        }
    }

    fn go_next(&mut self) { self.offset = self.next; self.column = self.next_column; self.partly = false; }
    fn go_end(&mut self) { self.offset = self.line.len(); self.partly = false; }

    fn depth(&self, mut at: usize) -> usize { let mut depth = 0; while at != 0 { at = self.nodes[at].parent; depth += 1; } depth }

    fn add_line(&mut self) {
        let mut spaces = 0;
        if self.partly { self.offset += 1; spaces = 4 - self.column % 4; self.partly = false; }
        let rest = &self.line[self.offset..];
        let text = &mut self.nodes[self.tip].text;
        for _ in 0..spaces { text.push(' '); }
        text.push_str(rest);
        text.push('\n');
    }

    fn add(&mut self, is: Is) -> usize {
        while !self.nodes[self.tip].is.holds(&is) { self.finish(self.tip, self.number - 1); }
        let (parent, at) = (self.tip, self.nodes.len());
        let (mut attributes, mut first) = (Attributes::default(), self.number);
        let listed = matches!(is, Is::List(_));
        if let Some(&dress) = self.nodes[parent].children.last().filter(|&&last| (listed || is.leaf()) && is != Is::Dress && self.nodes[last].is == Is::Dress && self.nodes[last].last + 1 == self.number && self.nodes[last].attributes.signs.is_some() == listed) {
            (attributes, first) = (core::mem::take(&mut self.nodes[dress].attributes), self.nodes[dress].first);
            self.nodes[parent].children.pop();
        }
        self.nodes.push(Node { is, open: true, parent, children: Vec::new(), text: String::new(), first, last: self.number, from: self.number, attributes });
        self.nodes[parent].children.push(at);
        self.tip = at;
        at
    }

    fn close_unmatched(&mut self) {
        if self.all_closed { return; }
        while self.old_tip != self.matched { let parent = self.nodes[self.old_tip].parent; self.finish(self.old_tip, self.number - 1); self.old_tip = parent; }
        self.all_closed = true;
    }

    /// Takes the definitions a paragraph begins with; whether text is left of it.
    fn take_definitions(&mut self, at: usize) -> bool {
        let mut text = core::mem::take(&mut self.nodes[at].text);
        let (mut from, mut passed) = (0, 0);
        while text[from..].starts_with('[') {
            let Some((name, to, title, used)) = inline::definition(&text[from..]) else { break };
            let folded = folded(&name);
            if !self.known.contains_key(&folded) { self.known.insert(folded, self.definitions.len()); }
            self.definitions.push((name, to, title, self.nodes[at].from + passed));
            self.lines.push(text[from..from + used].trim_end_matches('\n').matches('\n').count() + 1);
            passed += text[from..from + used].matches('\n').count();
            from += used;
        }
        if from > 0 {
            let node = &mut self.nodes[at];
            if node.first == node.from { node.first += passed; }
            node.from += passed;
            text.drain(..from);
        }
        let left = !blank(&text) || from == 0;
        self.nodes[at].text = text;
        left
    }

    fn finish(&mut self, at: usize, line: usize) {
        let parent = self.nodes[at].parent;
        self.nodes[at].open = false;
        self.nodes[at].last = line;
        match self.nodes[at].is.clone() {
            Is::Paragraph => if !self.take_definitions(at) && self.nodes[at].first < self.nodes[at].from {
                // Nothing is left that the line before was for.
                let node = &mut self.nodes[at];
                (node.is, node.text, node.last) = (Is::Dress, format!("{{{}}}", attributes::written(&node.attributes)), node.first);
            } else if blank(&self.nodes[at].text) { let children = &mut self.nodes[parent].children; if children.last() == Some(&at) { children.pop(); } else { children.retain(|&child| child != at); } },
            Is::Code(None) => {
                let node = &mut self.nodes[at];
                while let Some(cut) = node.text[..node.text.len().saturating_sub(1)].rfind('\n').map(|end| end + 1).filter(|&cut| blank(&node.text[cut..])) { node.text.truncate(cut); }
                node.last = node.first + node.text.matches('\n').count() - 1;
            }
            Is::Html(_) => {
                let node = &mut self.nodes[at];
                while let Some(kept) = node.text.trim_end_matches(' ').strip_suffix('\n').map(str::len) { node.text.truncate(kept); }
            }
            Is::Item(_) | Is::List(_) | Is::Note(_) => if let Some(&child) = self.nodes[at].children.last() { self.nodes[at].last = self.nodes[child].last; } else { self.nodes[at].last = self.nodes[at].first; },
            _ => {}
        }
        self.tip = parent;
    }

    /// Whether an open block goes on in this line; none: the line is taken whole.
    fn goes_on(&mut self, at: usize) -> Option<bool> {
        let indent = self.indent();
        Some(match self.nodes[at].is.clone() {
            Is::Document | Is::List(_) | Is::Grid | Is::Row(_) | Is::Cell(_) => true,
            Is::Quote => {
                let on = !self.indented() && self.rest().starts_with('>');
                if on { self.go_next(); self.go(1, false); if space(self.line.as_bytes().get(self.offset)) { self.go(1, true); } }
                on
            }
            Is::Item(width) => self.within(at, width, indent),
            Is::Note(_) => self.within(at, 4, indent),
            Is::Paragraph | Is::Table(_) => !self.blank,
            Is::Heading(_) | Is::Rule | Is::Dress => false,
            Is::Html(kind) => !(self.blank && kind >= 6),
            Is::Code(None) => {
                if indent >= 4 { self.go(4, true); true } else if self.blank { self.go_next(); true } else { false }
            }
            Is::Code(Some(fence)) => {
                let rest = self.rest().trim_end_matches([' ', '\t']);
                if indent <= 3 && rest.len() >= fence.length && rest.bytes().all(|byte| byte == fence.sign) {
                    self.finish(at, self.number);
                    return None;
                }
                let mut left = fence.indent;
                while left > 0 && space(self.line.as_bytes().get(self.offset)) { self.go(1, true); left -= 1; }
                true
            }
        })
    }

    fn within(&mut self, at: usize, width: usize, indent: usize) -> bool {
        if self.blank && self.nodes[at].children.is_empty() { return false; }
        if indent >= width { self.go(width, true); } else if self.blank { self.go_next(); } else { return false; }
        true
    }

    fn starts(&mut self, container: usize) -> Starts {
        let deep = self.depth(container) >= DEEPEST;
        let rest = self.rest();
        let first = rest.as_bytes().first().copied().unwrap_or(0);
        let in_paragraph = self.nodes[container].is == Is::Paragraph;
        if self.indented() {
            if self.nodes[self.tip].is == Is::Paragraph || self.blank { return Starts::No; }
            self.go(4, true);
            self.close_unmatched();
            self.add(Is::Code(None));
            return Starts::Leaf;
        }
        {
            if first == b'>' && !deep {
                self.go_next();
                self.go(1, false);
                if space(self.line.as_bytes().get(self.offset)) { self.go(1, true); }
                self.close_unmatched();
                self.add(Is::Quote);
                return Starts::Container;
            }
            if first == b'#' {
                let level = rest.bytes().take_while(|&byte| byte == b'#').count();
                if level <= 6 && (rest.len() == level || space(rest.as_bytes().get(level))) {
                    self.close_unmatched();
                    let at = self.add(Is::Heading(level as u8));
                    let words = rest[level..].trim_matches([' ', '\t']);
                    let bare = words.trim_end_matches('#');
                    self.nodes[at].text = if bare.is_empty() || bare.ends_with([' ', '\t']) { bare.trim_end_matches([' ', '\t']) } else { words }.to_string();
                    self.go_end();
                    return Starts::Leaf;
                }
            }
            if matches!(first, b'`' | b'~') {
                let length = rest.bytes().take_while(|&byte| byte == first).count();
                if length >= 3 && !(first == b'`' && rest[length..].contains('`')) {
                    let indent = self.indent();
                    self.close_unmatched();
                    self.add(Is::Code(Some(Fence { sign: first, length, indent })));
                    self.go_next();
                    self.go(length, false);
                    return Starts::Leaf;
                }
            }
            if first == b'<' {
                let lazy = !self.all_closed && !self.blank && self.nodes[self.tip].is == Is::Paragraph;
                if let Some(kind) = inline::html_block(rest).filter(|&kind| kind < 7 || (!in_paragraph && !lazy)) {
                    self.close_unmatched();
                    self.add(Is::Html(kind));
                    return Starts::Leaf;
                }
            }
            if in_paragraph && matches!(first, b'=' | b'-') && rest.trim_end_matches([' ', '\t']).bytes().all(|byte| byte == first) {
                self.close_unmatched();
                if self.take_definitions(container) && !blank(&self.nodes[container].text) {
                    self.nodes[container].is = Is::Heading(if first == b'=' { 1 } else { 2 });
                    self.nodes[container].last = self.number;
                    self.tip = container;
                    self.go_end();
                    return Starts::Leaf;
                }
            }
            if matches!(first, b'*' | b'_' | b'-') && rest.bytes().filter(|&byte| byte == first).count() >= 3 && rest.bytes().all(|byte| byte == first || space(Some(&byte))) {
                self.close_unmatched();
                self.add(Is::Rule);
                self.go_end();
                return Starts::Leaf;
            }
            if in_paragraph && rest.contains('|') && self.table(container) { return Starts::Leaf; }
            if first == b'[' && rest[1..].starts_with('^') && !deep {
                if let Some(end) = rest.find("]:").filter(|&end| end > 2 && !rest[2..end].contains([' ', '\t', '[', ']'])) {
                    self.go_next();
                    self.go(end + 2, false);
                    self.look();
                    self.go_next();
                    self.close_unmatched();
                    self.add(Is::Note(rest[2..end].to_string()));
                    return Starts::Container;
                }
            }
            if self.own && self.of_our_own(rest, container, deep) { return Starts::Leaf; }
        }
        if !deep {
            if let Some((marker, width)) = self.marker(in_paragraph) {
                self.close_unmatched();
                if !matches!(self.nodes[self.tip].is, Is::List(list) if (list.from.is_some(), list.sign) == (marker.from.is_some(), marker.sign)) { self.add(Is::List(marker)); }
                self.add(Is::Item(width));
                return Starts::Container;
            }
        }
        Starts::No
    }

    /// The marker of a list's item, stepped over, and how far its contents are set in.
    fn marker(&mut self, in_paragraph: bool) -> Option<(Marker, usize)> {
        let (rest, indent) = (self.rest(), self.indent());
        if indent >= 4 { return None; }
        let bytes = rest.as_bytes();
        let digits = bytes.iter().take_while(|byte| byte.is_ascii_digit()).count();
        let (marker, length) = match bytes.first()? {
            sign @ (b'*' | b'+' | b'-') => (Marker { from: None, sign: *sign }, 1),
            b'0'..=b'9' if digits <= 9 && matches!(bytes.get(digits), Some(b'.' | b')')) => {
                let from: u32 = rest[..digits].parse().ok()?;
                if in_paragraph && from != 1 { return None; }
                (Marker { from: Some(from), sign: bytes[digits] }, digits + 1)
            }
            _ => return None,
        };
        if !(bytes.len() == length || space(bytes.get(length))) || (in_paragraph && blank(&rest[length..])) { return None; }
        self.go_next();
        self.go(length, true);
        let (offset, column) = (self.offset, self.column);
        loop {
            self.go(1, true);
            if self.column - column >= 5 || !space(self.line.as_bytes().get(self.offset)) { break; }
        }
        let after = self.column - column;
        let empty = self.offset >= self.line.len();
        let width = if !(1..5).contains(&after) || empty {
            (self.offset, self.column, self.partly) = (offset, column, false);
            if space(self.line.as_bytes().get(self.offset)) { self.go(1, true); }
            length + 1
        } else { length + after };
        Some((marker, indent + width))
    }

    /// The line under a table's head: the paragraph's last line is the head then.
    fn table(&mut self, container: usize) -> bool {
        let Some(columns) = columns(self.rest()) else { return false };
        let text = &self.nodes[container].text;
        let from = text[..text.len() - 1].rfind('\n').map_or(0, |end| end + 1);
        let head = &text[from..text.len() - 1];
        if !head.contains('|') || row(head).len() != columns.len() { return false; }
        let head = head.to_string();
        self.close_unmatched();
        let (attributes, first) = if from == 0 { (core::mem::take(&mut self.nodes[container].attributes), self.nodes[container].first) } else { (Attributes::default(), self.number - 1) };
        self.nodes[container].text.truncate(from);
        if from == 0 { let parent = self.nodes[container].parent; self.nodes[parent].children.pop(); self.nodes[container].open = false; self.tip = parent; } else { self.finish(container, self.number - 2); }
        let at = self.add(Is::Table(columns));
        self.nodes[at].first = first;
        self.nodes[at].attributes = attributes;
        self.nodes[at].text = head;
        self.nodes[at].text.push('\n');
        self.go_end();
        true
    }

    /// What only a file of our own has: a line of attributes, and the tables of blocks.
    fn of_our_own(&mut self, rest: &str, container: usize, deep: bool) -> bool {
        // What a list begins with may stand right after a line of text, as the list may.
        let signs = signs::read(rest).filter(|(_, used)| blank(&rest[*used..])).map(|(signs, _)| Attributes { signs: Some(Box::new(signs)), ..Attributes::default() });
        if rest.starts_with('{') && (signs.is_some() || self.nodes[container].is != Is::Paragraph) {
            let Some(found) = signs.or_else(|| attributes::read(rest).filter(|(found, used)| blank(&rest[*used..]) && found.of_words()).map(|(found, _)| found)) else { return false };
            self.close_unmatched();
            let at = self.add(Is::Dress);
            (self.nodes[at].attributes, self.nodes[at].text) = (found, rest.to_string());
            self.finish(at, self.number);
            self.go_end();
            return true;
        }
        let Some(words) = rest.strip_prefix(":::").map(|words| words.trim_matches([' ', '\t'])) else { return false };
        let (name, more) = words.split_once([' ', '\t']).unwrap_or((words, ""));
        // The innermost table this line stands in.
        let mut grid = container;
        while grid != 0 && self.nodes[grid].is != Is::Grid { grid = self.nodes[grid].parent; }
        let close = |reader: &mut Self, to: &dyn Fn(&Is) -> bool| while !to(&reader.nodes[reader.tip].is) { let tip = reader.tip; reader.finish(tip, reader.number - 1); };
        let said = |more: &str| if more.is_empty() { Attributes::default() } else { attributes::read(&format!("{{{more}}}")).filter(|(found, _)| found.of_words()).map_or(Attributes::default(), |(found, _)| found) };
        match name {
            "table" if !deep => { self.close_unmatched(); let at = self.add(Is::Grid); self.nodes[at].attributes = said(more); }
            "row" if grid != 0 => { self.close_unmatched(); close(self, &|is| *is == Is::Grid); self.add(Is::Row(more.trim() == "head")); }
            "cell" if grid != 0 => {
                self.close_unmatched();
                close(self, &|is| matches!(is, Is::Grid | Is::Row(_)));
                if self.nodes[self.tip].is == Is::Grid { self.add(Is::Row(false)); }
                self.add(Is::Cell(said(more)));
            }
            "" if grid != 0 => { self.close_unmatched(); close(self, &|is| *is == Is::Grid); let tip = self.tip; self.finish(tip, self.number); }
            _ => return false,
        }
        self.go_end();
        true
    }

    fn take(&mut self, line: &'a str) {
        (self.line, self.offset, self.column, self.partly, self.blank) = (line, 0, 0, false, false);
        self.number += 1;
        self.old_tip = self.tip;
        self.all_closed = true;
        let mut container = 0;
        while let Some(&last) = self.nodes[container].children.last().filter(|&&last| self.nodes[last].open) {
            self.look();
            match self.goes_on(last) { None => return, Some(true) => container = last, Some(false) => break }
        }
        self.all_closed = container == self.old_tip;
        self.matched = container;
        let mut leaf = self.nodes[container].is.takes_lines() && self.nodes[container].is != Is::Paragraph;
        while !leaf {
            self.look();
            match self.starts(container) {
                Starts::Container => container = self.tip,
                Starts::Leaf => { container = self.tip; leaf = true; }
                Starts::No => { self.go_next(); break; }
            }
        }
        if !self.all_closed && !self.blank && self.nodes[self.tip].is == Is::Paragraph { return self.add_line(); }
        self.close_unmatched();
        let is = self.nodes[container].is.clone();
        if is.takes_lines() {
            self.add_line();
            if let Is::Html(kind @ 1..=5) = is { if inline::html_ends(kind, &self.line[self.offset.min(self.line.len())..]) { self.finish(container, self.number); } }
        } else if self.offset < self.line.len() && !self.blank {
            if matches!(is, Is::Table(_)) { self.add_line(); return; }
            self.add(Is::Paragraph);
            self.go_next();
            self.add_line();
        }
    }
}

/// The cells of a table's line.
fn row(line: &str) -> Vec<&str> {
    let line = line.trim_matches([' ', '\t']);
    let line = line.strip_prefix('|').unwrap_or(line);
    let bytes = line.as_bytes();
    let (mut cells, mut from, mut at) = (Vec::new(), 0, 0);
    while at < bytes.len() {
        match bytes[at] { b'\\' => at += 1, b'|' => { cells.push(line[from..at].trim_matches([' ', '\t'])); from = at + 1; } _ => {} }
        at += 1;
    }
    if from < line.len() { let last = line[from..].trim_matches([' ', '\t']); if !last.is_empty() || cells.is_empty() { cells.push(last); } }
    cells
}

/// The columns the line under a table's head says.
fn columns(line: &str) -> Option<Vec<Align>> {
    let cells = row(line);
    if cells.is_empty() || cells.len() > COLUMNS { return None; }
    cells.iter().map(|cell| {
        let dashes = cell.trim_start_matches(':').trim_end_matches(':');
        if dashes.is_empty() || dashes.bytes().any(|byte| byte != b'-') || cell.len() > dashes.len() + 2 { return None; }
        Some(match (cell.starts_with(':'), cell.ends_with(':')) { (false, false) => Align::Own, (true, false) => Align::Left, (true, true) => Align::Centre, (false, true) => Align::Right })
    }).collect()
}

/// What the name of a line begins with that says how a kind of paragraphs looks.
pub const LOOKS: &str = "write-";

/// What a file of our own format says of itself: its version, whether changes are recorded, its paper, and how its
/// paragraphs look.
#[derive(Clone, Copy, Default)]
struct Own { version: u32, recording: bool, paper: Paper, styles: Styles }
fn own(line: &str) -> Option<Own> {
    let mut words = line.split_ascii_whitespace();
    let mut own = Own { version: words.next()?.parse().ok()?, ..Own::default() };
    for word in words {
        match word.split_once('=') {
            None if word == "recording" => own.recording = true,
            Some((name, value)) => own.paper.takes(name, value)?,
            None => return None,
        }
    }
    own.paper = own.paper.sound()?;
    Some(own)
}

/// The lines a file begins with that say what it is, and what follows them; and what is said there if they are of our own
/// format.
fn matter(text: &str) -> Option<(usize, Option<Own>)> {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end() != "---" { return None; }
    let (mut at, mut ours, mut said, mut styles) = (first.len(), None, false, Some(Styles::default()));
    for line in lines {
        at += line.len();
        let words = line.trim_end();
        if words == "---" || words == "..." { return said.then_some((at, ours.and_then(|own| Some(Own { styles: styles?, ..own })))); }
        if words.starts_with([' ', '\t', '#', '-']) || words.is_empty() { if words.is_empty() && !said { return None; } continue; }
        let (name, value) = words.split_once(':')?;
        if name.is_empty() || name.contains([' ', '\t', '*', '[', '`']) || !(value.is_empty() || value.starts_with(' ')) { return None; }
        said = true;
        if name == "write" { ours = own(value); }
        if let Some(kind) = name.strip_prefix(LOOKS) { styles = styles.and_then(|mut styles| styles.takes(kind, value).map(|()| styles)); }
    }
    None
}

/// A file read; an error names a version of the format that is not known.
pub fn read(text: &str) -> Result<Document, String> {
    let text = if text.contains('\0') { text.replace('\0', "\u{FFFD}") } else { text.to_string() };
    let head = matter(&text);
    let own = head.and_then(|(_, own)| own);
    if let Some(version) = own.map(|own| own.version).filter(|&version| version != FORMAT) { return Err(format!("WRITTEN IN FORMAT {version}; THIS PROGRAM READS FORMAT {FORMAT}")); }
    let begins = head.map_or(0, |(end, _)| end);
    let mut reader = Reader::new(own.is_some());
    // Where each line begins; a line ends with LF, CR LF or CR.
    let mut starts = Vec::new();
    let mut at = begins;
    while at < text.len() {
        starts.push(at);
        let rest = &text[at..];
        let end = rest.find(['\n', '\r']).unwrap_or(rest.len());
        reader.take(&rest[..end]);
        at += end + if rest[end..].starts_with("\r\n") { 2 } else { usize::from(end < rest.len()) };
    }
    reader.number += 1;
    while reader.tip != 0 { let tip = reader.tip; reader.finish(tip, reader.number - 1); }
    starts.push(text.len());
    let mut document = Document { own: own.is_some(), recording: own.is_some_and(|own| own.recording), paper: own.map_or(Paper::default(), |own| own.paper), styles: own.map_or(Styles::default(), |own| own.styles), ..Document::default() };
    Flat::new(&reader, &mut document).all(&text[..begins], &starts);
    crate::comments::from_markdown(&mut document);
    crate::changes::from_markdown(&mut document);
    crate::tables::narrowed(&mut document, &BTreeMap::new());
    crate::refers::followed(&mut document);
    // Only now it is known which have no words.
    for paragraph in &mut document.paragraphs { paragraph.own = allowed(paragraph, paragraph.own); if !stops::takes(paragraph) { paragraph.stops = None; } if !walls::takes(paragraph) { paragraph.walls = 0; } }
    document.source.definitions = reader.definitions.iter().zip(&reader.lines).map(|((name, to, title, line), lines)| Definition { name: name.clone(), to: to.clone(), title: title.clone(), bytes: starts[line - 1]..starts[(line - 1 + lines).min(starts.len() - 1)] }).collect();
    for paragraph in &mut document.paragraphs { paragraph.rich.text.shrink_to_fit(); paragraph.rich.runs.shrink_to_fit(); paragraph.within.shrink_to_fit(); }
    (document.source.own, document.source.recording, document.source.paper, document.source.styles) = (document.own, document.recording, document.paper, document.styles);
    document.source.text = text;
    Ok(document)
}

/// The box an item's text begins with.
fn ticked(text: &str) -> Option<bool> {
    if !text.get(3..)?.starts_with([' ', '\t', '\n']) { return None; }
    match &text[..3] { "[ ]" => Some(false), "[x]" | "[X]" => Some(true), _ => None }
}

/// The tree of blocks laid out as paragraphs.
struct Flat<'a, 'b> { nodes: &'a [Node], context: Context<'a>, document: &'b mut Document, within: Vec<Frame>, cells: usize, /** The bytes of the box an item's text begins with. */ skip: usize, /** The notes whose words were read. */ said: BTreeSet<Id>, ends: Vec<End>, walls: Known }

impl<'a, 'b> Flat<'a, 'b> {
    fn new(reader: &'a Reader, document: &'b mut Document) -> Self {
        let (mut notes, mut within) = (BTreeMap::new(), BTreeSet::new());
        for (at, node) in reader.nodes.iter().enumerate() { if let Is::Note(name) = &node.is { let folded = folded(name); if !notes.contains_key(&folded) && !(reader.own && End::named(name).is_some()) { let id = document.thing(Thing::Note(name.clone())); notes.insert(folded, id); if !reader.nodes[0].children.contains(&at) { within.insert(id); } } } }
        // A box is none that stands in something else.
        let boxes = notes.values().copied().filter(|&id| !within.contains(&id)).collect();
        Self { nodes: &reader.nodes, context: Context { definitions: &reader.definitions, known: &reader.known, notes, own: reader.own, boxes }, document, within: Vec::new(), cells: 0, skip: 0, said: BTreeSet::new(), ends: Vec::new(), walls: Known::default() }
    }

    fn all(mut self, matter: &str, starts: &[usize]) {
        let blocks = &self.nodes[0].children;
        let ends;
        // What says that the file is of our own format is not shown: the document knows.
        let lines: Vec<&str> = matter.lines().filter(|line| !(self.document.own && (line.starts_with("write:") || line.starts_with(LOOKS)))).collect();
        if lines.len() <= 2 { ends = matter.len(); } else {
            self.document.paragraphs.push(Paragraph { kind: Kind::Matter, rich: Rich::plain(&lines.join("\n")), origin: Some(Origin::of(0, 0)), ..Paragraph::default() });
            ends = matter.len();
            self.document.source.blocks.push(Block { bytes: 0..ends, whole: 0..ends, paragraphs: 1, bullet: 0, along: false, joined: false });
        }
        for (nth, &at) in blocks.iter().enumerate() {
            let first = self.document.paragraphs.len();
            self.node(at);
            let (from, block) = (starts[self.nodes[at].first - 1], self.document.source.blocks.len());
            // What stands before the first block goes with it.
            let from = if nth == 0 { ends } else { from };
            let end = starts[self.nodes[at].last.min(starts.len() - 1)];
            let next = blocks.get(nth + 1).map_or(starts[starts.len() - 1], |&next| starts[self.nodes[next].first - 1]);
            let paragraphs = self.document.paragraphs.len() - first;
            for (nth, paragraph) in self.document.paragraphs[first..].iter_mut().enumerate() { paragraph.origin = Some(Origin::of(block, nth)); }
            let bullet = match self.nodes[at].is { Is::List(marker) => marker.sign, _ => 0 };
            self.document.source.blocks.push(Block { bytes: from..end.max(from), whole: from..next, paragraphs, bullet, along: false, joined: false });
        }
        // The notes whose signs said that they are boxes.
        for paragraph in &mut self.document.paragraphs { if let Some(frame @ Frame::Note(_)) = paragraph.within.first_mut() { if let Some(id) = frame.called() { if matches!(self.document.things.get(id as usize - 1), Some(Thing::Box(_))) { *frame = Frame::Box(id); } } } }
        crate::ends::bodied(&mut self.document.paragraphs);
    }

    fn add(&mut self, kind: Kind, rich: Rich, info: String, attributes: &Attributes) {
        let kind = if kind != Kind::Body { kind } else if attributes.contents > 0 && crate::contents::allowed(&self.within) { Kind::Contents(attributes.contents) } else if attributes.title { Kind::Title } else if attributes.caption { Kind::Caption } else { kind };
        // The size of an empty one is said as that of words is.
        let own = Says { size: attributes.size, ..attributes.own };
        let walls = self.walls.boxed(self.document, attributes.walls.on(&walls::PLAIN));
        self.document.paragraphs.push(Paragraph { kind, rich, within: self.within.clone(), align: attributes.align, page: attributes.page.clone(), own, stops: attributes.stops.clone(), walls, info: info.into(), name: attributes.name.clone().into(), ..Paragraph::default() });
    }

    fn inside(&mut self, frame: Frame, children: &[usize]) {
        self.within.push(frame);
        let first = self.document.paragraphs.len();
        for &child in children { self.node(child); }
        if self.document.paragraphs.len() == first { self.add(Kind::Body, Rich::default(), String::new(), &Attributes::default()); }
        self.within.pop();
    }

    fn words(&mut self, text: &str) -> Rich {
        if crate::boxes::allowed(&self.within) { return inline::read(text, &self.context, self.document); }
        let boxes = core::mem::take(&mut self.context.boxes);
        let rich = inline::read(text, &self.context, self.document);
        self.context.boxes = boxes;
        rich
    }

    fn node(&mut self, at: usize) {
        let node = &self.nodes[at];
        let children = &node.children;
        let none = Attributes::default();
        match &node.is {
            Is::Paragraph | Is::Dress => {
                // A space that cannot be broken, alone, is what an empty paragraph is written as.
                let text = &node.text[core::mem::take(&mut self.skip)..];
                let rich = if text.trim() == "&nbsp;" { Rich::default() } else { self.words(text) };
                self.add(Kind::Body, rich, String::new(), if node.is == Is::Dress { &none } else { &node.attributes });
            }
            Is::Heading(level) => {
                let mut rich = self.words(&node.text);
                if rich.text.contains(SOFT) { rich.text = rich.text.replace(SOFT, " "); }
                self.add(Kind::Heading(*level), rich, String::new(), &node.attributes);
            }
            Is::Rule => self.add(Kind::Rule, Rich::default(), String::new(), &node.attributes),
            Is::Html(_) => self.add(Kind::Html, Rich::plain(node.text.trim_start_matches([' ', '\t']).trim_end_matches('\n')), String::new(), &node.attributes),
            Is::Code(fence) => {
                let (info, text) = if fence.is_some() { node.text.split_once('\n').unwrap_or((&node.text, "")) } else { ("", &node.text[..]) };
                self.add(Kind::Code, Rich::plain(text.strip_suffix('\n').unwrap_or(text)), inline::unescaped(info.trim_matches([' ', '\t'])), &node.attributes);
            }
            Is::Quote => { let id = self.document.number(); self.inside(Frame::Quote(id), children); }
            // Of two heads of the same pages the first one stands.
            Is::Note(name) if self.context.own && self.within.is_empty() && End::named(name).is_some_and(|end| !self.ends.contains(&end)) => {
                let end = End::named(name).unwrap_or_default();
                self.ends.push(end);
                self.inside(Frame::End(end), children);
            }
            Is::Note(name) => {
                let known = self.context.notes.get(&folded(name)).copied().unwrap_or(0);
                let id = if known == 0 || !self.said.insert(known) { self.document.thing(Thing::Note(name.clone())) } else { known };
                self.inside(Frame::Note(id), children);
            }
            Is::List(marker) => {
                let gap = |a: usize, b: usize| self.nodes[a].last + 1 != self.nodes[b].first;
                let loose = children.windows(2).any(|pair| gap(pair[0], pair[1])) || children.iter().any(|&item| self.nodes[item].children.windows(2).any(|pair| gap(pair[0], pair[1])));
                let (list, around) = (self.document.number(), levels(&self.within));
                let signs = self.document.signed(node.attributes.signs.as_deref().copied(), marker.from.is_some(), around);
                for &child in children {
                    let item = self.document.number();
                    let ticked = self.nodes[child].children.first().map(|&first| &self.nodes[first]).filter(|first| first.is == Is::Paragraph).and_then(|first| ticked(&first.text));
                    if ticked.is_some() { self.skip = 4; }
                    self.inside(Frame::Item(Item { list, item, from: marker.from, loose, ticked, signs }), &self.nodes[child].children);
                }
            }
            Is::Table(columns) => {
                let table = self.document.number();
                let spread = self.document.spreads(node.attributes.spread());
                let walls = self.walls.id(self.document, node.attributes.walls.on(&Walls::default()));
                let mut lines = 0u32;
                for (nth, line) in node.text.lines().enumerate() {
                    let cells = row(line);
                    self.cells += columns.len();
                    if self.cells > CELLS && nth > 0 { break; }
                    lines += 1;
                    for (column, align) in columns.iter().enumerate() {
                        let text = cells.get(column).copied().unwrap_or("");
                        let text = if text.contains("\\|") { text.replace("\\|", "|") } else { text.to_string() };
                        let rich = self.words(&text);
                        self.within.push(Frame::Cell(Cell { table, row: nth as u32, column: column as u16, down: 1, across: 1, head: nth == 0, align: *align, face: 0, spread, walls }));
                        self.add(Kind::Body, rich, String::new(), &if (nth, column) == (0, 0) { Attributes { align: Align::Own, walls: Told::default(), ..node.attributes.clone() } } else { Attributes::default() });
                        self.within.pop();
                    }
                }
                // Lines past what a table holds stay text.
                let left: Vec<&str> = node.text.lines().skip(lines as usize).collect();
                if !left.is_empty() { self.add(Kind::Code, Rich::plain(&left.join("\n")), String::new(), &Attributes::default()); }
            }
            Is::Grid => { let spread = self.document.spreads(node.attributes.spread()); self.grid(children, spread, node.attributes.walls.on(&Walls::default())); }
            Is::Document | Is::Item(_) | Is::Row(_) | Is::Cell(_) => {}
        }
    }

    // `usual`: how its cells look that do not say it themselves.
    fn grid(&mut self, rows: &[usize], spread: Id, usual: Walls) {
        let table = self.document.number();
        // The columns still taken by cells of the rows above.
        let mut taken: Vec<u16> = Vec::new();
        // The cells by their places, each with its node; those that rows lack, up to the longest of them, are empty.
        let mut all: BTreeMap<(u32, u16), (Cell, Option<usize>)> = BTreeMap::new();
        let mut holes: Vec<(u32, u16, u16)> = Vec::new();
        for (nth, &row) in rows.iter().enumerate() {
            let head = self.nodes[row].is == Is::Row(true);
            let mut column = 0;
            for &cell in &self.nodes[row].children {
                let Is::Cell(attributes) = &self.nodes[cell].is else { continue };
                while taken.get(column).is_some_and(|&left| left > 0) { column += 1; }
                if column >= COLUMNS { break; }
                let across = usize::from(attributes.across.max(1)).min(COLUMNS - column);
                let across = (1..=across).take_while(|&n| taken.get(column + n - 1).is_none_or(|&left| left == 0)).last().unwrap_or(1);
                let down = attributes.down.max(1).min((rows.len() - nth).min(u16::MAX as usize) as u16);
                if taken.len() < column + across { taken.resize(column + across, 0); }
                taken[column..column + across].fill(down);
                let walls = self.walls.id(self.document, attributes.walls.on(&usual));
                all.insert((nth as u32, column as u16), (Cell { table, row: nth as u32, column: column as u16, down, across: across as u16, head, align: attributes.align, face: 0, spread, walls }, Some(cell)));
                column += across;
            }
            // From where on nothing stands in the row, and what is free before that.
            let mut from = 0;
            for column in 0..=COLUMNS.min(taken.len()) { if taken.get(column).is_none_or(|&left| left > 0) { if column > from { holes.push((nth as u32, from as u16, column as u16)); } from = column + 1; } }
            holes.push((nth as u32, taken.len() as u16, u16::MAX));
            for left in &mut taken { *left = left.saturating_sub(1); }
        }
        let columns = taken.len() as u16;
        let empty = self.walls.id(self.document, usual);
        // Not where a few cells would make a table of very many.
        let most = CELLS.saturating_sub(all.len());
        if holes.iter().map(|&(_, from, to)| usize::from(to.min(columns).saturating_sub(from))).sum::<usize>() > most { holes.clear(); }
        for (row, from, to) in holes {
            let head = self.nodes[rows[row as usize]].is == Is::Row(true);
            for column in from..to.min(columns) { all.insert((row, column), (Cell { table, row, column, down: 1, across: 1, head, align: Align::Own, face: 0, spread, walls: empty }, None)); }
        }
        if all.is_empty() { self.add(Kind::Body, Rich::default(), String::new(), &Attributes::default()); }
        for (cell, node) in all.into_values() { self.inside(Frame::Cell(cell), node.map_or(&[], |node| &self.nodes[node].children)); }
    }
}
