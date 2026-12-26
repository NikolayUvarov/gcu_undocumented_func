//! Regular expressions for programs that search in texts (257-APP-0286): `edit`'s find and replace, and `grep`.
//!
//! An expression is compiled to a small program whose threads walk the text together (Pike's machine), so a search takes
//! time by the text's length times the expression's, whatever the expression: no input makes it go back over the text.
//! For the same reason there are no back references and no look-around.
//!
//! What is understood: characters, `.`, `[a-z]`, `[^...]`, `\d \w \s \D \W \S`, `\t \n \r \xHH \uHHHH \u{...}`, a `\` before
//! any sign; `^ $ \b \B`; `( )` kept as `$1` to `$9`, `(?: )`, `|`; `* + ? {m} {m,} {m,n}` and each with `?` for as few as
//! possible. The first alternative that matches is taken, as in Perl and Python. Characters are Unicode's, `\d` is 0 to 9.
//!
//! A match stays in its line unless the expression has `\n`: `.`, `\s` and the classes do not match a line's end, and `\n`
//! is either ending (LF or CR LF). An invalid byte is a character of its own that `.` and `[^...]` match.
//!
//! `Regex::bytes` finds bytes written in hexadecimal instead, wherever they lie (257-APP-0310).
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

/// What is wrong with an expression or a replacement, and at which character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error { pub at: usize, pub why: &'static str }

/// The whole match and the groups that `$1` to `$9` name.
pub const GROUPS: usize = 10;
// The longest program: it bounds a search's time and memory.
const PROGRAM: usize = 2000;
const DEPTH: usize = 40; // groups in groups: the parser calls itself for each
const TIMES: usize = 1000; // the largest number in {m,n}
const NONE: u32 = u32::MAX;

/// How letters and words are taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options { pub ignore_case: bool, pub whole_words: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item { Range(char, char), Word(bool), Digit(bool), Space(bool) } // false: its opposite

#[derive(Clone, Debug)]
struct Class { items: Vec<Item>, negated: bool, ascii: [bool; 128] }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge { LineStart, LineEnd, Word, NotWord }

#[derive(Clone, Debug)]
enum Node { Char(char), NewLine, Any, Class(usize), Edge(Edge), Group(Box<Node>, usize), Sequence(Vec<Node>), Either(Vec<Node>), Repeat { node: Box<Node>, min: usize, max: Option<usize>, few: bool } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op { Char(char), Any, Class(u16), Edge(Edge), Split(u16, u16), Jump(u16), Save(u8), Match }

fn lower(c: char) -> char { if c.is_ascii() { c.to_ascii_lowercase() } else { c.to_lowercase().next().unwrap_or(c) } }
fn upper(c: char) -> char { if c.is_ascii() { c.to_ascii_uppercase() } else { c.to_uppercase().next().unwrap_or(c) } }
fn is_word(c: char) -> bool { c.is_alphanumeric() || c == '_' }

// A character of `text` at `at` and its length; an invalid byte is U+FFFD of length 1.
fn decode(text: &[u8], at: usize) -> (char, usize) {
    let lead = text[at];
    let need = match lead { 0x00..=0x7F => return (lead as char, 1), 0xC2..=0xDF => 2, 0xE0..=0xEF => 3, 0xF0..=0xF4 => 4, _ => return ('\u{FFFD}', 1) };
    match text.get(at..at + need).and_then(|s| core::str::from_utf8(s).ok()).and_then(|s| s.chars().next()) { Some(c) => (c, need), None => ('\u{FFFD}', 1) }
}

// The character that ends at `at`.
fn before(text: &[u8], at: usize) -> Option<char> {
    let last = *text.get(at.checked_sub(1)?)?;
    if last < 0x80 { return Some(last as char); }
    Some((2..=4.min(at)).rev().find_map(|n| { let (c, len) = decode(text, at - n); (len == n).then_some(c) }).unwrap_or('\u{FFFD}'))
}

// Whether a line ends at `at`: before LF, before CR LF, or where the text ends.
fn line_end(text: &[u8], at: usize) -> bool {
    match text.get(at) { None => true, Some(b'\n') => at == 0 || text[at - 1] != b'\r', Some(b'\r') => text.get(at + 1) == Some(&b'\n'), _ => false }
}

impl Edge {
    fn holds(self, text: &[u8], at: usize) -> bool {
        match self {
            Edge::LineStart => at == 0 || text[at - 1] == b'\n',
            Edge::LineEnd => line_end(text, at),
            _ => {
                let after = at < text.len() && is_word(decode(text, at).0);
                (before(text, at).is_some_and(is_word) != after) == (self == Edge::Word)
            }
        }
    }
}

impl Class {
    fn new(items: Vec<Item>, negated: bool, fold: bool) -> Self {
        let mut class = Self { items, negated, ascii: [false; 128] };
        for byte in 0..128u8 { class.ascii[byte as usize] = class.holds(byte as char, fold); }
        class
    }
    fn holds(&self, c: char, fold: bool) -> bool {
        let one = |c: char| self.items.iter().any(|item| match *item {
            Item::Range(low, high) => c >= low && c <= high,
            Item::Word(yes) => is_word(c) == yes,
            Item::Digit(yes) => c.is_ascii_digit() == yes,
            Item::Space(yes) => c.is_whitespace() == yes,
        });
        (one(c) || fold && (one(lower(c)) || one(upper(c)))) != self.negated
    }
}

struct Parser { chars: Vec<char>, at: usize, depth: usize, groups: usize, fold: bool, classes: Vec<Class> }

impl Parser {
    fn peek(&self) -> Option<char> { self.chars.get(self.at).copied() }
    fn take(&mut self, c: char) -> bool { let here = self.peek() == Some(c); self.at += here as usize; here }
    fn wrong<T>(&self, at: usize, why: &'static str) -> Result<T, Error> { Err(Error { at, why }) }

    fn either(&mut self) -> Result<Node, Error> {
        let mut ways = vec![self.sequence()?];
        while self.take('|') { ways.push(self.sequence()?); }
        Ok(if ways.len() == 1 { ways.remove(0) } else { Node::Either(ways) })
    }

    fn sequence(&mut self) -> Result<Node, Error> {
        let mut nodes = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' { break; }
            if matches!(c, '*' | '+' | '?') || self.times()?.is_some() { return self.wrong(self.at, "nothing to repeat"); }
            let node = self.atom()?;
            nodes.push(self.repeated(node)?);
        }
        Ok(Node::Sequence(nodes))
    }

    // {m}, {m,}, {,n} or {m,n} here and what follows it; other braces are characters.
    fn times(&self) -> Result<Option<(usize, Option<usize>, usize)>, Error> {
        if self.peek() != Some('{') { return Ok(None); }
        let Some(len) = self.chars[self.at..].iter().position(|&c| c == '}') else { return Ok(None) };
        let inside = &self.chars[self.at + 1..self.at + len];
        let mut parts = inside.split(|&c| c == ',');
        let (low, high) = (parts.next().unwrap_or(&[]), parts.next());
        if parts.next().is_some() || !inside.iter().all(|&c| c.is_ascii_digit() || c == ',') || low.is_empty() && high.is_none_or(|h| h.is_empty()) { return Ok(None); }
        let number = |digits: &[char]| digits.iter().try_fold(0usize, |n, c| Some(n * 10 + c.to_digit(10)? as usize).filter(|&n| n <= TIMES)).ok_or(Error { at: self.at, why: "repeated more than 1000 times" });
        let min = number(low)?;
        let max = match high { None => Some(min), Some(&[]) => None, Some(digits) => Some(number(digits)?) };
        if max.is_some_and(|max| max < min) { return self.wrong(self.at, "at least more times than at most"); }
        Ok(Some((min, max, self.at + len + 1)))
    }

    fn repeated(&mut self, node: Node) -> Result<Node, Error> {
        let (min, max, next) = match self.peek() {
            Some('*') => (0, None, self.at + 1),
            Some('+') => (1, None, self.at + 1),
            Some('?') => (0, Some(1), self.at + 1),
            _ => match self.times()? { Some(times) => times, None => return Ok(node) },
        };
        self.at = next;
        let few = self.take('?');
        if matches!(self.peek(), Some('*' | '+' | '?')) || self.times()?.is_some() { return self.wrong(self.at, "nothing to repeat"); }
        Ok(Node::Repeat { node: Box::new(node), min, max, few })
    }

    fn atom(&mut self) -> Result<Node, Error> {
        let start = self.at;
        let Some(c) = self.peek() else { return Ok(Node::Sequence(Vec::new())) };
        self.at += 1;
        Ok(match c {
            '.' => Node::Any,
            '^' => Node::Edge(Edge::LineStart),
            '$' => Node::Edge(Edge::LineEnd),
            '(' => {
                let kept = !self.take('?');
                if !kept && !self.take(':') { return self.wrong(start, "of the (? groups only (?: ) is known"); }
                if self.depth == DEPTH { return self.wrong(start, "too many groups in one another"); }
                if kept { self.groups += 1; }
                let index = self.groups;
                self.depth += 1;
                let inside = self.either()?;
                self.depth -= 1;
                if !self.take(')') { return self.wrong(start, "a ( without its )"); }
                if kept && index < GROUPS { Node::Group(Box::new(inside), index) } else { inside }
            }
            '[' => self.class(start)?,
            '\\' => match self.escape(start)? {
                Escape::Item(item) => self.kept(vec![item], false),
                Escape::Char('\n') => Node::NewLine,
                Escape::Char(c) => Node::Char(c),
                Escape::Edge(edge) => Node::Edge(edge),
            },
            c => Node::Char(c),
        })
    }

    fn kept(&mut self, items: Vec<Item>, negated: bool) -> Node { self.classes.push(Class::new(items, negated, self.fold)); Node::Class(self.classes.len() - 1) }

    fn class(&mut self, start: usize) -> Result<Node, Error> {
        let negated = self.take('^');
        let (mut items, mut newline, first) = (Vec::new(), false, self.at);
        loop {
            let at = self.at;
            let Some(c) = self.peek() else { return self.wrong(start, "a [ without its ]") };
            self.at += 1;
            // A ] right after the [ is a character.
            if c == ']' && at != first { break; }
            let low = match c { '\\' => match self.escape(at)? { Escape::Item(item) => { items.push(item); continue; } Escape::Char(c) => c, Escape::Edge(_) => return self.wrong(at, "no edge of a word in [ ]") }, c => c };
            newline |= low == '\n';
            if self.peek() != Some('-') || matches!(self.chars.get(self.at + 1), None | Some(']')) { items.push(Item::Range(low, low)); continue; }
            self.at += 2;
            let high = match self.chars[self.at - 1] { '\\' => match self.escape(self.at - 1)? { Escape::Char(c) => c, _ => return self.wrong(at, "a range between two characters only") }, c => c };
            if high < low { return self.wrong(at, "a range from the later character to the earlier"); }
            newline |= low <= '\n' && high >= '\n';
            items.push(Item::Range(low, high));
        }
        let class = self.kept(items, negated);
        // A line's end is two characters where it is CR LF.
        Ok(if newline && !negated { Node::Either(vec![class, Node::NewLine]) } else { class })
    }

    // What the letter after the `\` at `start` means.
    fn escape(&mut self, start: usize) -> Result<Escape, Error> {
        let Some(c) = self.peek() else { return self.wrong(start, "a \\ with nothing after it") };
        self.at += 1;
        Ok(match c {
            'd' | 'D' => Escape::Item(Item::Digit(c == 'd')),
            'w' | 'W' => Escape::Item(Item::Word(c == 'w')),
            's' | 'S' => Escape::Item(Item::Space(c == 's')),
            'b' => Escape::Edge(Edge::Word),
            'B' => Escape::Edge(Edge::NotWord),
            't' => Escape::Char('\t'),
            'n' => Escape::Char('\n'),
            'r' => Escape::Char('\r'),
            'x' | 'u' => {
                let braced = c == 'u' && self.take('{');
                let digits = if braced { self.chars[self.at..].iter().take_while(|c| c.is_ascii_hexdigit()).count() } else if c == 'x' { 2 } else { 4 };
                let code = self.chars.get(self.at..self.at + digits).filter(|d| !d.is_empty() && d.len() <= 6).and_then(|d| d.iter().try_fold(0u32, |n, c| Some(n * 16 + c.to_digit(16)?))).and_then(char::from_u32);
                self.at += digits;
                match code { Some(c) if !braced || self.take('}') => Escape::Char(c), _ => return self.wrong(start, "not a character's number") }
            }
            '1'..='9' => return self.wrong(start, "an earlier group again (\\1) is not known"),
            c if c.is_alphanumeric() => return self.wrong(start, "no such \\ letter"),
            c => Escape::Char(c),
        })
    }
}

enum Escape { Item(Item), Char(char), Edge(Edge) }

/// Bytes written in hexadecimal, two digits each, with blanks between them or without; `??` is any byte.
pub fn hexadecimal(text: &str) -> Result<Vec<Option<u8>>, Error> {
    let (mut bytes, mut chars) = (Vec::new(), text.chars().enumerate().filter(|(_, c)| !c.is_whitespace()));
    while let Some((at, c)) = chars.next() {
        let second = chars.next();
        // The two stand together.
        bytes.push(match (c, second.filter(|&(next, _)| next == at + 1).map(|(_, c)| c)) {
            ('?', Some('?')) => None,
            (high, Some(low)) if high.is_ascii_hexdigit() && low.is_ascii_hexdigit() => Some((high.to_digit(16).unwrap_or(0) << 4 | low.to_digit(16).unwrap_or(0)) as u8),
            _ => return Err(Error { at, why: "bytes are two digits each, 0-9 and A-F: 4D 5A 90" }),
        });
    }
    Ok(bytes)
}

/// A compiled expression.
#[derive(Clone, Debug)]
pub struct Regex {
    program: Vec<Op>,
    classes: Vec<Class>,
    fold: bool,
    // Whether each byte is taken as the character of its number.
    bytes: bool,
    groups: usize,
    // The bytes a match may begin with; none when it may be empty.
    first: Option<Box<[bool; 256]>>,
}

impl Regex {
    /// Compiles the expression `pattern`.
    pub fn new(pattern: &str, options: Options) -> Result<Self, Error> {
        let mut parser = Parser { chars: pattern.chars().collect(), at: 0, depth: 0, groups: 0, fold: options.ignore_case, classes: Vec::new() };
        let node = parser.either()?;
        if parser.at < parser.chars.len() { return Err(Error { at: parser.at, why: "a ) without its (" }); }
        let edges = [options.whole_words; 2];
        Self::made(node, edges, parser.classes, options.ignore_case, parser.groups.min(GROUPS - 1))
    }

    /// Finds `text` as it is, its line ends in either ending.
    pub fn literal(text: &str, options: Options) -> Result<Self, Error> {
        // A word's edge only where the text has a letter: `(x` is found whole in `f(x)`.
        let edges = [text.chars().next(), text.chars().next_back()].map(|c| options.whole_words && c.is_some_and(is_word));
        Self::made(Node::Sequence(text.chars().map(|c| if c == '\n' { Node::NewLine } else { Node::Char(c) }).collect()), edges, Vec::new(), options.ignore_case, 0)
    }

    /// Finds bytes written in hexadecimal (`hexadecimal`), in any data.
    pub fn bytes(text: &str) -> Result<Self, Error> {
        let nodes = hexadecimal(text)?.into_iter().map(|byte| byte.map_or(Node::Any, |byte| Node::Char(byte as char))).collect();
        Self::of(Node::Sequence(nodes), [false; 2], Vec::new(), false, 0, true)
    }

    fn made(node: Node, edges: [bool; 2], classes: Vec<Class>, fold: bool, groups: usize) -> Result<Self, Error> { Self::of(node, edges, classes, fold, groups, false) }
    fn of(node: Node, edges: [bool; 2], classes: Vec<Class>, fold: bool, groups: usize, bytes: bool) -> Result<Self, Error> {
        let mut regex = Self { program: Vec::new(), classes, fold, bytes, groups, first: None };
        regex.put(Op::Save(0))?;
        if edges[0] { regex.put(Op::Edge(Edge::Word))?; }
        regex.compile(&node)?;
        if edges[1] { regex.put(Op::Edge(Edge::Word))?; }
        regex.put(Op::Save(1))?;
        regex.put(Op::Match)?;
        regex.first = regex.beginnings();
        Ok(regex)
    }

    /// How many groups it keeps, the whole match not counted.
    pub fn groups(&self) -> usize { self.groups }

    // The character at `at` and its length.
    fn decode(&self, text: &[u8], at: usize) -> (char, usize) { if self.bytes { (text[at] as char, 1) } else { decode(text, at) } }

    fn put(&mut self, op: Op) -> Result<usize, Error> {
        if self.program.len() == PROGRAM { return Err(Error { at: 0, why: "the expression is too long" }); }
        self.program.push(op);
        Ok(self.program.len() - 1)
    }
    fn here(&self) -> u16 { self.program.len() as u16 }
    // A choice between what follows and the place given to it later: what follows first, unless `few`.
    fn choice(&mut self) -> Result<usize, Error> { self.put(Op::Split(0, 0)) }
    fn choose(&mut self, at: usize, further: u16, past: u16, few: bool) { self.program[at] = if few { Op::Split(past, further) } else { Op::Split(further, past) }; }

    fn compile(&mut self, node: &Node) -> Result<(), Error> {
        match node {
            Node::Char(c) => { let c = if self.fold { lower(*c) } else { *c }; self.put(Op::Char(c))?; }
            Node::NewLine => { let maybe = self.choice()?; self.put(Op::Char('\r'))?; self.choose(maybe, maybe as u16 + 1, maybe as u16 + 2, false); self.put(Op::Char('\n'))?; }
            Node::Any => { self.put(Op::Any)?; }
            Node::Class(index) => { self.put(Op::Class(*index as u16))?; }
            Node::Edge(edge) => { self.put(Op::Edge(*edge))?; }
            Node::Group(inside, index) => { self.put(Op::Save(2 * *index as u8))?; self.compile(inside)?; self.put(Op::Save(2 * *index as u8 + 1))?; }
            Node::Sequence(nodes) => for node in nodes { self.compile(node)?; },
            Node::Either(ways) => {
                let mut ends = Vec::new();
                for (index, way) in ways.iter().enumerate() {
                    if index + 1 == ways.len() { self.compile(way)?; break; }
                    let choice = self.choice()?;
                    self.compile(way)?;
                    ends.push(self.put(Op::Jump(0))?);
                    let next = self.here();
                    self.choose(choice, choice as u16 + 1, next, false);
                }
                let end = self.here();
                for at in ends { self.program[at] = Op::Jump(end); }
            }
            Node::Repeat { node, min, max, few } => {
                let mut last = self.here();
                for _ in 0..*min {
                    last = self.here();
                    self.compile(node)?;
                    if self.here() == last { return Ok(()); } // nothing in it: once is as good as many times
                }
                match max {
                    None if *min > 0 => { let again = self.choice()?; self.choose(again, last, again as u16 + 1, *few); }
                    // As (x+)?, so that an x that matched nothing goes on with what follows and is not tried again.
                    None => {
                        let choice = self.choice()?;
                        self.compile(node)?;
                        let again = self.choice()?;
                        self.choose(again, choice as u16 + 1, again as u16 + 1, *few);
                        self.choose(choice, choice as u16 + 1, again as u16 + 1, *few);
                    }
                    Some(max) => {
                        let mut choices = Vec::new();
                        for _ in *min..*max {
                            let choice = self.choice()?;
                            choices.push(choice);
                            self.compile(node)?;
                            if self.here() == choice as u16 + 1 { break; }
                        }
                        let past = self.here();
                        for choice in choices { self.choose(choice, choice as u16 + 1, past, *few); }
                    }
                }
            }
        }
        Ok(())
    }

    // The bytes a match may begin with: every place the program reaches before it takes a character.
    fn beginnings(&self) -> Option<Box<[bool; 256]>> {
        let lead = |c: char| c.encode_utf8(&mut [0u8; 4]).as_bytes()[0] as usize;
        let mut first = Box::new([false; 256]);
        let (mut seen, mut stack) = (vec![false; self.program.len()], vec![0u16]);
        while let Some(pc) = stack.pop() {
            if core::mem::replace(&mut seen[pc as usize], true) { continue; }
            match self.program[pc as usize] {
                Op::Match => return None,
                Op::Split(a, b) => stack.extend([a, b]),
                Op::Jump(to) => stack.push(to),
                Op::Save(_) | Op::Edge(_) => stack.push(pc + 1),
                Op::Any => first.fill(true),
                Op::Char(c) if self.bytes => first[c as usize & 0xFF] = true,
                Op::Char(c) => {
                    first[lead(c)] = true;
                    if c == '\u{FFFD}' { first[0x80..].fill(true); }
                    // The few letters whose lower case is `c` though they are not its upper case begin with these.
                    if self.fold { for c in [upper(c), '\u{130}', '\u{3F4}', '\u{1E9E}', '\u{212A}'] { first[lead(c)] = true; } }
                }
                Op::Class(index) => {
                    let class = &self.classes[index as usize];
                    for (byte, &takes) in class.ascii.iter().enumerate() { first[byte] |= takes; }
                    let beyond = |item: &Item| match *item { Item::Range(_, high) => !high.is_ascii(), Item::Digit(yes) => !yes, _ => true };
                    if class.negated || self.fold || class.items.iter().any(beyond) { first[0x80..].fill(true); }
                }
            }
        }
        Some(first)
    }
}

// The places of the program the threads stand at, the one that is preferred first, each with what it has kept.
#[derive(Default)]
struct List { dense: Vec<u16>, sparse: Vec<u16>, kept: Vec<u32> }

impl List {
    fn holds(&self, pc: u16) -> bool { self.dense.get(self.sparse[pc as usize] as usize) == Some(&pc) }
    fn push(&mut self, pc: u16) -> usize { let index = self.dense.len(); self.sparse[pc as usize] = index as u16; self.dense.push(pc); index }
}

enum Step { Go(u16), Put(u8, u32) }

/// A text that need not be in memory: it is searched in a window of it at a time (257-APP-0309).
pub trait Text {
    fn len(&self) -> usize;
    /// Copies bytes from `at` on into `out`; returns how many, fewer only at the text's end.
    fn read(&self, at: usize, out: &mut [u8]) -> usize;
}
impl Text for &[u8] {
    fn len(&self) -> usize { <[u8]>::len(self) }
    fn read(&self, at: usize, out: &mut [u8]) -> usize { let end = self.len().min(at + out.len()); out[..end - at].copy_from_slice(&self[at..end]); end - at }
}
/// Bytes of such a text searched at once.
const WINDOW: usize = 64 << 10;
/// More bytes than a character and what is looked at before and after it take.
const AROUND: usize = 16;

/// A search with an expression; it keeps its tables from one match to the next, and the window on the text it searches.
pub struct Search<'r> { regex: &'r Regex, now: List, next: List, stack: Vec<Step>, found: [u32; 2 * GROUPS], window: Vec<u8>, base: usize }

// How far a search has come: at what byte, whether it has a match that may still become longer, and its steps.
struct Way { at: usize, matched: bool, steps: u32 }

/// The search was told to stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped;

impl<'r> Search<'r> {
    pub fn new(regex: &'r Regex) -> Self {
        let len = regex.program.len();
        let list = || List { dense: Vec::with_capacity(len), sparse: vec![0; len], kept: vec![NONE; len * 2 * (regex.groups + 1)] };
        Self { regex, now: list(), next: list(), stack: Vec::new(), found: [NONE; 2 * GROUPS], window: Vec::new(), base: 0 }
    }

    /// The last match's group `index` (0: the whole of it), if it took part.
    pub fn group(&self, index: usize) -> Option<(usize, usize)> { let (start, end) = (self.found[2 * index], self.found[2 * index + 1]); (start != NONE && end != NONE).then_some((start as usize, end as usize)) }

    // Every place reached from `pc` without taking a character, in the order they are preferred in; `text` begins at `base`.
    fn follow(&mut self, text: &[u8], base: usize, at: usize, pc: u16, kept: &mut [u32; 2 * GROUPS]) {
        let width = 2 * (self.regex.groups + 1);
        self.stack.push(Step::Go(pc));
        while let Some(step) = self.stack.pop() {
            let mut pc = match step { Step::Put(slot, old) => { kept[slot as usize] = old; continue; } Step::Go(pc) => pc };
            while !self.next.holds(pc) {
                let index = self.next.push(pc);
                match self.regex.program[pc as usize] {
                    Op::Jump(to) => pc = to,
                    Op::Split(first, second) => { self.stack.push(Step::Go(second)); pc = first; }
                    Op::Save(slot) => { self.stack.push(Step::Put(slot, core::mem::replace(&mut kept[slot as usize], (base + at) as u32))); pc += 1; }
                    Op::Edge(edge) => { if !edge.holds(text, at) { break; } pc += 1; }
                    _ => { self.next.kept[index * width..][..width].copy_from_slice(&kept[..width]); break; }
                }
            }
        }
    }

    /// The first match in `text` that begins at `from` or later: its bytes. `stop` is asked now and then whether to give up.
    pub fn find(&mut self, text: &[u8], from: usize, stop: &mut dyn FnMut() -> bool) -> Result<Option<(usize, usize)>, Stopped> {
        self.now.dense.clear();
        let mut way = Way { at: from, matched: false, steps: 0 };
        self.go(text, 0, true, &mut way, stop)?;
        Ok(if way.matched { self.group(0) } else { None })
    }

    /// The same in a text that need not be in memory; it stays as it is for as long as this search is used on it.
    pub fn find_in(&mut self, text: &dyn Text, from: usize, stop: &mut dyn FnMut() -> bool) -> Result<Option<(usize, usize)>, Stopped> {
        self.now.dense.clear();
        let (mut way, mut len) = (Way { at: from, matched: false, steps: 0 }, text.len());
        let mut window = core::mem::take(&mut self.window);
        let done = loop {
            let begin = way.at.saturating_sub(AROUND);
            if begin < self.base || way.at + AROUND > self.base + window.len() && self.base + window.len() < len {
                self.base = begin;
                window.resize(WINDOW.min(len - begin.min(len)), 0);
                let got = text.read(begin, &mut window);
                // A text that could not be read to its end ends here.
                if got < window.len() { window.truncate(got); len = begin + got; }
            }
            match self.go(&window, self.base, self.base + window.len() >= len, &mut way, stop) { Ok(false) => {} done => break done }
        };
        self.window = window;
        done?;
        Ok(if way.matched { self.group(0) } else { None })
    }

    // Goes on through `text`, the part of one from `base` on, as far as the search's end or to where more of it must be there.
    // Whether it is done.
    fn go(&mut self, text: &[u8], base: usize, last: bool, way: &mut Way, stop: &mut dyn FnMut() -> bool) -> Result<bool, Stopped> {
        let regex = self.regex;
        let width = 2 * (regex.groups + 1);
        // As far as what comes after a character is there too.
        let known = if last { usize::MAX } else { text.len().saturating_sub(AROUND) };
        let (mut at, mut matched, mut steps) = (way.at - base, way.matched, way.steps);
        loop {
            if at > known { *way = Way { at: base + at, matched, steps }; return Ok(false); }
            if self.now.dense.is_empty() {
                if matched { break; }
                // Nothing under way: on to a byte a match may begin with.
                if let Some(first) = &regex.first {
                    while at < text.len().min(known) && !first[text[at] as usize] {
                        at += if text[at] < 0x80 { 1 } else { regex.decode(text, at).1 };
                        steps += 1;
                        if steps & 0xFFFF == 0 && stop() { return Err(Stopped); }
                    }
                    if at > known { continue; }
                    if at >= text.len() { return Ok(true); }
                }
            }
            steps += 1;
            if steps & 0x3FFF == 0 && stop() { return Err(Stopped); }
            // A match may begin here as well, though those under way are preferred.
            if !matched && regex.first.as_ref().is_none_or(|first| at < text.len() && first[text[at] as usize]) {
                core::mem::swap(&mut self.now, &mut self.next);
                self.follow(text, base, at, 0, &mut [NONE; 2 * GROUPS]);
                core::mem::swap(&mut self.now, &mut self.next);
            }
            let (c, len) = if at < text.len() { regex.decode(text, at) } else { ('\0', 0) };
            let end = len == 0;
            let line = !end && !regex.bytes && (c == '\n' || c == '\r' && text.get(at + 1) == Some(&b'\n'));
            let (lowered, now) = (if regex.fold { lower(c) } else { c }, core::mem::take(&mut self.now));
            self.next.dense.clear();
            for (index, &pc) in now.dense.iter().enumerate() {
                let takes = match regex.program[pc as usize] {
                    Op::Char(want) => lowered == want,
                    Op::Any => !line,
                    Op::Class(class) => { let class = &regex.classes[class as usize]; if line { false } else if c.is_ascii() { class.ascii[c as usize] } else { class.holds(c, regex.fold) } }
                    Op::Match => {
                        self.found = [NONE; 2 * GROUPS];
                        self.found[..width].copy_from_slice(&now.kept[index * width..][..width]);
                        matched = true;
                        break; // those after it are not preferred to it
                    }
                    _ => continue,
                };
                if end || !takes { continue; }
                let mut kept = [NONE; 2 * GROUPS];
                kept[..width].copy_from_slice(&now.kept[index * width..][..width]);
                self.follow(text, base, at + len, pc + 1, &mut kept);
            }
            self.now = core::mem::replace(&mut self.next, now);
            if end { break; }
            at += len;
        }
        way.matched = matched;
        Ok(true)
    }

    /// The match after the one that ended at `end`, for going through them all: an empty one right there is passed over.
    pub fn after(&mut self, text: &[u8], end: usize, stop: &mut dyn FnMut() -> bool) -> Result<Option<(usize, usize)>, Stopped> {
        match self.find(text, end, stop)? {
            Some((start, to)) if start == end && to == end => if end < text.len() { self.find(text, end + self.regex.decode(text, end).1, stop) } else { Ok(None) },
            found => Ok(found),
        }
    }
    /// The same in a text that need not be in memory.
    pub fn after_in(&mut self, text: &dyn Text, end: usize, stop: &mut dyn FnMut() -> bool) -> Result<Option<(usize, usize)>, Stopped> {
        match self.find_in(text, end, stop)? {
            Some((start, to)) if start == end && to == end => {
                let mut next = [0; 4];
                let got = text.read(end, &mut next);
                if got > 0 { self.find_in(text, end + self.regex.decode(&next[..got], 0).1, stop) } else { Ok(None) }
            }
            found => Ok(found),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part { Text(Vec<u8>), Group(usize) }

/// What a match is replaced with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replacement { parts: Vec<Part> }

impl Replacement {
    /// Bytes written in hexadecimal.
    pub fn bytes(text: &str) -> Result<Self, Error> {
        let bytes = hexadecimal(text)?.into_iter().collect::<Option<Vec<u8>>>().ok_or(Error { at: text.chars().position(|c| c == '?').unwrap_or(0), why: "?? is only for what is found" })?;
        Ok(Self { parts: vec![Part::Text(bytes)] })
    }

    /// `text` as it is.
    pub fn literal(text: &str) -> Self { Self { parts: vec![Part::Text(text.as_bytes().to_vec())] } }

    /// `$1` to `$9` and `${1}` are the match's groups, `$0` and `$&` all of it, `$$` a `$`; `\n` is `newline`, `\t` a tab, and a
    /// `\` before a sign that sign.
    pub fn new(text: &str, regex: &Regex, newline: &str) -> Result<Self, Error> {
        let chars: Vec<char> = text.chars().collect();
        let (mut parts, mut plain, mut at) = (Vec::new(), Vec::new(), 0);
        while at < chars.len() {
            let (c, start) = (chars[at], at);
            at += 1;
            let next = chars.get(at).copied();
            let braced = next == Some('{') && chars.get(at + 2) == Some(&'}');
            let group = match (c, if braced { chars[at + 1] } else { next.unwrap_or(' ') }) { ('$', '&') if !braced => Some(0), ('$', digit) => digit.to_digit(10), _ => None };
            if let Some(group) = group {
                if group as usize > regex.groups() { return Err(Error { at: start, why: "there is no such group in the expression" }); }
                if !plain.is_empty() { parts.push(Part::Text(core::mem::take(&mut plain))); }
                parts.push(Part::Group(group as usize));
                at += if braced { 3 } else { 1 };
                continue;
            }
            let c = match (c, next) {
                ('$', Some('$')) => { at += 1; '$' }
                ('\\', None) => return Err(Error { at: start, why: "a \\ with nothing after it" }),
                ('\\', Some('n')) => { at += 1; plain.extend_from_slice(newline.as_bytes()); continue; }
                ('\\', Some('t')) => { at += 1; '\t' }
                ('\\', Some(c)) if c.is_alphanumeric() => return Err(Error { at: start, why: "no such \\ letter" }),
                ('\\', Some(c)) => { at += 1; c }
                (c, _) => c,
            };
            plain.extend_from_slice(c.encode_utf8(&mut [0u8; 4]).as_bytes());
        }
        if !plain.is_empty() { parts.push(Part::Text(plain)); }
        Ok(Self { parts })
    }

    /// Appends what `search`'s last match in `text` is replaced with to `out`; false once that would be over `limit` bytes, or
    /// over what memory has.
    #[must_use]
    pub fn write(&self, search: &Search, text: &dyn Text, out: &mut Vec<u8>, limit: usize) -> bool {
        self.parts.iter().all(|part| {
            let (start, end) = match part { Part::Text(bytes) => (0, bytes.len()), Part::Group(index) => search.group(*index).unwrap_or((0, 0)) };
            let begin = out.len();
            if begin + end - start > limit || out.try_reserve(end - start).is_err() { return false; }
            match part {
                Part::Text(bytes) => out.extend_from_slice(bytes),
                Part::Group(_) => { out.resize(begin + end - start, 0); let got = text.read(start, &mut out[begin..]); out.truncate(begin + got); }
            }
            true
        })
    }
}
