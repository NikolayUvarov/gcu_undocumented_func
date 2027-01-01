//! The words of a block of Markdown read into text with looks, as CommonMark 0.31.2 says (258-APP-0338): each step goes
//! forward, so that no text takes longer than its length allows.
use crate::attributes;
use crate::boxes::Boxed;
use crate::changes::{hand, Changes, CHANGE};
use crate::comments::COMMENT;
use crate::doc::*;
use crate::hypertext;
use crate::pose::Pose;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use mind::html::whatwg::decode_char_ref;

/// What of the rest of the file a block's words may name.
pub struct Context<'a> { pub definitions: &'a [(String, String, String, usize)], pub known: &'a BTreeMap<String, usize>, pub notes: BTreeMap<String, Id>, pub own: bool, /** The notes that a sign with braces makes boxes: none, where a box is not called. */ pub boxes: BTreeSet<Id> }

pub fn blank(text: &str) -> bool { text.bytes().all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r')) }

/// Whether nothing comes in a paragraph's text but what is said of its end.
fn last(mut text: &str) -> bool {
    for _ in 0..4 {
        if blank(text) { return true; }
        let Some(next) = text.strip_prefix("[]").and_then(|rest| attributes::done(rest).filter(|(done, _)| done.ends).map(|(_, used)| &rest[used..])) else { return false };
        text = next;
    }
    false
}

/// A name as names of links are compared.
pub fn folded(name: &str) -> String {
    let words: Vec<&str> = name.split([' ', '\t', '\n', '\r']).filter(|word| !word.is_empty()).collect();
    words.join(" ").to_lowercase().to_uppercase()
}

pub fn punctuation(c: char) -> bool { c.is_ascii_punctuation() || !(c.is_ascii() || c.is_alphanumeric() || c.is_whitespace() || c.is_control() || mind::shape::mark(c) || c == OBJECT) }

/// The character an `&…;` stands for, and its length.
pub fn entity(text: &str) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let end = bytes.iter().take(40).position(|&byte| byte == b';')?;
    let name = &bytes[1..end];
    let right = match name {
        [b'#', b'x' | b'X', digits @ ..] => (1..=6).contains(&digits.len()) && digits.iter().all(u8::is_ascii_hexdigit),
        [b'#', digits @ ..] => (1..=7).contains(&digits.len()) && digits.iter().all(u8::is_ascii_digit),
        _ => name.len() > 1 && name.iter().all(u8::is_ascii_alphanumeric),
    };
    let mut out = [0; 8];
    let (used, length) = right.then(|| decode_char_ref(&bytes[1..=end], false, &mut out)).flatten()?;
    (used == end).then(|| (String::from_utf8_lossy(&out[..length]).into_owned(), end + 1))
}

/// A text with its `\` and `&…;` read.
pub fn unescaped(text: &str) -> String {
    if !text.contains(['\\', '&']) { return text.to_string(); }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let next = text.as_bytes().get(at + 1);
        if c == '\\' && next.is_some_and(u8::is_ascii_punctuation) { out.push(text.as_bytes()[at + 1] as char); at += 2; continue; }
        if c == '&' { if let Some((meant, length)) = entity(&text[at..]) { out.push_str(&meant); at += length; continue; } }
        out.push(c);
        at += c.len_utf8();
    }
    out
}

/// A text with only its `&…;` read.
pub fn decoded(text: &str) -> String {
    let (mut out, mut from) = (String::with_capacity(text.len()), 0);
    while let Some(at) = text[from..].find('&').map(|at| from + at) {
        out.push_str(&text[from..at]);
        from = at;
        match entity(&text[at..]) { Some((meant, length)) => { out.push_str(&meant); from += length; } None => { out.push('&'); from += 1; } }
    }
    out + &text[from..]
}

/// Past spaces and at most one line's end.
fn gap(text: &str, mut at: usize) -> usize {
    let bytes = text.as_bytes();
    let mut lines = 0;
    while let Some(byte) = bytes.get(at) { match byte { b' ' | b'\t' => {} b'\n' if lines == 0 => lines = 1, _ => break } at += 1; }
    at
}

/// The name in brackets at `at`, and where it ends.
fn label(text: &str, at: usize) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(at) != Some(&b'[') { return None; }
    let mut end = at + 1;
    loop {
        match bytes.get(end)? { b'\\' => end += 1, b'[' => return None, b']' => break, _ => {} }
        end += 1;
        if end > at + 1001 { return None; }
    }
    Some((text.get(at + 1..end)?, end + 1))
}

/// Where a link leads, written at `at`, and where that ends.
fn destination(text: &str, at: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let mut end = at;
    if bytes.get(at) == Some(&b'<') {
        loop { end += 1; match bytes.get(end)? { b'\\' if bytes.get(end + 1).is_some_and(u8::is_ascii_punctuation) => end += 1, b'\n' | b'<' => return None, b'>' => break, _ => {} } }
        return Some((unescaped(&text[at + 1..end]), end + 1));
    }
    let mut open = 0;
    while let Some(&byte) = bytes.get(end) {
        match byte {
            b'\\' if bytes.get(end + 1).is_some_and(u8::is_ascii_punctuation) => end += 1,
            b'(' => { open += 1; if open > 32 { return None; } }
            b')' if open == 0 => break,
            b')' => open -= 1,
            0..=b' ' | 0x7F => break,
            _ => {}
        }
        end += 1;
    }
    if open > 0 || (end == at && bytes.get(at) != Some(&b')')) { return None; }
    Some((unescaped(&text[at..end]), end))
}

fn title(text: &str, at: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let closes = match bytes.get(at)? { b'"' => b'"', b'\'' => b'\'', b'(' => b')', _ => return None };
    let mut end = at + 1;
    loop { match *bytes.get(end)? { b'\\' => end += 1, byte if byte == closes => break, b'(' if closes == b')' => return None, _ => {} } end += 1; }
    Some((unescaped(text.get(at + 1..end)?), end + 1))
}

/// A definition of a link's name a text begins with: the name, where it leads, its title, and the bytes it takes.
pub fn definition(text: &str) -> Option<(String, String, String, usize)> {
    let (name, at) = label(text, 0)?;
    if blank(name) || text.as_bytes().get(at) != Some(&b':') { return None; }
    let from = gap(text, at + 1);
    let (to, end) = destination(text, from).filter(|&(_, end)| end > from)?;
    let line_ends = |at: usize| { let rest = text[at..].trim_start_matches([' ', '\t']); (rest.is_empty() || rest.starts_with('\n')).then(|| text.len() - rest.len() + usize::from(!rest.is_empty())) };
    let next = gap(text, end);
    if next > end { if let Some((title, after)) = title(text, next) { if let Some(used) = line_ends(after) { return Some((name.to_string(), to, title, used)); } } }
    Some((name.to_string(), to, String::new(), line_ends(end)?))
}

const BLOCKS: &str = " address article aside base basefont blockquote body caption center col colgroup dd details dialog dir div dl dt fieldset figcaption figure footer form frame frameset h1 h2 h3 h4 h5 h6 head header hr html iframe legend li link main menu menuitem nav noframes ol optgroup option p param search section summary table tbody td tfoot th thead title tr track ul ";

/// Which of the seven kinds of blocks of HTML a text's first line begins.
pub fn html_block(text: &str) -> Option<u8> {
    let line = text.split('\n').next()?;
    let rest = line.strip_prefix('<')?;
    if rest.starts_with("!--") { return Some(2); }
    if rest.starts_with('?') { return Some(3); }
    if rest.starts_with("![CDATA[") { return Some(5); }
    if rest.starts_with('!') && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic()) { return Some(4); }
    let closes = rest.starts_with('/');
    let name = &rest[usize::from(closes)..];
    let length = name.bytes().take_while(u8::is_ascii_alphanumeric).count();
    let (name, after) = (name[..length].to_ascii_lowercase(), &name[length..]);
    let ends = after.is_empty() || after.starts_with([' ', '\t', '>']);
    if !closes && ends && matches!(name.as_str(), "script" | "pre" | "textarea" | "style") { return Some(1); }
    if length > 0 && (ends || after.starts_with("/>")) && BLOCKS.contains(&format!(" {name} ")) { return Some(6); }
    let end = open_tag(line, 0).or_else(|| close_tag(line, 0))?;
    blank(&line[end..]).then_some(7)
}

/// Whether a line ends a block of HTML of one of the first five kinds.
pub fn html_ends(kind: u8, line: &str) -> bool {
    match kind {
        1 => { let line = line.to_ascii_lowercase(); ["</script>", "</pre>", "</textarea>", "</style>"].iter().any(|end| line.contains(end)) }
        2 => line.contains("-->"), 3 => line.contains("?>"), 4 => line.contains('>'), _ => line.contains("]]>"),
    }
}

/// What ends a block of one of these kinds.
pub fn html_end(kind: u8, text: &str) -> String {
    match kind {
        1 => format!("</{}>", text[1..].bytes().take_while(u8::is_ascii_alphanumeric).map(char::from).collect::<String>()),
        2 => "-->".into(), 3 => "?>".into(), 4 => ">".into(), _ => "]]>".into(),
    }
}

fn name_end(bytes: &[u8], at: usize) -> Option<usize> {
    if !bytes.get(at)?.is_ascii_alphabetic() { return None; }
    Some(at + bytes[at..].iter().take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'-').count())
}
fn spaces(bytes: &[u8], at: usize) -> usize { at + bytes[at..].iter().take_while(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r')).count() }

/// Where the opening tag that stands at `at` ends.
fn open_tag(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = name_end(bytes, at + 1)?;
    loop {
        let next = spaces(bytes, at);
        match bytes.get(next)? { b'>' => return Some(next + 1), b'/' => return (bytes.get(next + 1) == Some(&b'>')).then_some(next + 2), _ if next == at => return None, _ => {} }
        if !(bytes[next].is_ascii_alphabetic() || matches!(bytes[next], b'_' | b':')) { return None; }
        at = next + bytes[next..].iter().take_while(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b':' | b'.' | b'-')).count();
        let sign = spaces(bytes, at);
        if bytes.get(sign) != Some(&b'=') { continue; }
        let value = spaces(bytes, sign + 1);
        at = match bytes.get(value)? {
            quote @ (b'"' | b'\'') => value + 2 + bytes[value + 1..].iter().position(|byte| byte == quote)?,
            _ => { let length = bytes[value..].iter().take_while(|byte| !matches!(byte, 0..=b' ' | b'"' | b'\'' | b'=' | b'<' | b'>' | b'`')).count(); if length == 0 { return None; } value + length }
        };
    }
}

fn close_tag(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(at + 1) != Some(&b'/') { return None; }
    let end = spaces(bytes, name_end(bytes, at + 2)?);
    (bytes.get(end) == Some(&b'>')).then_some(end + 1)
}

/// The address between `<` and `>`, and where a link to it leads.
pub fn address(text: &str) -> Option<(&str, String)> {
    let length = text.as_bytes()[1..].iter().position(|byte| matches!(byte, 0..=b' ' | b'<' | b'>')).filter(|&end| text.as_bytes()[end + 1] == b'>')?;
    let inner = &text[1..length + 1];
    if let Some((scheme, _)) = inner.split_once(':') {
        if (2..=32).contains(&scheme.len()) && scheme.as_bytes()[0].is_ascii_alphabetic() && scheme.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'.' | b'-')) { return Some((inner, inner.to_string())); }
    }
    let (who, place) = inner.split_once('@')?;
    let person = !who.is_empty() && who.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&byte));
    let part = |part: &str| (1..=63).contains(&part.len()) && !part.starts_with('-') && !part.ends_with('-') && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    (person && place.split('.').all(part)).then(|| (inner, format!("mailto:{inner}")))
}

/// A stretch of the text read, or signs that may yet begin or end a look: then `signs` of them are left.
struct Piece { from: usize, to: usize, sign: u8, signs: usize, code: bool, object: Id }
/// A run of `*`, `_` or `~`.
struct Signs { piece: usize, sign: u8, count: usize, opens: bool, closes: bool, before: usize, after: usize, gone: bool }
struct Bracket { piece: usize, /** Where its text begins. */ at: usize, image: bool, signs: usize }
const BITS: usize = Marks::BITS as usize;
#[derive(Default)]
struct Span { from: usize, to: usize, marks: Marks, /** Its colours, letters and size. */ ink: Look, link: Id, /** Whether words were put in or taken out, and by whom. */ done: Option<(bool, usize)> }

const NONE: usize = usize::MAX;

struct Reader<'a, 'b> {
    text: &'a str,
    at: usize,
    context: &'b Context<'b>,
    document: &'b mut Document,
    out: String,
    pieces: Vec<Piece>,
    signs: Vec<Signs>,
    /// The last run of signs that is still looked at.
    last: usize,
    brackets: Vec<Bracket>,
    /// How many of the first brackets can no longer begin a link, as one was found within them.
    dead: usize,
    spans: Vec<Span>,
    /// Who changed something here, each once.
    hands: BTreeMap<Hand, usize>,
    /// The last place each length of a row of backticks is met at.
    ticks: Option<BTreeMap<usize, usize>>,
    /// What was looked for to the end and not found: the ends of `<!--`, `<?`, `<!X` and `<![CDATA[`.
    never: [bool; 4],
}

/// The words of a block.
pub fn read(text: &str, context: &Context, document: &mut Document) -> Rich {
    let text = text.trim_matches([' ', '\t', '\n', '\r']);
    let mut reader = Reader { text, at: 0, context, document, out: String::with_capacity(text.len()), pieces: Vec::new(), signs: Vec::new(), last: NONE, brackets: Vec::new(), dead: 0, spans: Vec::new(), hands: BTreeMap::new(), ticks: None, never: [false; 4] };
    while reader.at < text.len() { reader.step(); }
    reader.match_signs(NONE);
    reader.finish()
}

impl<'a, 'b> Reader<'a, 'b> {
    fn say(&mut self, text: &str) {
        let (from, count) = (self.out.len(), self.pieces.len());
        self.out.push_str(text);
        match self.pieces.last_mut() {
            Some(piece) if piece.to == from && piece.sign == 0 && !piece.code && piece.object == 0 && self.brackets.last().is_none_or(|bracket| bracket.piece + 1 != count) => piece.to = self.out.len(),
            _ => self.pieces.push(Piece { from, to: self.out.len(), sign: 0, signs: 0, code: false, object: 0 }),
        }
    }

    fn object(&mut self, thing: Thing) { let id = self.document.thing(thing); self.object_of(id); }
    fn object_of(&mut self, id: Id) {
        let from = self.out.len();
        self.out.push(OBJECT);
        self.pieces.push(Piece { from, to: self.out.len(), sign: 0, signs: 0, code: false, object: id });
    }

    fn step(&mut self) {
        let rest = &self.text[self.at..];
        let byte = rest.as_bytes()[0];
        let used = match byte {
            b'\n' => self.line_end(),
            b'\\' => match rest.as_bytes().get(1) {
                Some(b'\n') => { self.say("\u{2028}"); 2 + rest[2..].bytes().take_while(|&byte| byte == b' ').count() }
                Some(next) if next.is_ascii_punctuation() => { let end = self.at + 2; self.say(&self.text[self.at + 1..end]); 2 }
                _ => { self.say("\\"); 1 }
            },
            b'`' => self.code(rest),
            b'*' | b'_' | b'~' => self.sign(rest, byte),
            b'!' if rest.as_bytes().get(1) == Some(&b'[') => { self.bracket(2, true); 2 }
            b'[' => { self.bracket(1, false); 1 }
            b']' => self.close(),
            b'<' => self.angle(rest),
            b'&' => match entity(rest) { Some((meant, length)) => { self.say(&meant); length } None => { self.say("&"); 1 } },
            _ => {
                let length = rest.bytes().take_while(|byte| !matches!(byte, b'\n' | b'\\' | b'`' | b'*' | b'_' | b'~' | b'!' | b'[' | b']' | b'<' | b'&')).count().max(1);
                self.say(&rest[..length]);
                length
            }
        };
        self.at += used;
    }

    fn line_end(&mut self) -> usize {
        // Two spaces before the line's end keep it.
        let mut spaces = 0;
        if let Some(piece) = self.pieces.last_mut().filter(|piece| piece.sign == 0 && !piece.code && piece.object == 0 && piece.to == self.out.len()) {
            let text = &self.out[piece.from..];
            let kept = text.trim_end_matches(' ').len();
            // A space said by `&#32;` is no space of the file.
            spaces = (text.len() - kept).min(self.text[..self.at].bytes().rev().take_while(|&byte| byte == b' ').count());
            piece.to -= spaces;
            self.out.truncate(piece.to);
        }
        self.say(if spaces >= 2 { "\u{2028}" } else { "\n" });
        1 + self.text[self.at + 1..].bytes().take_while(|&byte| byte == b' ').count()
    }

    fn code(&mut self, rest: &str) -> usize {
        let length = rest.bytes().take_while(|&byte| byte == b'`').count();
        if self.ticks.is_none() {
            let (mut ticks, bytes, mut at) = (BTreeMap::new(), self.text.as_bytes(), 0);
            while at < bytes.len() {
                let count = bytes[at..].iter().take_while(|&&byte| byte == b'`').count();
                if count > 0 { ticks.insert(count, at); }
                at += count.max(1);
            }
            self.ticks = Some(ticks);
        }
        if self.ticks.as_ref().and_then(|ticks| ticks.get(&length)).is_none_or(|&last| last <= self.at) { self.say(&rest[..length]); return length; }
        let (bytes, mut end) = (rest.as_bytes(), length);
        loop {
            let count = bytes[end..].iter().take_while(|&&byte| byte == b'`').count();
            if count == length { break; }
            end += count.max(1);
        }
        let words = rest[length..end].replace('\n', " ");
        let words = if words.len() > 2 && words.starts_with(' ') && words.ends_with(' ') && !words.bytes().all(|byte| byte == b' ') { &words[1..words.len() - 1] } else { &words };
        let from = self.out.len();
        self.out.push_str(words);
        self.pieces.push(Piece { from, to: self.out.len(), sign: 0, signs: 0, code: true, object: 0 });
        end + length
    }

    fn sign(&mut self, rest: &str, sign: u8) -> usize {
        let count = rest.bytes().take_while(|&byte| byte == sign).count();
        let before = self.text[..self.at].chars().next_back().unwrap_or('\n');
        let after = rest[count..].chars().next().unwrap_or('\n');
        let (space_before, space_after) = (before.is_whitespace(), after.is_whitespace());
        let (point_before, point_after) = (punctuation(before), punctuation(after));
        let left = !space_after && (!point_after || space_before || point_before);
        let right = !space_before && (!point_before || space_after || point_after);
        let (opens, closes) = if sign == b'_' { (left && (!right || point_before), right && (!left || point_after)) } else { (left, right) };
        let from = self.out.len();
        self.pieces.push(Piece { from, to: from, sign, signs: count, code: false, object: 0 });
        if (opens || closes) && (sign != b'~' || count <= 2) {
            let at = self.signs.len();
            if self.last != NONE { self.signs[self.last].after = at; }
            self.signs.push(Signs { piece: self.pieces.len() - 1, sign, count, opens, closes, before: self.last, after: NONE, gone: false });
            self.last = at;
        }
        count
    }

    fn drop_signs(&mut self, at: usize) {
        let (before, after) = (self.signs[at].before, self.signs[at].after);
        self.signs[at].gone = true;
        if before != NONE { self.signs[before].after = after; }
        if after != NONE { self.signs[after].before = before; } else { self.last = before; }
    }

    /// Pairs the signs after `bottom` that begin and end looks.
    fn match_signs(&mut self, bottom: usize) {
        if self.last == bottom { return; }
        // Where the search for each kind of beginning may stop, as none was found below it.
        let mut stops = [bottom; 14];
        let mut closer = self.last;
        while closer != NONE && self.signs[closer].before != bottom { closer = self.signs[closer].before; }
        while closer != NONE && closer != bottom {
            let (sign, whole, opens) = (self.signs[closer].sign, self.signs[closer].count, self.signs[closer].opens);
            if !self.signs[closer].closes { closer = self.signs[closer].after; continue; }
            let kind = match sign { b'~' => whole.min(2) - 1, b'_' => 2 + 3 * usize::from(opens) + whole % 3, _ => 8 + 3 * usize::from(opens) + whole % 3 };
            let mut opener = self.signs[closer].before;
            let found = loop {
                if opener == NONE || opener == bottom || opener == stops[kind] { break false; }
                let other = &self.signs[opener];
                if other.sign == sign && other.opens {
                    if sign == b'~' { if other.count == whole { break true; } } else if !((opens || other.closes) && whole % 3 != 0 && (other.count + whole) % 3 == 0) { break true; }
                }
                opener = other.before;
            };
            if !found {
                stops[kind] = self.signs[closer].before;
                let next = self.signs[closer].after;
                if !opens { self.drop_signs(closer); }
                closer = next;
                continue;
            }
            let (from, to) = (self.signs[opener].piece, self.signs[closer].piece);
            let used = if sign == b'~' { whole } else if self.pieces[from].signs >= 2 && self.pieces[to].signs >= 2 { 2 } else { 1 };
            self.pieces[from].signs -= used;
            self.pieces[to].signs -= used;
            self.spans.push(Span { from: from + 1, to, marks: if sign == b'~' { STRUCK } else if used == 2 { STRONG } else { EMPHASIS }, ..Span::default() });
            while self.signs[closer].before != opener { let between = self.signs[closer].before; self.drop_signs(between); }
            if self.pieces[from].signs == 0 { self.drop_signs(opener); }
            if self.pieces[to].signs == 0 { let next = self.signs[closer].after; self.drop_signs(closer); closer = next; }
        }
        while self.last != NONE && self.last != bottom { self.drop_signs(self.last); }
    }

    fn bracket(&mut self, length: usize, image: bool) {
        let from = self.out.len();
        self.out.push_str(if image { "![" } else { "[" });
        self.pieces.push(Piece { from, to: self.out.len(), sign: 0, signs: 0, code: false, object: 0 });
        self.brackets.push(Bracket { piece: self.pieces.len() - 1, at: self.at + length, image, signs: self.last });
    }

    fn close(&mut self) -> usize {
        let Some(bracket) = self.brackets.pop() else { self.say("]"); return 1 };
        let alive = bracket.image || self.brackets.len() >= self.dead;
        self.dead = self.dead.min(self.brackets.len());
        let (text, end) = (self.text, self.at + 1);
        let words = &text[bracket.at..self.at];
        let context = self.context;
        if !bracket.image && words.starts_with('^') {
            if let Some(&note) = context.notes.get(&folded(&words[1..])) {
                self.cut(&bracket);
                self.object_of(note);
                let name = match self.document.get(note) { Some(Thing::Note(name) | Thing::Box(Boxed { name, .. })) => name, _ => return 1 };
                let Some((given, used)) = attributes::boxed(&text[end..], name).filter(|_| context.own) else { return 1 };
                let thing = &mut self.document.things[note as usize - 1];
                if matches!(thing, Thing::Note(_)) && context.boxes.contains(&note) { *thing = Thing::Box(given); return 1 + used; }
                return if *thing == Thing::Box(given) { 1 + used } else { 1 };
            }
        }
        // Where it leads: said here, or by a name; and words in braces, in a file of our own.
        let mut found = None;
        if alive {
            if text[end..].starts_with('(') {
                let from = gap(text, end + 1);
                if let Some((to, after)) = destination(text, from) {
                    let next = gap(text, after);
                    let (title, next) = if next > after { title(text, next).map_or((String::new(), next), |(title, after)| (title, gap(text, after))) } else { (String::new(), next) };
                    if text[next..].starts_with(')') { found = Some((to, title, next + 1)); }
                }
            }
            if found.is_none() {
                // The words themselves are the name, if they may be one.
                let own = label(text, bracket.at - 1).filter(|&(_, ends)| ends == end).map_or("", |(name, _)| name);
                let (name, after) = match label(text, end) { Some((name, after)) if !name.is_empty() => (name, after), Some((_, after)) => (own, after), None => (own, end) };
                if let Some(&nth) = context.known.get(&folded(name)) {
                    let (_, to, title, _) = &context.definitions[nth];
                    found = Some((to.clone(), title.clone(), after));
                }
            }
        }
        if found.is_none() && !bracket.image && context.own {
            if let Some((count, used)) = attributes::count(&text[end..]) {
                self.match_signs(bracket.signs);
                self.cut(&bracket);
                self.object(Thing::Count(count));
                return 1 + used;
            }
            if let Some((of, used)) = attributes::series(&text[end..]) {
                self.match_signs(bracket.signs);
                self.cut(&bracket);
                self.object(Thing::Nth { of, is: 0 });
                return 1 + used;
            }
            if let Some((to, by, used)) = attributes::reference(&text[end..]) {
                self.match_signs(bracket.signs);
                self.cut(&bracket);
                self.object(Thing::Refer { to, by, is: String::new() });
                return 1 + used;
            }
            if let Some((given, used)) = attributes::mark(&text[end..]) {
                self.match_signs(bracket.signs);
                let words = if given.ends { String::new() } else { self.plain(bracket.piece + 1).replace(SOFT, " ").replace(HARD, "\n") };
                self.cut(&bracket);
                self.object(Thing::Kept(Kept { what: COMMENT.into(), words, file: text[bracket.at - 1..end + used].into(), stands: Stands::Mark, drawn: None }));
                return 1 + used;
            }
            if let Some((given, used)) = attributes::done(&text[end..]).filter(|(given, used)| !given.ends || end == bracket.at + 1 && last(&text[end + used..])) {
                self.match_signs(bracket.signs);
                if given.ends { self.cut(&bracket); self.object(Thing::Kept(Kept { what: CHANGE.into(), words: String::new(), file: text[end..end + used].into(), stands: Stands::Mark, drawn: None })); return 1 + used; }
                self.pieces[bracket.piece].to = self.pieces[bracket.piece].from;
                let count = self.hands.len();
                let hand = *self.hands.entry(hand(&given.author, &given.date, false)).or_insert(count);
                self.spans.push(Span { from: bracket.piece + 1, to: self.pieces.len(), done: Some((given.gone, hand)), ..Span::default() });
                self.seal();
                return 1 + used;
            }
            if let Some((given, used)) = attributes::read(&text[end..]).filter(|(given, _)| given.marks != 0 || (given.colour, given.behind) != (None, None) || (given.font, given.size, given.apart) != (None, None, None)).filter(|(given, _)| given.of_words()) {
                self.match_signs(bracket.signs);
                self.pieces[bracket.piece].to = self.pieces[bracket.piece].from;
                self.spans.push(Span { from: bracket.piece + 1, to: self.pieces.len(), marks: given.marks, ink: Look { colour: given.colour, behind: given.behind, font: given.font, size: given.size, apart: given.apart, ..Look::default() }, ..Span::default() });
                self.seal();
                return 1 + used;
            }
        }
        let Some((to, title, mut after)) = found else { self.say("]"); return 1 };
        self.match_signs(bracket.signs);
        if bracket.image {
            let (mut width, mut site, mut pose) = (0, None, Pose::default());
            // Among the words one is no wider than the text.
            if context.own { if let Some((given, used, stands)) = attributes::read(&text[after..]).and_then(|(given, used)| { let site = given.site.site(given.align)?; Some((given, used, site)) }).filter(|(given, _, site)| site.is_some() || (1..=100).contains(&given.width) || given.width == 0 && given.pose != Pose::default()) { (width, site, pose) = (given.width, stands, given.pose); after += used; } }
            let words = self.plain(bracket.piece + 1).replace([SOFT, HARD], " ");
            self.cut(&bracket);
            self.object(Thing::Image { from: to, words, title, width, site, pose });
        } else if self.pieces[bracket.piece + 1..].iter().all(|piece| piece.from == piece.to && piece.signs == 0) {
            // No words can carry such a link: its tags stand for it.
            self.cut(&bracket);
            self.object(Thing::Tag(format!("<a href=\"{}\"{}>", hypertext::address(&to), hypertext::title(&title))));
            self.object(Thing::Tag("</a>".into()));
            self.dead = self.brackets.len();
        } else {
            self.pieces[bracket.piece].to = self.pieces[bracket.piece].from;
            let link = self.document.thing(Thing::Link { to, title });
            self.spans.push(Span { from: bracket.piece + 1, to: self.pieces.len(), link, ..Span::default() });
            self.dead = self.brackets.len();
            self.seal();
        }
        after - self.at
    }

    /// Ends the last piece, so that what follows is not taken for a part of it.
    fn seal(&mut self) { let from = self.out.len(); self.pieces.push(Piece { from, to: from, sign: 0, signs: 0, code: false, object: 0 }); }

    /// Takes back what was read since a bracket.
    fn cut(&mut self, bracket: &Bracket) {
        while self.last != NONE && self.last != bracket.signs { self.drop_signs(self.last); }
        while self.spans.last().is_some_and(|span| span.from > bracket.piece) { self.spans.pop(); }
        self.out.truncate(self.pieces[bracket.piece].from);
        self.pieces.truncate(bracket.piece);
    }

    /// The words from a piece on, without looks.
    fn plain(&self, first: usize) -> String {
        let mut out = String::new();
        for piece in &self.pieces[first..] {
            for _ in 0..piece.signs { out.push(piece.sign as char); }
            match self.document.get(piece.object) { Some(Thing::Image { words, .. }) => out.push_str(words), Some(_) => {} None => out.push_str(&self.out[piece.from..piece.to]) }
        }
        out
    }

    fn angle(&mut self, rest: &str) -> usize {
        if let Some((words, to)) = address(rest) {
            let first = self.pieces.len();
            let from = self.out.len();
            self.out.push_str(words);
            self.pieces.push(Piece { from, to: self.out.len(), sign: 0, signs: 0, code: false, object: 0 });
            let link = self.document.thing(Thing::Link { to, title: String::new() });
            self.spans.push(Span { from: first, to: first + 1, link, ..Span::default() });
            self.seal();
            return words.len() + 2;
        }
        let Some(length) = self.tag(rest) else { self.say("<"); return 1 };
        let tag = &rest[..length];
        if matches!(tag.to_ascii_lowercase().replace([' ', '/'], "").as_str(), "<br>") { self.say("\u{2028}"); } else { self.object(Thing::Tag(tag.to_string())); }
        length
    }

    /// The length of the tag, the comment or the like that a text begins with.
    fn tag(&mut self, rest: &str) -> Option<usize> {
        if let Some(end) = open_tag(rest, 0).or_else(|| close_tag(rest, 0)) { return Some(end); }
        let (nth, from, end) = if rest.starts_with("<!--") {
            if rest.starts_with("<!-->") { return Some(5); }
            if rest.starts_with("<!--->") { return Some(6); }
            (0, 4, "-->")
        } else if rest.starts_with("<?") { (1, 2, "?>") } else if rest.starts_with("<![CDATA[") { (3, 9, "]]>") } else if rest.starts_with("<!") && rest.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic) { (2, 3, ">") } else { return None };
        if self.never[nth] { return None; }
        let found = rest[from..].find(end).map(|at| from + at + end.len());
        self.never[nth] = found.is_none();
        found
    }

    fn finish(self) -> Rich {
        let hands: BTreeMap<usize, Hand> = self.hands.into_iter().map(|(hand, nth)| (nth, hand)).collect();
        let mut changes = Changes::default();
        // How many spans of each kind begin and end before each piece.
        let count = self.pieces.len() + 1;
        let mut marks = [(); BITS].map(|_| Vec::new());
        for (bit, turns) in marks.iter_mut().enumerate() { if self.spans.iter().any(|span| span.marks >> bit & 1 != 0) { *turns = alloc::vec![0i32; count]; } }
        for span in &self.spans { for (bit, turns) in marks.iter_mut().enumerate() { if span.marks >> bit & 1 != 0 { turns[span.from] += 1; turns[span.to] -= 1; } } }
        let mut links = alloc::vec![0 as Id; count];
        for span in self.spans.iter().filter(|span| span.link != 0) { links[span.from..span.to].fill(span.link); }
        // The outer spans were found last; those within one another are held open, each with what it has of the outer ones.
        let mut coloured: Vec<&Span> = self.spans.iter().rev().filter(|span| (span.ink != Look::default() || span.done.is_some()) && span.from < span.to).collect();
        coloured.sort_by_key(|span| span.from);
        let mut coloured = coloured.into_iter().peekable();
        let mut held: Vec<(usize, Look, [Option<usize>; 2])> = Vec::new();
        let mut open = [0; BITS];
        let mut rich = Rich::default();
        for (nth, piece) in self.pieces.iter().enumerate() {
            let mut look = Look { link: links[nth], object: piece.object, ..Look::default() };
            for (bit, turns) in marks.iter().enumerate() { if let Some(turn) = turns.get(nth) { open[bit] += turn; } if open[bit] > 0 { look.marks |= 1 << bit; } }
            if piece.code { look.marks |= CODE; }
            while held.last().is_some_and(|&(to, ..)| to <= nth) { held.pop(); }
            while let Some(span) = coloured.next_if(|span| span.from == nth) {
                let (_, ink, mut done) = held.last().copied().unwrap_or_default();
                if let Some((gone, hand)) = span.done { done[usize::from(gone)] = Some(hand); }
                held.push((span.to, Look { colour: span.ink.colour.or(ink.colour), behind: span.ink.behind.or(ink.behind), font: span.ink.font.or(ink.font), size: span.ink.size.or(ink.size), apart: span.ink.apart.or(ink.apart), ..ink }, done));
            }
            if let Some(&(_, ink, done)) = held.last() {
                (look.colour, look.behind, look.font, look.size, look.apart) = (ink.colour, ink.behind, ink.font.filter(|_| look.marks & CODE == 0), ink.size, ink.apart);
                if done != [None; 2] { let [came, gone] = done.map(|hand| hands.get(&hand?).cloned()); look.change = changes.id(self.document, Change { came, gone }); }
            }
            for _ in 0..piece.signs { rich.push(match piece.sign { b'*' => "*", b'_' => "_", _ => "~" }, look); }
            rich.push(&self.out[piece.from..piece.to], look);
        }
        rich
    }
}
