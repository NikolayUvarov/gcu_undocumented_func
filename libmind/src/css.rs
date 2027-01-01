//! What the style sheets of a book or a web page say that `read` or `write` can show (266-APP-0278, 258-APP-0353): what is
//! slanted, bold, underlined, struck out, raised, coloured or not shown, where lines stand and pages begin. A rule is found by
//! the names, the classes and the id of an element and of those around it; a rule that asks for anything else is passed over,
//! and so is every other property. The fonts a sheet brings are told too, for pages set in them (266-APP-0326). No system
//! calls: tested on the host by tests/read_host.rs and tests/write_web_host.rs.
use alloc::vec::Vec;

/// Rules of all the sheets of a document, elements one of them asks for, and classes of an element, at most.
const RULES: usize = 20_000;
const CHAIN: usize = 6;
const CLASSES: usize = 4;
/// Fonts a book brings, files one of them is looked for in, and names of fonts one after another, at most.
pub const FONTS: usize = 64;
const FILES: usize = 4;
const NAMES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raised { No, Up, Down, /** At the top of its line, or above it by a length. */ High, Low }
/// What spaces and the ends of lines are: one space, or lines that end there, or all of them as they stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum White { Folded, Lines, Kept }
/// Where lines stand; `Left` is where they begin, too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align { Left, Middle, Right, Both }
/// A colour, or that there is none.
pub type Paint = Option<[u8; 3]>;

/// The properties that are said, by one rule or by all that an element has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Says { /** All letters are shown as capitals. */ pub capitals: Option<bool>, /** Small letters are shown as small capitals. */ pub small: Option<bool>, pub slanted: Option<bool>, pub bold: Option<bool>, pub struck: Option<bool>, pub underlined: Option<bool>, pub colour: Option<Paint>, pub behind: Option<Paint>, /** A page begins with it, or after it. */ pub page: Option<bool>, pub page_after: Option<bool>, pub white: Option<White>, pub align: Option<Align>, pub hidden: Option<bool>, pub raised: Option<Raised>, /** A list without its marks. */ pub unmarked: Option<bool>, /** The names of the fonts wanted, the first before the others. */ pub family: Option<[u32; NAMES]>, /** An item that is none of a list's. */ pub plain: Option<bool> }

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
            else if named("text-align") { says.align = if is("center") || is("-webkit-center") { Some(Align::Middle) } else if is("right") || is("end") { Some(Align::Right) } else if is("inherit") { says.align } else if is("justify") { Some(Align::Both) } else { Some(Align::Left) }; }
            else if named("text-decoration") || named("text-decoration-line") { (says.struck, says.underlined) = (Some(has("line-through")), Some(has("underline"))); }
            else if named("color") { says.colour = colour(value).or(says.colour); }
            else if named("background-color") || named("background") { says.behind = parts(value).find_map(colour).or(if is("none") { Some(None) } else { says.behind }); }
            else if named("page-break-before") || named("break-before") { says.page = Some(paged(value)); }
            else if named("page-break-after") || named("break-after") { says.page_after = Some(paged(value)); }
            else if named("white-space") { says.white = if is("pre") || is("pre-wrap") || is("break-spaces") { Some(White::Kept) } else if is("pre-line") { Some(White::Lines) } else { Some(White::Folded) }; }
            else if named("display") { says.hidden = Some(is("none")); says.plain = Some(!is("list-item")); }
            else if named("visibility") { if is("hidden") || is("collapse") { says.hidden = Some(true); } }
            else if named("text-transform") { says.capitals = Some(is("uppercase")); }
            else if named("font-variant") || named("font-variant-caps") { says.small = Some(has("small-caps") || has("all-small-caps")); }
            else if named("vertical-align") { says.raised = Some(raised(value)); }
            else if named("list-style-type") || named("list-style") { says.unmarked = Some(has("none")); }
        }
        says
    }

    /// These, and those of `other` where it says anything.
    pub fn then(self, other: Self) -> Self {
        Self { capitals: other.capitals.or(self.capitals), small: other.small.or(self.small), slanted: other.slanted.or(self.slanted), bold: other.bold.or(self.bold), struck: other.struck.or(self.struck), underlined: other.underlined.or(self.underlined), colour: other.colour.or(self.colour), behind: other.behind.or(self.behind), page: other.page.or(self.page), page_after: other.page_after.or(self.page_after), white: other.white.or(self.white), align: other.align.or(self.align), hidden: other.hidden.or(self.hidden), raised: other.raised.or(self.raised), unmarked: other.unmarked.or(self.unmarked), plain: other.plain.or(self.plain), family: other.family.or(self.family) }
    }
}

/// The declarations of a rule or of a `style` attribute: their names and their values.
pub fn declared(text: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    text.split(|&b| b == b';').filter_map(|one| {
        let colon = one.iter().position(|&b| b == b':')?;
        let value = &one[colon + 1..];
        Some((one[..colon].trim_ascii(), value.iter().position(|&b| b == b'!').map_or(value, |at| &value[..at]).trim_ascii()))
    })
}

fn paged(value: &[u8]) -> bool { [&b"always"[..], b"page", b"left", b"right", b"recto", b"verso"].iter().any(|word| value.eq_ignore_ascii_case(word)) }

// The parts of a value: what is in brackets is of one part.
fn parts(value: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut depth = 0;
    value.split(move |&b| { match b { b'(' => depth += 1, b')' => depth -= 1, _ => {} } depth <= 0 && b.is_ascii_whitespace() }).filter(|part| !part.is_empty())
}

/// A colour by its name or its numbers; none for anything else. What nothing is seen of is no colour.
pub fn colour(value: &[u8]) -> Option<Paint> {
    if let Some(hex) = value.strip_prefix(b"#") {
        let mut digits = [0; 8];
        for (to, &digit) in digits.iter_mut().zip(hex) { *to = (digit as char).to_digit(16)? as u8; }
        let two = |at: usize| digits[at] << 4 | digits[at + 1];
        return match hex.len() {
            3 | 4 => Some((hex.len() == 3 || digits[3] > 0).then(|| [digits[0] * 17, digits[1] * 17, digits[2] * 17])),
            6 | 8 => Some((hex.len() == 6 || two(6) > 0).then(|| [two(0), two(2), two(4)])),
            _ => None,
        };
    }
    if let Some((name, inside)) = value.iter().position(|&b| b == b'(').map(|at| (&value[..at], &value[at + 1..])) {
        let of = |names: [&str; 2]| names.iter().any(|other| name.eq_ignore_ascii_case(other.as_bytes()));
        let (mut numbers, mut found) = ([0.0f32; 4], 0);
        let sharp = of(["hsl", "hsla"]);
        if !sharp && !of(["rgb", "rgba"]) { return None; }
        for word in inside.split(|b| b.is_ascii_whitespace() || matches!(b, b',' | b'/' | b')')).filter(|word| !word.is_empty()).take(4) {
            let word = core::str::from_utf8(word).ok()?;
            let number: f32 = word.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%').parse().ok()?;
            numbers[found] = if word.ends_with('%') { number / 100.0 * if found < 3 && !sharp { 255.0 } else { 1.0 } } else { number };
            found += 1;
        }
        if found < 3 { return None; }
        if found == 4 && numbers[3] <= 0.0 { return Some(None); }
        let [a, b, c, _] = numbers;
        if !sharp { return Some(Some([a, b, c].map(|part| (part + 0.5) as u8))); }
        // The hue in sixths of its circle.
        let turned = |by: f32| { let mut sixth = a / 60.0 + by; for _ in 0..6 { if sixth < 0.0 { sixth += 6.0; } if sixth >= 6.0 { sixth -= 6.0; } } sixth };
        let (most, least) = { let wide = b.clamp(0.0, 1.0) * if c < 0.5 { c } else { 1.0 - c }; (c + wide, c - wide) };
        let part = |by: f32| { let sixth = turned(by); let rise = if sixth < 1.0 { sixth } else if sixth < 3.0 { 1.0 } else if sixth < 4.0 { 4.0 - sixth } else { 0.0 }; ((least + (most - least) * rise) * 255.0 + 0.5) as u8 };
        return Some(Some([part(2.0), part(0.0), part(-2.0)]));
    }
    if value.eq_ignore_ascii_case(b"transparent") { return Some(None); }
    let mut words = NAMED.split(' ');
    while let (Some(name), Some(hex)) = (words.next(), words.next()) { if value.eq_ignore_ascii_case(name.as_bytes()) { let n = u32::from_str_radix(hex, 16).ok()?; return Some(Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])); } }
    None
}
// The names of colours in CSS Color 4, section 6.1.
const NAMED: &str = "aliceblue f0f8ff antiquewhite faebd7 aqua 00ffff aquamarine 7fffd4 azure f0ffff beige f5f5dc bisque ffe4c4 black 000000 blanchedalmond ffebcd blue 0000ff blueviolet 8a2be2 brown a52a2a \
    burlywood deb887 cadetblue 5f9ea0 chartreuse 7fff00 chocolate d2691e coral ff7f50 cornflowerblue 6495ed cornsilk fff8dc crimson dc143c cyan 00ffff darkblue 00008b darkcyan 008b8b darkgoldenrod b8860b \
    darkgray a9a9a9 darkgreen 006400 darkgrey a9a9a9 darkkhaki bdb76b darkmagenta 8b008b darkolivegreen 556b2f darkorange ff8c00 darkorchid 9932cc darkred 8b0000 darksalmon e9967a darkseagreen 8fbc8f \
    darkslateblue 483d8b darkslategray 2f4f4f darkslategrey 2f4f4f darkturquoise 00ced1 darkviolet 9400d3 deeppink ff1493 deepskyblue 00bfff dimgray 696969 dimgrey 696969 dodgerblue 1e90ff \
    firebrick b22222 floralwhite fffaf0 forestgreen 228b22 fuchsia ff00ff gainsboro dcdcdc ghostwhite f8f8ff gold ffd700 goldenrod daa520 gray 808080 green 008000 greenyellow adff2f grey 808080 \
    honeydew f0fff0 hotpink ff69b4 indianred cd5c5c indigo 4b0082 ivory fffff0 khaki f0e68c lavender e6e6fa lavenderblush fff0f5 lawngreen 7cfc00 lemonchiffon fffacd lightblue add8e6 lightcoral f08080 \
    lightcyan e0ffff lightgoldenrodyellow fafad2 lightgray d3d3d3 lightgreen 90ee90 lightgrey d3d3d3 lightpink ffb6c1 lightsalmon ffa07a lightseagreen 20b2aa lightskyblue 87cefa lightslategray 778899 \
    lightslategrey 778899 lightsteelblue b0c4de lightyellow ffffe0 lime 00ff00 limegreen 32cd32 linen faf0e6 magenta ff00ff maroon 800000 mediumaquamarine 66cdaa mediumblue 0000cd mediumorchid ba55d3 \
    mediumpurple 9370db mediumseagreen 3cb371 mediumslateblue 7b68ee mediumspringgreen 00fa9a mediumturquoise 48d1cc mediumvioletred c71585 midnightblue 191970 mintcream f5fffa mistyrose ffe4e1 \
    moccasin ffe4b5 navajowhite ffdead navy 000080 oldlace fdf5e6 olive 808000 olivedrab 6b8e23 orange ffa500 orangered ff4500 orchid da70d6 palegoldenrod eee8aa palegreen 98fb98 paleturquoise afeeee \
    palevioletred db7093 papayawhip ffefd5 peachpuff ffdab9 peru cd853f pink ffc0cb plum dda0dd powderblue b0e0e6 purple 800080 rebeccapurple 663399 red ff0000 rosybrown bc8f8f royalblue 4169e1 \
    saddlebrown 8b4513 salmon fa8072 sandybrown f4a460 seagreen 2e8b57 seashell fff5ee sienna a0522d silver c0c0c0 skyblue 87ceeb slateblue 6a5acd slategray 708090 slategrey 708090 snow fffafa \
    springgreen 00ff7f steelblue 4682b4 tan d2b48c teal 008080 thistle d8bfd8 tomato ff6347 turquoise 40e0d0 violet ee82ee wheat f5deb3 white ffffff whitesmoke f5f5f5 yellow ffff00 yellowgreen 9acd32";

// By a word, or by a length above the line or under it.
fn raised(value: &[u8]) -> Raised {
    match value {
        b"super" => Raised::Up,
        b"sub" => Raised::Down,
        b"top" | b"text-top" => Raised::High,
        b"bottom" | b"text-bottom" | [b'-', ..] => Raised::Low,
        _ => if value.first().is_some_and(|b| b.is_ascii_digit() || *b == b'.') && value.iter().any(|b| (b'1'..=b'9').contains(b)) { Raised::High } else { Raised::No },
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

/// A font a sheet brings: the number of its family's name, how bold it is (400: plain), whether it is slanted, and the links to its files as the sheet has them.
pub struct Brought { pub family: u32, pub weight: u16, pub slanted: bool, pub files: Vec<Vec<u8>> }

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
                if names.trim_ascii().eq_ignore_ascii_case(b"@font-face") { if let Some(one) = until(text, at, b"}").and_then(|(said, _)| brought(&said)).filter(|_| self.brought.len() < FONTS) { self.families.push(one.family); self.brought.push(one); } }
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
    let mut one = Brought { family: 0, weight: 400, slanted: false, files: Vec::new() };
    for (name, value) in declared(said) {
        let named = |what: &str| name.eq_ignore_ascii_case(what.as_bytes());
        if named("font-family") { one.family = families(value).map_or(0, |names| names[0]); }
        else if named("font-style") { one.slanted = !value.eq_ignore_ascii_case(b"normal"); }
        else if named("font-weight") { one.weight = heavy(value).unwrap_or(400); }
        else if named("src") { one.files = links(value); }
    }
    Some(one).filter(|one| one.family != 0 && !one.files.is_empty())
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
