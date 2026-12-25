//! What a book's style sheets say that a page of cells can show (266-APP-0278): what is slanted, bold, struck out,
//! raised or not shown, and where lines stand. A rule is found by the names, the classes and the id of an element and of
//! those around it; a rule that asks for anything else is passed over, and so is every other property. No system calls:
//! tested on the host by tests/read_host.rs.
use crate::book::Align;
use alloc::vec::Vec;

/// Rules of all the sheets of a book, elements one of them asks for, and classes of an element, at most.
const RULES: usize = 20_000;
const CHAIN: usize = 6;
const CLASSES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raised { No, Up, Down }

/// The properties that are said, by one rule or by all that an element has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Says { pub slanted: Option<bool>, pub bold: Option<bool>, pub struck: Option<bool>, pub align: Option<Align>, pub hidden: Option<bool>, pub raised: Option<Raised>, /** A list without its marks. */ pub unmarked: Option<bool>, /** An item that is none of a list's. */ pub plain: Option<bool> }

impl Says {
    /// What declarations say: those of a rule or of a `style` attribute.
    pub fn of(declarations: &[u8]) -> Self {
        let mut says = Self::default();
        for one in declarations.split(|&b| b == b';') {
            let Some(colon) = one.iter().position(|&b| b == b':') else { continue };
            let (name, value) = (one[..colon].trim_ascii(), &one[colon + 1..]);
            let value = value.iter().position(|&b| b == b'!').map_or(value, |at| &value[..at]).trim_ascii();
            let is = |what: &str| value.eq_ignore_ascii_case(what.as_bytes());
            let has = |what: &str| value.split(|b| b.is_ascii_whitespace() || *b == b',').any(|word| word.eq_ignore_ascii_case(what.as_bytes()));
            let named = |what: &str| name.eq_ignore_ascii_case(what.as_bytes());
            if named("font-style") { if has("italic") || has("oblique") { says.slanted = Some(true); } else if is("normal") { says.slanted = Some(false); } }
            else if named("font-weight") { says.bold = weight(value).or(says.bold); }
            else if named("font") {
                let first = value.split(|b| b.is_ascii_whitespace());
                says.slanted = Some(has("italic") || has("oblique"));
                says.bold = Some(first.take(3).any(|word| weight(word) == Some(true)));
            }
            else if named("text-align") { says.align = if is("center") { Some(Align::Middle) } else if is("right") || is("end") { Some(Align::Right) } else if is("inherit") { says.align } else { Some(Align::Own) }; }
            else if named("text-decoration") || named("text-decoration-line") { says.struck = Some(has("line-through")); }
            else if named("display") { says.hidden = Some(is("none")); says.plain = Some(!is("list-item")); }
            else if named("visibility") { if is("hidden") || is("collapse") { says.hidden = Some(true); } }
            else if named("vertical-align") { says.raised = Some(raised(value)); }
            else if named("list-style-type") || named("list-style") { says.unmarked = Some(has("none")); }
        }
        says
    }

    /// These, and those of `other` where it says anything.
    pub fn then(self, other: Self) -> Self {
        Self { slanted: other.slanted.or(self.slanted), bold: other.bold.or(self.bold), struck: other.struck.or(self.struck), align: other.align.or(self.align), hidden: other.hidden.or(self.hidden), raised: other.raised.or(self.raised), unmarked: other.unmarked.or(self.unmarked), plain: other.plain.or(self.plain) }
    }
}

// By a word, or by a length above the line or under it.
fn raised(value: &[u8]) -> Raised {
    match value {
        b"super" | b"top" | b"text-top" => Raised::Up,
        b"sub" | b"bottom" | b"text-bottom" => Raised::Down,
        [b'-', ..] => Raised::Down,
        _ => if value.first().is_some_and(|b| b.is_ascii_digit() || *b == b'.') && value.iter().any(|b| (b'1'..=b'9').contains(b)) { Raised::Up } else { Raised::No },
    }
}

fn weight(value: &[u8]) -> Option<bool> {
    match value { b"bold" | b"bolder" | b"600" | b"700" | b"800" | b"900" => Some(true), b"normal" | b"lighter" | b"100" | b"200" | b"300" | b"400" | b"500" => Some(false), _ => None }
}

/// An element as rules see it: numbers made of its name, id and classes, 0 for none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Element { pub name: u32, id: u32, classes: [u32; CLASSES] }

/// The number of a name (`kind` 0, whatever its case), of an id (1) or of a class (2).
pub fn number(kind: u8, name: &[u8]) -> u32 {
    let folded = |b: u8| if kind == 0 { b.to_ascii_lowercase() } else { b };
    name.iter().fold((0x811C_9DC5 ^ kind as u32).wrapping_mul(0x0100_0193), |sum, &b| (sum ^ folded(b) as u32).wrapping_mul(0x0100_0193)) | 1
}

impl Element {
    pub fn new(name: &[u8], id: Option<&[u8]>, classes: Option<&[u8]>) -> Self {
        let mut element = Self { name: number(0, name), id: id.map_or(0, |id| number(1, id)), classes: [0; CLASSES] };
        let words = classes.unwrap_or(b"").split(|b| b.is_ascii_whitespace()).filter(|word| !word.is_empty());
        for (to, word) in element.classes.iter_mut().zip(words) { *to = number(2, word); }
        element
    }
    // Whether it is all that `asked` names.
    fn is(&self, asked: &Element) -> bool {
        (asked.name == 0 || asked.name == self.name) && (asked.id == 0 || asked.id == self.id) && asked.classes.iter().all(|class| *class == 0 || self.classes.contains(class))
    }
}

/// A rule for the last element of `chain`, found by `key`, the most particular of what it asks of it.
struct Rule { key: u32, sheet: u16, weight: u32, chain: Vec<Element>, says: Says }

#[derive(Default)]
pub struct Sheets { rules: Vec<Rule>, count: u16 }

impl Sheets {
    /// Reads a sheet and gives its number.
    pub fn add(&mut self, text: &[u8]) -> u16 {
        let sheet = self.count;
        self.count = self.count.saturating_add(1);
        let mut at = 0;
        while at < text.len() && self.rules.len() < RULES {
            let Some((names, end)) = until(text, at, b"{;}") else { break };
            at = end + 1;
            if text[end] != b'{' { continue; }
            // An @media, an @font-face and the like, with all they hold.
            if names.trim_ascii_start().starts_with(b"@") { at = past(text, end); continue; }
            let (said, end) = until(text, at, b"}").unwrap_or((plain(&text[at..]), text.len()));
            at = end + 1;
            let says = Says::of(&said);
            if says == Says::default() { continue; }
            for one in names.split(|&b| b == b',') {
                if let Some((key, weight, chain)) = selector(one) { self.rules.push(Rule { key, sheet, weight, chain, says }); }
            }
        }
        // Rules of one weight keep their order: a later one says more.
        self.rules.sort_by_key(|rule| (rule.key, rule.sheet, rule.weight));
        sheet
    }

    /// What the sheets `active` say of an element within those of `path`: what weighs more, over what weighs less.
    pub fn says(&self, active: &[u16], path: impl DoubleEndedIterator<Item = Element> + Clone, element: &Element) -> Says {
        if self.rules.is_empty() { return Says::default(); }
        let mut found: Vec<(u32, usize, usize)> = Vec::new();
        for key in [0, element.name, element.id].into_iter().chain(element.classes).enumerate().filter(|&(i, key)| i == 0 || key != 0).map(|one| one.1) {
            for (place, sheet) in active.iter().enumerate() {
                let from = self.rules.partition_point(|rule| (rule.key, rule.sheet) < (key, *sheet));
                for (at, rule) in self.rules.iter().enumerate().skip(from).take_while(|(_, rule)| (rule.key, rule.sheet) == (key, *sheet)) {
                    if rule.of(path.clone(), element) { found.push((rule.weight, place, at)); }
                }
            }
        }
        found.sort_unstable();
        found.into_iter().fold(Says::default(), |says, (.., at)| says.then(self.rules[at].says))
    }
}

impl Rule {
    // Whether the element is the last it asks for, and the others are around it in their order.
    fn of(&self, path: impl DoubleEndedIterator<Item = Element>, element: &Element) -> bool {
        let Some((last, around)) = self.chain.split_last() else { return false };
        if !element.is(last) { return false; }
        let mut around = around.iter().rev().peekable();
        for outer in path.rev() {
            let Some(asked) = around.peek() else { return true };
            if outer.is(asked) { around.next(); }
        }
        around.peek().is_none()
    }
}

// The text from `at` to the first of `ends`, without comments, and where that is; quotes are respected.
fn until(text: &[u8], mut at: usize, ends: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut out = Vec::new();
    let mut quote = None;
    while at < text.len() {
        let byte = text[at];
        match quote {
            Some(open) => if byte == open || byte == b'\n' { quote = None; },
            None if byte == b'/' && text.get(at + 1) == Some(&b'*') => { at += 2 + text[at + 2..].windows(2).position(|two| two == b"*/")? + 2; continue; }
            None if ends.contains(&byte) => return Some((out, at)),
            None => if matches!(byte, b'"' | b'\'') { quote = Some(byte); },
        }
        out.push(byte);
        at += 1;
    }
    None
}

// The same to the end of a sheet that was cut short.
fn plain(text: &[u8]) -> Vec<u8> { text.iter().copied().take_while(|&b| b != b'}').collect() }

// Past the } of the { at `open`.
fn past(text: &[u8], open: usize) -> usize {
    let (mut at, mut depth) = (open + 1, 1);
    while depth > 0 {
        let Some((_, end)) = until(text, at, b"{}") else { return text.len() };
        depth = if text[end] == b'{' { depth + 1 } else { depth - 1 };
        at = end + 1;
    }
    at
}

// A selector as the elements it asks for from the outermost in, its key and its weight. A `>` is taken for a space.
fn selector(text: &[u8]) -> Option<(u32, u32, Vec<Element>)> {
    let mut chain = Vec::new();
    let mut weight = 0;
    for one in text.split(|b| b.is_ascii_whitespace() || *b == b'>').filter(|one| !one.is_empty()) {
        if chain.len() == CHAIN { return None; }
        let mut element = Element::default();
        let (mut classes, mut at) = (0, 0);
        while at < one.len() {
            let kind = match one[at] { b'#' => 1, b'.' => 2, _ if at == 0 => 0, _ => return None };
            let from = at + (kind != 0) as usize;
            let to = one[from..].iter().position(|b| matches!(b, b'#' | b'.')).map_or(one.len(), |end| from + end);
            let name = &one[from..to];
            if kind == 0 && name == b"*" { at = to; continue; }
            if name.is_empty() || !name.iter().all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_') || b >= 0x80) { return None; }
            let number = number(kind, name);
            match kind { 0 => element.name = number, 1 => element.id = number, _ => { *element.classes.get_mut(classes)? = number; classes += 1; } }
            weight += [1, 1 << 16, 1 << 8][kind as usize];
            at = to;
        }
        chain.push(element);
    }
    let last = chain.last()?;
    Some((if last.classes[0] != 0 { last.classes[0] } else if last.id != 0 { last.id } else { last.name }, weight, chain))
}
