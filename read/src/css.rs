//! What a book's style sheets say that a page of cells can show (266-APP-0278): what is slanted, bold, struck out,
//! raised or not shown, and where lines stand. A rule is found by the names, the classes and the id of an element and of
//! those around it; a rule that asks for anything else is passed over, and so is every other property. The fonts a sheet
//! brings are told too, for pages set in them (266-APP-0326). No system calls: tested on the host by tests/read_host.rs.
use crate::book::Align;
use alloc::vec::Vec;
use mind::faces::Typeface;

/// Rules of all the sheets of a book, elements one of them asks for, and classes of an element, at most.
const RULES: usize = 20_000;
const CHAIN: usize = 6;
const CLASSES: usize = 4;
/// Fonts a book brings, files one of them is looked for in, and names of fonts one after another, at most.
pub const FONTS: usize = 64;
const FILES: usize = 4;
const NAMES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raised { No, Up, Down }

/// The properties that are said, by one rule or by all that an element has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Says { pub slanted: Option<bool>, pub bold: Option<bool>, pub struck: Option<bool>, pub align: Option<Align>, pub hidden: Option<bool>, pub raised: Option<Raised>, /** A list without its marks. */ pub unmarked: Option<bool>, /** The names of the fonts wanted, the first before the others. */ pub family: Option<[u32; NAMES]>, /** An item that is none of a list's. */ pub plain: Option<bool> }

impl Says {
    /// What declarations say: those of a rule or of a `style` attribute.
    pub fn of(declarations: &[u8]) -> Self {
        let mut says = Self::default();
        for (name, value) in declared(declarations) {
            let is = |what: &str| value.eq_ignore_ascii_case(what.as_bytes());
            let has = |what: &str| value.split(|b| b.is_ascii_whitespace() || *b == b',').any(|word| word.eq_ignore_ascii_case(what.as_bytes()));
            let named = |what: &str| name.eq_ignore_ascii_case(what.as_bytes());
            if named("font-style") { if has("italic") || has("oblique") { says.slanted = Some(true); } else if is("normal") { says.slanted = Some(false); } }
            else if named("font-weight") { says.bold = weight(value).or(says.bold); }
            else if named("font") {
                let first = value.split(|b| b.is_ascii_whitespace());
                says.slanted = Some(has("italic") || has("oblique"));
                says.bold = Some(first.take(3).any(|word| weight(word) == Some(true)));
                says.family = sized(value).and_then(families).or(says.family);
            }
            else if named("font-family") { says.family = families(value).or(says.family); }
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
        Self { slanted: other.slanted.or(self.slanted), bold: other.bold.or(self.bold), struck: other.struck.or(self.struck), align: other.align.or(self.align), hidden: other.hidden.or(self.hidden), raised: other.raised.or(self.raised), unmarked: other.unmarked.or(self.unmarked), plain: other.plain.or(self.plain), family: other.family.or(self.family) }
    }
}

// The declarations of a rule: their names and their values.
fn declared(text: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    text.split(|&b| b == b';').filter_map(|one| {
        let colon = one.iter().position(|&b| b == b':')?;
        let value = &one[colon + 1..];
        Some((one[..colon].trim_ascii(), value.iter().position(|&b| b == b'!').map_or(value, |at| &value[..at]).trim_ascii()))
    })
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

fn weight(value: &[u8]) -> Option<bool> { if value == b"lighter" { Some(false) } else { heavy(value).map(|weight| weight >= 600) } }
// By a word, or a number of hundreds.
fn heavy(value: &[u8]) -> Option<u16> {
    match value { b"normal" => Some(400), b"bold" | b"bolder" => Some(700), [hundreds @ b'1'..=b'9', b'0', b'0'] => Some((hundreds - b'0') as u16 * 100), _ => None }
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

/// A font a sheet brings, and the links to its files as the sheet has them.
pub struct Brought { pub face: Typeface, pub files: Vec<Vec<u8>> }

#[derive(Default)]
pub struct Sheets { rules: Vec<Rule>, count: u16, /** The fonts the sheet added last brings. */ pub brought: Vec<Brought>, families: Vec<u32> }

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
            // An @media and the like, with all they hold; but for a font.
            if names.trim_ascii_start().starts_with(b"@") {
                if names.trim_ascii().eq_ignore_ascii_case(b"@font-face") { if let Some(one) = until(text, at, b"}").and_then(|(said, _)| brought(&said)).filter(|_| self.brought.len() < FONTS) { self.families.push(one.face.family); self.brought.push(one); } }
                at = past(text, end);
                continue;
            }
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

    /// The first of the names wanted that a font of the book has, 0 for none.
    pub fn family(&self, names: &[u32]) -> u32 { names.iter().copied().find(|name| self.families.contains(name)).unwrap_or(0) }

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

// What an @font-face says: nothing without a name or a file.
fn brought(said: &[u8]) -> Option<Brought> {
    let mut one = Brought { face: Typeface { weight: 400, ..Typeface::default() }, files: Vec::new() };
    for (name, value) in declared(said) {
        let named = |what: &str| name.eq_ignore_ascii_case(what.as_bytes());
        if named("font-family") { one.face.family = families(value).map_or(0, |names| names[0]); }
        else if named("font-style") { one.face.slanted = !value.eq_ignore_ascii_case(b"normal"); }
        else if named("font-weight") { one.face.weight = heavy(value).unwrap_or(400); }
        else if named("src") { one.files = links(value); }
    }
    Some(one).filter(|one| one.face.family != 0 && !one.files.is_empty())
}

// The links of a `src`, in their order.
fn links(value: &[u8]) -> Vec<Vec<u8>> {
    let (mut all, mut at) = (Vec::new(), 0);
    while let Some(from) = value[at..].windows(4).position(|four| four.eq_ignore_ascii_case(b"url(")).map(|n| at + n + 4) {
        let to = value[from..].iter().position(|&b| b == b')').map_or(value.len(), |n| from + n);
        let link = bare(&value[from..to]);
        if all.len() < FILES && !link.is_empty() { all.push(link.to_vec()); }
        at = to;
    }
    all
}

// The names of a list of fonts by their numbers; none for one that is taken from around the element.
fn families(value: &[u8]) -> Option<[u32; NAMES]> {
    if [&b"inherit"[..], b"unset"].iter().any(|word| value.eq_ignore_ascii_case(word)) { return None; }
    let mut names = [0; NAMES];
    for (to, name) in names.iter_mut().zip(value.split(|&b| b == b',').map(bare).filter(|name| !name.is_empty())) { *to = number(0, name); }
    Some(names)
}
// What is in a `font` after its size: the names.
fn sized(value: &[u8]) -> Option<&[u8]> {
    let mut at = 0;
    for word in value.split(|b| b.is_ascii_whitespace()) {
        at = (at + word.len() + 1).min(value.len());
        let size = word.first().is_some_and(|b| b.is_ascii_digit() || *b == b'.') && heavy(word).is_none();
        if size || [&b"small"[..], b"medium", b"large", b"smaller", b"larger", b"x-small", b"x-large", b"xx-small", b"xx-large"].iter().any(|size| word.eq_ignore_ascii_case(size)) { return Some(&value[at..]).filter(|names| !names.is_empty()); }
    }
    None
}
// Without spaces and quotes around it.
fn bare(text: &[u8]) -> &[u8] {
    let text = text.trim_ascii();
    match text { [open @ (b'"' | b'\''), inside @ .., close] if open == close => inside.trim_ascii(), _ => text }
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
