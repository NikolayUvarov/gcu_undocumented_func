//! What begins at a line of a text (257-APP-0319): a function, a type, a section, a heading, told by the first words of the
//! line in each language of syntax.rs. No allocation. Host tests: tests/syntax_host.rs.

/// How a language says so.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Names {
    None,
    /// One of the first words, after any of the second.
    Words(&'static [&'static str], &'static [&'static str]),
    /// C: a body in braces after a name with parentheses, or after `struct`, `union` or `enum`.
    C,
    /// Shells: `name()`, or a name after `function`.
    Shell,
    /// WIT: one of these words, or `name: func(`.
    Wit(&'static [&'static str]),
    /// `[section]`.
    Sections,
    /// Markdown: `# heading`.
    Hashes,
}

/// A line that names something: how deep it is by itself, or by its indentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named { Level(usize), Indented }

fn part_of_word(b: u8) -> bool { b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80 }
fn blanks(text: &[u8], at: usize) -> usize { at + text[at.min(text.len())..].iter().take_while(|b| b.is_ascii_whitespace()).count() }
fn word(text: &[u8], at: usize) -> &[u8] { &text[at..at + text[at..].iter().take_while(|&&b| part_of_word(b)).count()] }
fn one_of(words: &[&str], word: &[u8]) -> bool { words.iter().any(|one| one.as_bytes() == word) }
fn after(text: &[u8], at: usize, end: u8) -> usize { text[at..].iter().position(|&b| b == end).map_or(text.len(), |len| at + len + 1) }

fn worded(text: &[u8], words: &[&str], before: &[&str]) -> bool {
    let mut at = blanks(text, 0);
    loop {
        let word = word(text, at);
        if word.is_empty() { return false; }
        let next = blanks(text, at + word.len());
        if one_of(words, word) {
            // A name follows, or what an `impl` is generic over; `mod name;` is a line about another file.
            let Some(&byte) = text.get(next) else { return false };
            let elsewhere = word == b"mod" && text[next..].iter().find(|b| matches!(b, b';' | b'{')) == Some(&b';');
            return (part_of_word(byte) || matches!(byte, b'<' | b'!')) && !elsewhere;
        }
        if !one_of(before, word) { return false; }
        // `pub(crate)`, `extern "C"`.
        at = match text.get(next) { Some(b'(') => blanks(text, after(text, next, b')')), Some(b'"') => blanks(text, after(text, next + 1, b'"')), _ => next };
    }
}

/// How much of a C text `Names::at` needs from the start of a line on.
pub const C_AHEAD: usize = 4096;

// Whether a function's or a type's body begins in what starts with a line's first byte.
fn c_body(text: &[u8]) -> bool {
    let first = word(text, 0);
    if first.is_empty() || first[0].is_ascii_digit() || one_of(&["if", "else", "for", "while", "switch", "do", "return", "goto", "case", "default"], first) { return false; }
    let (mut at, mut words, mut depth, mut called, mut kind) = (0, 0, 0usize, false, false);
    while let Some(&b) = text.get(at) {
        match b {
            b'/' if text.get(at + 1) == Some(&b'/') => { at = after(text, at, b'\n'); continue; }
            b'/' if text.get(at + 1) == Some(&b'*') => { at = text[at + 2..].windows(2).position(|two| two == b"*/").map_or(text.len(), |len| at + len + 4); continue; }
            b'"' => { at = after(text, at + 1, b'"'); continue; }
            b'(' => { depth += 1; called |= words > 0; }
            b')' => {
                depth = depth.saturating_sub(1);
                // A macro's use has no type before it: its body follows at once, or there is none.
                if depth == 0 && words == 1 && !kind { return text.get(blanks(text, at + 1)) == Some(&b'{'); }
            }
            _ if depth > 0 => {}
            b'{' => return called || kind,
            // The name of a function is on a line further down: that one is it.
            b'\n' if !called && !kind => return false,
            b';' | b'=' | b'}' => return false,
            _ if part_of_word(b) => {
                let word = word(text, at);
                if !called { words += 1; kind |= one_of(&["struct", "union", "enum"], word); }
                at += word.len();
                continue;
            }
            _ => {}
        }
        at += 1;
    }
    false
}

impl Names {
    /// Whether `line`, one that begins outside of comments and strings, names something that begins there. C needs `C_AHEAD`
    /// bytes from the line's start on; for the others these may be the line alone.
    pub fn at(&self, line: &[u8]) -> Option<Named> {
        let indented = |named: bool| named.then_some(Named::Indented);
        match *self {
            Names::None => None,
            Names::Words(words, before) => indented(worded(line, words, before)),
            Names::C => indented(c_body(line)),
            Names::Shell => {
                let at = blanks(line, 0);
                if word(line, at) == b"function" { return indented(line.get(blanks(line, at + 8)).is_some_and(|&b| part_of_word(b))); }
                let end = at + line[at..].iter().take_while(|&&b| part_of_word(b) || matches!(b, b'-' | b'.' | b':')).count();
                let open = blanks(line, end);
                indented(end > at && line.get(open) == Some(&b'(') && line.get(blanks(line, open + 1)) == Some(&b')'))
            }
            Names::Wit(words) => {
                if worded(line, words, &[]) { return Some(Named::Indented); }
                let at = blanks(line, 0);
                let end = at + line[at..].iter().take_while(|&&b| part_of_word(b) || matches!(b, b'-' | b'%')).count();
                let colon = blanks(line, end);
                if end == at || line.get(colon) != Some(&b':') { return None; }
                let kind = blanks(line, colon + 1);
                let kind = if word(line, kind) == b"static" { blanks(line, kind + 6) } else { kind };
                indented(word(line, kind) == b"func")
            }
            Names::Sections => {
                if line.first() != Some(&b'[') { return None; }
                let end = line.iter().rposition(|&b| b == b']')? + 1;
                matches!(line.get(blanks(line, end)), None | Some(b'#' | b';')).then_some(Named::Level(0))
            }
            Names::Hashes => {
                let count = line.iter().take_while(|&&b| b == b'#').count();
                ((1..=6).contains(&count) && line.get(count).is_some_and(|b| b.is_ascii_whitespace())).then(|| Named::Level(count - 1))
            }
        }
    }
}
