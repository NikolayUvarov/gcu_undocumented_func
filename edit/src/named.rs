//! The files that a line of a text names, with the line and the character in them (257-APP-0320), as `grep -n`, compilers,
//! Python, `find` and links in documents write them. What of it is there the program finds out.
use crate::chooser::parent;
use crate::path::resolve;
use alloc::string::String;
use alloc::vec::Vec;

/// The path of a file, and the line and the character in it from 1, the latter 0 where it is not said.
pub type Named = (String, Option<(usize, usize)>);

/// The most names taken from one line.
const MOST: usize = 16;

fn between(ch: char) -> bool { ch.is_whitespace() || "\"'`()[]{}<>|,;=*«»“”".contains(ch) }

// The number at the start of a text that no letter follows, and what does.
fn number(text: &str) -> Option<(usize, &str)> {
    let (digits, rest) = text.split_at(text.bytes().take_while(u8::is_ascii_digit).count());
    if rest.starts_with(|next: char| next.is_alphanumeric() || next == '_') { return None; }
    Some((digits.parse().ok().filter(|&number| number > 0)?, rest))
}
// A line and a character after it, divided by `:` or a comma.
fn numbers(text: &str) -> Option<(usize, usize)> {
    let (line, rest) = number(text)?;
    Some((line, rest.strip_prefix([':', ',']).and_then(number).map_or(0, |(column, _)| column)))
}

fn add(found: &mut Vec<Named>, path: &str, at: Option<(usize, usize)>) {
    let path = path.trim().trim_end_matches(['.', ':', '!', '?']);
    if path.is_empty() || found.len() >= MOST || found.iter().any(|(known, place)| known == path && *place == at) { return; }
    found.push((String::from(path), at));
}

// `path:12:5`: each colon with a number after it, as the first may be a volume's; then the name alone.
fn word(found: &mut Vec<Named>, word: &str) {
    for (colon, _) in word.match_indices(':') { if let Some(at) = numbers(&word[colon + 1..]) { add(found, &word[..colon], Some(at)); } }
    add(found, word, None);
    // `path:text`, as `grep` writes it, and both sides of a diff.
    for (colon, _) in word.match_indices(':') { add(found, &word[..colon], None); }
    if let Some(path) = word.strip_prefix("a/").or(word.strip_prefix("b/")) { add(found, path, None); }
}

/// What a line names, the likeliest first: what is at the byte `cursor`, then the names from the line's start on.
pub fn named(line: &str, cursor: usize) -> Vec<Named> {
    let mut found = Vec::new();
    // Names with blanks: between quotes, or from the line's start.
    let mut pieces: Vec<(usize, usize)> = Vec::new();
    let quotes: Vec<usize> = line.match_indices('"').map(|(at, _)| at).collect();
    pieces.extend(quotes.windows(2).map(|two| (two[0] + 1, two[1])).filter(|&(from, to)| line[from..to].contains(' ')));
    let mut from = 0;
    for (at, ch) in line.char_indices().chain([(line.len(), ' ')]) {
        if between(ch) { if at > from { pieces.push((from, at)); } from = at + ch.len_utf8(); }
    }
    let take = |found: &mut Vec<Named>, (from, to): (usize, usize)| {
        let after = &line[to..];
        // `path(12,5)`, and Python's `"path", line 12`.
        let place = after.strip_prefix('(').or(after.strip_prefix("\", line ")).and_then(numbers);
        if place.is_some() { add(found, &line[from..to], place); }
        word(found, &line[from..to]);
    };
    let (here, others): (Vec<_>, Vec<_>) = pieces.into_iter().partition(|&(from, to)| (from..=to).contains(&cursor));
    for piece in here { take(&mut found, piece); }
    let whole = line.trim_start_matches(|ch: char| ch.is_whitespace() || ch == '-' || ch == '>').trim_end();
    if whole.contains(' ') {
        if let Some((colon, at)) = whole.match_indices(':').find_map(|(colon, _)| Some((colon, numbers(&whole[colon + 1..])?))) { add(&mut found, &whole[..colon], Some(at)); }
        if whole.len() < 256 { add(&mut found, whole, None); }
    }
    // Elsewhere in the line a word is a name only if it looks like one.
    for piece in others { if line[piece.0..piece.1].contains(['.', '/', ':']) { take(&mut found, piece); } }
    found
}

/// Where a file of that name may be: in the directory of the text that names it, or in one above that.
pub fn places(mut dir: &str, name: &str) -> Vec<String> {
    let mut found = Vec::new();
    loop {
        let path = resolve(dir, name);
        if !found.contains(&path) { found.push(path); }
        if dir.is_empty() || dir.ends_with(':') { return found; }
        dir = parent(dir);
    }
}
