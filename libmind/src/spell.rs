//! The spelling of Russian and English words (257-APP-0321): whether a word is known, and what may have been meant by one
//! that is not. The words are automata made by scripts/spell_words.py (third_party/spell/SOURCE.md has the format), read
//! where they lie.
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// The most that are suggested for a word, and the longest word they are looked for.
pub const SUGGESTED: usize = 8;
const LONGEST: usize = 40;

/// The words of one language.
#[derive(Clone, Copy)]
pub struct Words { letters: [u16; 64], count: usize, edges: &'static [u8] }

/// A step from a state: the letter, whether a word ends with it and may be suggested, and the state after it.
#[derive(Clone, Copy)]
struct Step { letter: usize, word: bool, suggested: bool, next: usize }

impl Words {
    pub fn new(file: &'static [u8]) -> Option<Self> {
        let count = u16::from_le_bytes([*file.get(8)?, *file.get(9)?]) as usize;
        let edges = file.get(16 + 2 * count..)?;
        if !file.starts_with(b"MINDSPL1") || count > 64 || edges.len() % 4 != 0 || edges.len() < 8 { return None; }
        let mut letters = [0; 64];
        for (letter, bytes) in letters.iter_mut().zip(file[16..16 + 2 * count].chunks_exact(2)) { *letter = u16::from_le_bytes([bytes[0], bytes[1]]); }
        Some(Self { letters, count, edges })
    }

    // The steps from a state; none from state 0, where nothing goes on.
    fn steps(&self, state: usize) -> impl Iterator<Item = Step> + '_ {
        let mut at = if state == 0 { None } else { Some(state) };
        core::iter::from_fn(move || {
            let place = at?;
            let bytes = self.edges.get(4 * place..4 * place + 4)?;
            let edge = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            at = (edge & 1 << 8 == 0).then_some(place + 1);
            Some(Step { letter: (edge & 63) as usize, word: edge >> 6 & 3 != 0, suggested: edge >> 6 & 3 == 1, next: (edge >> 9) as usize })
        })
    }

    /// Whether these letters, capitals and small ones as they are, are a word.
    fn has(&self, word: impl Iterator<Item = char>) -> bool {
        let (mut state, mut ended) = (1, false);
        for c in word {
            let Some(letter) = u16::try_from(c as u32).ok().and_then(|c| self.letters[..self.count].binary_search(&c).ok()) else { return false };
            let Some(step) = self.steps(state).find(|step| step.letter == letter) else { return false };
            (state, ended) = (step.next, step.word);
        }
        ended
    }

    /// Whether it is a word: a small one also with a capital at its start and in capitals, a name also in capitals.
    pub fn knows(&self, word: &str) -> bool {
        if self.has(word.chars()) { return true; }
        let mut letters = word.chars();
        let Some(first) = letters.next().filter(|c| c.is_uppercase()) else { return false };
        let small = |c: char| c.to_lowercase().next().unwrap_or(c);
        if letters.clone().all(|c| !c.is_uppercase()) { return self.has(word.chars().map(small)); }
        letters.clone().all(|c| !c.is_lowercase()) && (self.has(word.chars().map(small)) || self.has(core::iter::once(first).chain(letters.map(small))))
    }
}

/// What stands between two blanks and is longer is no text to read, and nothing in it is looked up.
pub const NEAR: usize = 256;

/// The words of `text` that are looked up, each with the byte it begins at: not names with digits, `_` or capitals within
/// them, addresses, paths, options and what else is written as programs read it.
pub fn words(text: &[u8], mut each: impl FnMut(usize, &str)) {
    let mut from = 0;
    for piece in text.split(|b| b.is_ascii_whitespace()) {
        let start = from;
        from += piece.len() + 1;
        if piece.len() > NEAR { continue; }
        let Ok(piece) = core::str::from_utf8(piece) else { continue };
        // An address ends the text of a piece; what stands in brackets and quotes is looked at by itself.
        let link = piece.find("://").unwrap_or(piece.len());
        if piece.contains('@') || piece.starts_with("www.") { continue; }
        let mut at = 0;
        while let Some(begin) = piece[at..].find(|c: char| c.is_alphanumeric() || c == '_').map(|i| at + i) {
            // An apostrophe between letters, and what says how a letter is read, are of the word.
            let mut letters = piece[begin..].char_indices().peekable();
            let mut end = piece.len();
            while let Some((i, c)) = letters.next() {
                let within = c.is_alphanumeric() || matches!(c, '_' | '\u{301}' | '\u{AD}' | '\u{306}' | '\u{308}') || (matches!(c, '\'' | '’') && letters.peek().is_some_and(|next| next.1.is_alphabetic()));
                if !within { end = begin + i; break; }
            }
            at = end;
            if begin >= link { break; }
            let word = piece[begin..end].trim_matches('_');
            let closed = |c: char| "()[]<>{}\"«»,;".contains(c);
            let part = [piece[..begin].rsplit(closed).next().unwrap_or(""), &piece[begin..end], piece[end..].split(closed).next().unwrap_or("")];
            let some = |what: fn(char) -> bool| part.iter().any(|part| part.contains(what));
            if some(|c| matches!(c, '/' | '\\')) && !some(|c| matches!(c, 'А'..='ё')) { continue; }
            if !word.is_empty() && of_text(&piece[..begin], word, &piece[end..]) { each(start + begin + piece[begin..end].find(word).unwrap_or(0), word); }
        }
    }
}

// Whether a word is one of a text, by what it is made of and what stands beside it.
fn of_text(before: &str, word: &str, after: &str) -> bool {
    if word.chars().any(|c| c == '_' || c.is_numeric()) { return false; }
    let mut earlier = before.chars().rev();
    let (last, second) = (earlier.next(), earlier.next());
    let mut later = after.chars();
    let (next, then) = (later.next(), later.next());
    // `10-го`, `-rf`; and short for a longer word: `руб.`, `etc.`
    if last == Some('-') && second.is_none_or(|c| !c.is_alphabetic()) { return false; }
    if next == Some('.') && word.chars().count() <= 3 { return false; }
    // `pre-war`: no word by itself.
    if next == Some('-') && then.is_some_and(|c| c.is_ascii_alphanumeric()) && HYPHENED.iter().any(|first| word.eq_ignore_ascii_case(first)) { return false; }
    if !word.is_ascii() { return true; }
    let capitals = |pair: &[u8]| pair[1].is_ascii_uppercase() && pair[0].is_ascii_lowercase();
    let bytes = word.as_bytes();
    if bytes.windows(2).any(capitals) || (bytes.len() > 2 && bytes[..2].iter().all(u8::is_ascii_uppercase) && bytes.iter().any(u8::is_ascii_lowercase)) { return false; }
    let beside = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '/' | '='));
    !last.is_some_and(|c| "#$%&\\/=<~.:+`".contains(c)) && !next.is_some_and(|c| "\\/=(`".contains(c)) && !(matches!(next, Some('.' | ':')) && beside(then))
}

/// Those of the words that are looked up which are partly between two places of a text, whole; `bytes` is that part of it with
/// `NEAR` more on each side, where there is so much.
pub fn words_within(bytes: &[u8], from: usize, to: usize, mut each: impl FnMut(usize, &str)) {
    if from >= to { return; }
    // From one blank to another; where there is none near enough, what is there is too long to be looked up.
    let head = bytes[..(from + 1).min(bytes.len())].iter().rposition(u8::is_ascii_whitespace).map_or(0, |i| i + 1);
    let tail = bytes.iter().skip(to - 1).position(u8::is_ascii_whitespace).map_or(bytes.len(), |i| to - 1 + i);
    words(&bytes[head..tail.max(head)], |at, word| each(head + at, word));
}

/// The letters a word is written with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script { Russian, Latin, /** Some of each. */ Both, /** Some that neither language has. */ Other }

fn russian(c: char) -> bool { matches!(c, 'А'..='я' | 'Ё' | 'ё') }

pub fn script(word: &str) -> Script {
    let (mut cyrillic, mut latin) = (false, false);
    for c in word.chars() {
        if russian(c) { cyrillic = true; } else if c.is_ascii_alphabetic() { latin = true; } else if c != '\'' { return Script::Other; }
    }
    match (cyrillic, latin) { (true, true) => Script::Both, (true, false) => Script::Russian, _ => Script::Latin }
}

/// What a word is compared as: without the marks of stress and of where it may be broken, with the plain apostrophe, and `й`
/// and `ё` as one letter each.
pub fn plain(word: &str) -> String {
    let mut plain = String::with_capacity(word.len());
    for c in word.chars() {
        let one = match (c, plain.chars().next_back()) {
            ('\u{301}' | '\u{AD}', _) => continue,
            ('\u{306}', Some('и')) => 'й', ('\u{306}', Some('И')) => 'Й', ('\u{308}', Some('е')) => 'ё', ('\u{308}', Some('Е')) => 'Ё',
            (c, _) => { plain.push(if c == '’' { '\'' } else { c }); continue; }
        };
        plain.pop();
        plain.push(one);
    }
    plain
}
/// A word as those of the user's own are kept.
pub fn small(word: &str) -> String { plain(word).to_lowercase() }

// The first parts of Russian words that are always written together with what follows.
const FIRST: [&str; 43] = ["авиа", "авто", "агро", "анти", "аудио", "аэро", "био", "вело", "видео", "гелио", "гео", "гидро", "гипер", "евро", "зоо", "инфра", "кибер", "кино", "контр",
                           "крипто", "макро", "мега", "меж", "микро", "мото", "мульти", "нано", "нейро", "пере", "псевдо", "радио", "ретро", "сверх", "стерео", "супер", "теле", "термо", "ультра",
                           "фото", "экзо", "электро", "энерго", "само"];
// Those that only adjectives and participles have.
const OF_ADJECTIVES: [&str; 22] = ["не", "много", "мало", "одно", "двух", "трёх", "трех", "четырёх", "четырех", "пяти", "шести", "разно", "равно", "высоко", "низко", "широко", "узко", "полу", "еже", "все", "обще", "без"];
const ENDINGS: [&str; 24] = ["ыми", "ими", "ого", "его", "ому", "ему", "ый", "ий", "ой", "ая", "яя", "ое", "ее", "ые", "ие", "ую", "юю", "ым", "им", "ом", "ем", "ых", "их", "ей"];
// Those of them, and others, that a hyphen may stand after.
const HYPHENED: [&str; 6] = ["pre", "de", "tri", "neo", "tele", "intra"];
const ENGLISH_FIRST: [&str; 16] = ["un", "non", "re", "pre", "multi", "sub", "micro", "auto", "inter", "over", "under", "super", "semi", "anti", "mis", "de"];

/// The words of both languages with the user's own.
pub struct Speller {
    russian: Words,
    english: Words,
    /// The user's own words, in small letters.
    pub own: Vec<String>,
}

impl Speller {
    /// With the dictionaries of both languages (third_party/spell).
    pub fn both() -> Option<Self> { Self::new(include_bytes!("../../third_party/spell/ru.words"), include_bytes!("../../third_party/spell/en.words")) }
    pub fn new(russian: &'static [u8], english: &'static [u8]) -> Option<Self> { Some(Self { russian: Words::new(russian)?, english: Words::new(english)?, own: Vec::new() }) }

    /// Whether a word is spelled right as far as is known here; also what is not judged: single letters, short words in
    /// capitals and those of other languages.
    pub fn knows(&self, word: &str) -> bool {
        let word = plain(word);
        let (count, script) = (word.chars().count(), script(&word));
        if count < 2 || script == Script::Other || self.owned(&word) { return true; }
        if count <= 5 && word.chars().all(|c| !c.is_lowercase()) && script != Script::Both { return true; }
        match script {
            Script::Russian => self.russian.knows(&word) || self.compound(&word.to_lowercase()),
            Script::Latin => {
                let word = word.trim_matches('\'');
                let whole = word.strip_suffix("'s").or(word.strip_suffix("'S")).unwrap_or(word);
                self.english.knows(word) || self.english.knows(whole) || (whole.len() < word.len() && self.knows(whole)) || self.derived(&word.to_lowercase())
            }
            _ => false,
        }
    }
    fn owned(&self, word: &str) -> bool { !self.own.is_empty() && { let small = word.to_lowercase(); self.own.iter().any(|own| *own == small) } }

    // A Russian word with a first part that goes with any word, or an adjective with one that goes with adjectives.
    fn compound(&self, word: &str) -> bool {
        let known = |rest: &str| rest.chars().count() >= 4 && self.russian.has(rest.chars());
        if FIRST.iter().any(|first| word.strip_prefix(first).is_some_and(known)) { return true; }
        let Some(rest) = OF_ADJECTIVES.iter().find_map(|first| word.strip_prefix(first).filter(|rest| known(rest))) else { return false };
        // An adjective, for "незнаю" and "невиноват" are two words: its first form is known as well.
        ENDINGS.iter().any(|ending| rest.strip_suffix(ending).is_some_and(|stem| ["ый", "ий", "ой"].iter().any(|first| self.russian.has(stem.chars().chain(first.chars())))))
    }
    fn derived(&self, word: &str) -> bool { ENGLISH_FIRST.iter().any(|first| word.strip_prefix(first).is_some_and(|rest| rest.len() >= 5 && self.english.has(rest.chars()))) }

    /// What may have been meant, the likeliest first.
    pub fn suggest(&self, word: &str) -> Vec<String> {
        let word = plain(word);
        let mut found: Vec<(u32, String)> = Vec::new();
        let small = word.to_lowercase();
        let of_russian = match script(&word) {
            Script::Other => return Vec::new(),
            Script::Both => {
                // Letters of the other alphabet that look the same, and what is left of the word if they are not.
                let (as_russian, as_latin) = (turned(&word, |c| ALIKE.iter().find(|pair| pair.1 == c).map(|pair| pair.0)), turned(&word, |c| ALIKE.iter().find(|pair| pair.0 == c).map(|pair| pair.1)));
                for other in [&as_russian, &as_latin] { if script(other) != Script::Both && self.knows(other) { return vec![other.clone()]; } }
                if script(&as_russian) != Script::Both { return self.suggest(&as_russian); }
                if script(&as_latin) != Script::Both { return self.suggest(&as_latin); }
                return Vec::new();
            }
            script => script == Script::Russian,
        };
        // Typed with the other layout of the keyboard.
        let other = turned(&small, |c| LAYOUT.iter().find_map(|&(latin, cyrillic)| if c == latin { Some(cyrillic) } else if c == cyrillic { Some(latin) } else { None }));
        if small.chars().count() >= 3 && script(&other) == if of_russian { Script::Latin } else { Script::Russian } && (if of_russian { &self.english } else { &self.russian }).knows(&capital(&other, true)) { found.push((3, other)); }
        let words = if of_russian { &self.russian } else { &self.english };
        self.apart(words, &small, of_russian, &mut found);
        found.extend(FREQUENT.iter().filter(|pair| pair.0 == small).map(|pair| (0, String::from(pair.1))));
        let length = small.chars().count();
        if length <= LONGEST {
            let mut search = Search::new(words, &small);
            for limit in [12, 24] {
                if limit > 12 && (length < 4 || !search.found.is_empty()) { break; }
                search.limit = limit;
                search.walk(1, 1);
            }
            found.append(&mut search.found);
        }
        found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.chars().count().abs_diff(length).cmp(&b.1.chars().count().abs_diff(length))).then_with(|| a.1.cmp(&b.1)));
        // Written as the word was: with a capital at its start, or all in capitals.
        let (first, all) = (word.chars().next().is_some_and(char::is_uppercase), word.chars().all(|c| !c.is_lowercase()));
        let mut given: Vec<String> = Vec::new();
        for (_, one) in found {
            let one = if all { one.to_uppercase() } else { capital(&one, first) };
            if one != word && !given.contains(&one) { given.push(one); }
            if given.len() == SUGGESTED { break; }
        }
        given
    }

    // Two words written as one, or without the hyphen that belongs in them.
    fn apart(&self, words: &Words, word: &str, of_russian: bool, found: &mut Vec<(u32, String)>) {
        let known = |part: &str| match part.chars().count() {
            0 => false,
            // Of the short ones the dictionaries have many that are no words by themselves.
            1 => (if of_russian { "авикосуя" } else { "ai" }).contains(part),
            2 => (if of_russian { "не ни на по за из до от об ко со во же бы ли то да но он мы вы ты их им ей её ее уж" } else { "an in on of to at by is it be we he me my no so up us do go if or as am" }).split(' ').any(|one| one == part),
            _ => words.has(part.chars()) || words.has(capital(part, true).chars()),
        };
        for (at, _) in word.char_indices().skip(1) {
            let (left, right) = word.split_at(at);
            if of_russian {
                let after = matches!(right, "то" | "либо" | "нибудь") && left.starts_with(['к', 'ч', 'г', 'о', 'п', 'з', 'с']) || right == "таки";
                let before = matches!(left, "кое" | "кой") || (left == "по" && ["ски", "цки", "ому", "ему", "ьи"].iter().any(|end| right.ends_with(end)));
                let of_two = (left == "из" && matches!(right, "за" | "под")) || (left == "во" && matches!(right, "первых" | "вторых"));
                if of_two || ((after || before) && words.has(left.chars()) | before && words.has(right.chars())) { found.push((2, [left, "-", right].concat())); }
            }
            if known(left) && known(right) { found.push((if matches!(left, "не" | "a") { 5 } else { 9 }, [left, " ", right].concat())); }
        }
    }
}

// The word with a capital at its start, if it is to have one.
fn capital(word: &str, first: bool) -> String {
    let mut letters = word.chars();
    if first { letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default() } else { String::from(word) }
}
fn turned(word: &str, letter: impl Fn(char) -> Option<char>) -> String { word.chars().map(|c| letter(c).unwrap_or(c)).collect() }

// Mistakes that are often made and whose right spelling is far from them.
const FREQUENT: [(&str, &str); 12] = [("вообщем", "в общем"), ("вобщем", "в общем"), ("ваще", "вообще"), ("воще", "вообще"), ("щас", "сейчас"), ("счас", "сейчас"), ("седня", "сегодня"), ("седни", "сегодня"), ("скока", "сколько"),
                                      ("стока", "столько"), ("чо", "что"), ("координально", "кардинально")];
// Letters that look alike: the Russian one and the Latin one.
const ALIKE: [(char, char); 19] = [('а', 'a'), ('е', 'e'), ('о', 'o'), ('р', 'p'), ('с', 'c'), ('у', 'y'), ('х', 'x'), ('А', 'A'), ('В', 'B'), ('Е', 'E'), ('К', 'K'), ('М', 'M'), ('Н', 'H'), ('О', 'O'),
                                   ('Р', 'P'), ('С', 'C'), ('Т', 'T'), ('Х', 'X'), ('к', 'k')];
// The letters on the same key.
const LAYOUT: [(char, char); 26] = [('q', 'й'), ('w', 'ц'), ('e', 'у'), ('r', 'к'), ('t', 'е'), ('y', 'н'), ('u', 'г'), ('i', 'ш'), ('o', 'щ'), ('p', 'з'), ('a', 'ф'), ('s', 'ы'), ('d', 'в'), ('f', 'а'),
                                    ('g', 'п'), ('h', 'р'), ('j', 'о'), ('k', 'л'), ('l', 'д'), ('z', 'я'), ('x', 'ч'), ('c', 'с'), ('v', 'м'), ('b', 'и'), ('n', 'т'), ('m', 'ь')];
const KEYS: [&str; 6] = ["йцукенгшщзхъ", "фывапролджэ", "ячсмитьбю", "qwertyuiop", "asdfghjkl", "zxcvbnm"];

// What a mistake costs: how likely one letter is written for another, a letter left out or put in.
const OTHER: u32 = 11;
const LETTER: u32 = 10;
const TURNED: u32 = 7;
const SOUNDS: [(&str, u32); 33] = [("её", 1), ("ао", 5), ("еи", 5), ("иы", 6), ("еэ", 5), ("яе", 6), ("яи", 7), ("ую", 8), ("ая", 8), ("оё", 6), ("шщ", 5), ("ьъ", 4), ("сз", 5), ("тд", 6), ("бп", 6), ("гк", 6), ("вф", 6),
                                   ("жш", 6), ("цс", 7), ("чш", 7), ("гв", 7), ("ий", 6), ("ae", 6), ("ei", 6), ("iy", 6), ("ao", 7), ("ou", 7), ("sc", 6), ("sz", 6), ("ck", 6), ("gj", 7), ("td", 8), ("mn", 8)];

fn near(a: char, b: char) -> bool {
    let place = |c: char| KEYS.iter().enumerate().find_map(|(row, keys)| keys.chars().position(|key| key == c).map(|at| (row as isize, at as isize)));
    let (Some(a), Some(b)) = (place(a), place(b)) else { return false };
    if a.0 / 3 != b.0 / 3 { return false; }
    // A row lies half a key to the right of the one above it.
    let (upper, lower) = if a.0 <= b.0 { (a, b) } else { (b, a) };
    match lower.0 - upper.0 { 0 => (lower.1 - upper.1).abs() == 1, 1 => upper.1 == lower.1 || upper.1 == lower.1 + 1, _ => false }
}

// The words of an automaton that are near to one: Damerau's and Levenshtein's distance, a row of it for each letter gone on by.
struct Search<'a> { words: &'a Words, wanted: Vec<char>, /** What each letter of the automaton costs in the place of each wanted. */ instead: Vec<u32>, rows: Vec<u32>, /** The letters gone on by, small and as the word has them. */ path: Vec<(char, char)>, limit: u32, found: Vec<(u32, String)> }

impl<'a> Search<'a> {
    fn new(words: &'a Words, wanted: &str) -> Self {
        let wanted: Vec<char> = wanted.chars().collect();
        let width = wanted.len() + 1;
        let mut instead = vec![0; 64 * wanted.len()];
        for letter in 0..words.count {
            let own = char::from_u32(words.letters[letter] as u32).unwrap_or(' ');
            let c = own.to_lowercase().next().unwrap_or(own);
            for (at, &typed) in wanted.iter().enumerate() {
                let alike = || SOUNDS.iter().find(|(pair, _)| typed != c && pair.contains(typed) && pair.contains(c)).map(|one| one.1);
                instead[letter * wanted.len() + at] = if typed == c { (own != c) as u32 } else { alike().unwrap_or(if near(typed, c) { 8 } else { OTHER }) };
            }
        }
        // As many rows as a word may have letters with those that were left out.
        let mut rows = vec![0; width * (wanted.len() + 5)];
        for at in 1..width { rows[at] = rows[at - 1] + Self::extra(&wanted, at - 1); }
        Self { words, wanted, instead, rows, path: Vec::new(), limit: 0, found: Vec::new() }
    }
    // A letter that is there and should not be.
    fn extra(wanted: &[char], at: usize) -> u32 {
        let doubled = at > 0 && wanted[at] == wanted[at - 1];
        if doubled || wanted[at] == '\'' { 5 } else if wanted[at] == 'ь' { 6 } else if at == 0 { LETTER + 1 } else { LETTER }
    }
    // A letter that should be there and is not.
    fn missing(before: Option<char>, c: char) -> u32 { if before == Some(c) || c == '\'' { 5 } else if c == 'ь' { 6 } else if matches!(c, 'д' | 'т' | 'в' | 'л') { 8 } else { LETTER } }

    fn walk(&mut self, state: usize, depth: usize) {
        let (words, width) = (self.words, self.wanted.len() + 1);
        if (depth + 1) * width > self.rows.len() { return; }
        for step in words.steps(state) {
            let own = char::from_u32(words.letters[step.letter] as u32).unwrap_or(' ');
            let c = own.to_lowercase().next().unwrap_or(own);
            let (row, above) = (depth * width, (depth - 1) * width);
            let missing = Self::missing(self.path.last().map(|letter| letter.0), c);
            self.rows[row] = self.rows[above] + missing + if depth == 1 { 1 } else { 0 };
            let mut least = self.rows[row];
            for at in 1..width {
                let mut cost = (self.rows[above + at - 1] + self.instead[step.letter * (width - 1) + at - 1])
                    .min(self.rows[above + at] + missing)
                    .min(self.rows[row + at - 1] + Self::extra(&self.wanted, at - 1));
                if depth > 1 && at > 1 && self.wanted[at - 1] == self.path[depth - 2].0 && self.wanted[at - 2] == c && self.wanted[at - 1] != c { cost = cost.min(self.rows[row - 2 * width + at - 2] + TURNED); }
                self.rows[row + at] = cost;
                least = least.min(cost);
            }
            if least > self.limit { continue; }
            self.path.push((c, own));
            let cost = self.rows[row + width - 1];
            if step.suggested && cost <= self.limit { self.found.push((cost, self.path.iter().map(|letter| letter.1).collect())); }
            self.walk(step.next, depth + 1);
            self.path.pop();
        }
    }
}
