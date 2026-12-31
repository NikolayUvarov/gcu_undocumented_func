//! Where a word may be broken at a line's end (266-APP-0274): in Russian by the rules of its orthography, in English by
//! the patterns of TeX (third_party/hyphen, with its notice). No system calls: tested on the host by tests/read_host.rs.
use alloc::vec::Vec;

const ENGLISH: &str = include_str!("../../third_party/hyphen/hyph-en-us.tex");
/// The letters of a word looked at, at most.
const WORD_MOST: usize = 64;

/// The patterns, in the order of their letters, and the words they are wrong for.
pub struct Hyphens { patterns: Vec<&'static str>, exceptions: Vec<&'static str> }

// A pattern's letters without its digits, compared one by one.
fn letters(pattern: &str) -> impl Iterator<Item = u8> + '_ { pattern.bytes().filter(|b| !b.is_ascii_digit()) }

fn vowel(ch: char) -> bool { "аеёиоуыэюяіїє".contains(ch) }
fn russian(ch: char) -> bool { matches!(ch, 'а'..='я' | 'ё' | 'і' | 'ї' | 'є' | 'ґ' | 'ў') }

impl Hyphens {
    pub fn new() -> Self {
        let (mut patterns, mut exceptions, mut within) = (Vec::new(), Vec::new(), "");
        for line in ENGLISH.lines().map(|line| line.split('%').next().unwrap_or("").trim()) {
            match line { "" => {} "}" => within = "", _ if line.starts_with('\\') => within = line, _ if within.starts_with("\\patterns") => patterns.push(line), _ => exceptions.push(line) }
        }
        patterns.sort_unstable_by(|a, b| letters(a).cmp(letters(b)));
        Self { patterns, exceptions }
    }

    /// The places `word`, of letters alone, may be broken at: the letters before each.
    pub fn places(&self, word: &[char]) -> Vec<usize> {
        let word: Vec<char> = word.iter().map(|&ch| ch.to_lowercase().next().unwrap_or(ch)).collect();
        if word.len() < 4 || word.len() > WORD_MOST { return Vec::new(); }
        if word.iter().all(|&ch| russian(ch)) { return by_rules(&word); }
        if word.iter().all(char::is_ascii_lowercase) { return self.by_patterns(&word); }
        Vec::new()
    }

    fn by_patterns(&self, word: &[char]) -> Vec<usize> {
        let plain = |exception: &str| exception.bytes().filter(|&b| b != b'-').map(char::from).eq(word.iter().copied());
        if let Some(exception) = self.exceptions.iter().find(|e| plain(e)) {
            let mut before = 0;
            return exception.bytes().filter_map(|b| if b == b'-' { Some(before) } else { before += 1; None }).collect();
        }
        // The word between two points, as the patterns mark its ends; `said[i]`: the greatest digit before letter i.
        let mut text = Vec::with_capacity(word.len() + 2);
        text.push(b'.');
        text.extend(word.iter().map(|&ch| ch as u8));
        text.push(b'.');
        let mut said = [0u8; WORD_MOST + 3];
        for from in 0..text.len() {
            let mut among = &self.patterns[..];
            for length in 1..=text.len() - from {
                let last = text[from + length - 1];
                // Those that go on with `last`, of those that begin as the word does here.
                let nth = |pattern: &&str| letters(pattern).nth(length - 1);
                let low = among.partition_point(|p| nth(p) < Some(last));
                let high = among.partition_point(|p| nth(p) <= Some(last));
                among = &among[low..high];
                if among.is_empty() { break; }
                if let Some(pattern) = among.first().filter(|p| letters(p).count() == length) {
                    let mut at = from;
                    for b in pattern.bytes() { if b.is_ascii_digit() { said[at] = said[at].max(b - b'0'); } else { at += 1; } }
                }
            }
        }
        // Two letters stay at least, and three go on. The point before the word is one place.
        (2..=word.len() - 3).filter(|&at| said[at + 1] % 2 == 1).collect()
    }
}

// A part has a vowel and two letters at least; a consonant is not parted from the vowel after it, nor й, ь and ъ from the
// letter before; two like consonants between vowels are parted from each other.
fn by_rules(word: &[char]) -> Vec<usize> {
    let vowels: Vec<usize> = (0..word.len()).filter(|&i| vowel(word[i])).collect();
    let mut places = Vec::new();
    for pair in vowels.windows(2) {
        let (from, to) = (pair[0] + 1, pair[1]);
        // й, ь and ъ belong to what is before them.
        let sticks = |i: usize| matches!(word[i], 'й' | 'ь' | 'ъ');
        let mut found: Vec<usize> = Vec::new();
        match to - from {
            0 => found.push(to),
            1 => found.push(if sticks(from) { to } else { from }),
            count => {
                if let Some(twice) = (from..to - 1).find(|&i| word[i] == word[i + 1]) { found.push(twice + 1); }
                else {
                    let last = to - 1;
                    found.push(if sticks(last) { to } else { last });
                    // й closes its syllable: край-ность.
                    if word[from] == 'й' || word[from] == 'ь' { found.push(from + 1); }
                    else if count > 2 && !sticks(from + 1) { found.push(from + 1); }
                }
            }
        }
        for at in found {
            if at >= 2 && word.len() - at >= 2 && !sticks(at) && word[at] != 'ы' && !places.contains(&at) { places.push(at); }
        }
    }
    places.sort_unstable();
    places
}
