//! Words found in a book (266-APP-0274), letters' case, ё and е, and the kinds of dashes and quotes aside. No system calls:
//! tested on the host by tests/read_host.rs.
use crate::book::{Block, Book, Place};
use alloc::vec::Vec;

/// What was found: characters `from..to` of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit { pub place: Place, pub block: usize, pub from: usize, pub to: usize }

// The characters compared, each with its place in the text: spaces that follow one another are one.
fn folded(text: &str) -> Vec<(char, usize)> {
    let mut out: Vec<(char, usize)> = Vec::with_capacity(text.len());
    for (at, ch) in text.chars().enumerate() {
        let ch = match ch {
            '\u{AD}' => continue,
            '–' | '—' | '\u{2011}' => '-',
            '«' | '»' | '“' | '”' | '„' => '"',
            '’' | '‘' => '\'',
            'ё' | 'Ё' => 'е',
            _ if ch.is_whitespace() => ' ',
            _ => ch.to_lowercase().next().unwrap_or(ch),
        };
        if ch == ' ' && out.last().is_some_and(|last| last.0 == ' ') { continue; }
        out.push((ch, at));
    }
    out
}

fn hits<'a>(chapter: usize, blocks: &'a [Block], words: &'a [char]) -> impl Iterator<Item = Hit> + 'a {
    blocks.iter().enumerate().flat_map(move |(index, block)| {
        let text = folded(&block.text);
        (0..(text.len() + 1).saturating_sub(words.len())).filter(|&i| text[i..].iter().zip(words).all(|(have, want)| have.0 == *want))
            .map(|i| { let (from, last) = (text[i].1, text[i + words.len() - 1].1); Hit { place: Place { chapter, at: block.at + from }, block: index, from, to: last + 1 } })
            .collect::<Vec<_>>()
    })
}

/// The first place `words` are at from `from` on, or with `back` the last before it, going round the end; whether it did.
#[allow(dead_code)]
pub fn find(book: &dyn Book, words: &str, from: Place, back: bool) -> Option<(Hit, bool)> { find_while(book, words, from, back, &mut |_| true).unwrap_or(None) }

/// The same as long as it is wanted, which is asked before each chapter is looked through: else the chapter it stopped at.
pub fn find_while(book: &dyn Book, words: &str, from: Place, back: bool, wanted: &mut dyn FnMut(usize) -> bool) -> Result<Option<(Hit, bool)>, usize> {
    let words: Vec<char> = folded(words.trim()).into_iter().map(|ch| ch.0).collect();
    if words.is_empty() { return Ok(None); }
    let count = book.chapters();
    for step in 0..=count {
        let chapter = if back { (from.chapter + 2 * count - step) % count } else { (from.chapter + step) % count };
        if !wanted(chapter) { return Err(chapter); }
        let (blocks, _) = book.chapter(chapter);
        // The chapter begun in is looked through twice: on this side of the place, and at last on the other.
        let (first, last) = (step == 0, step == count);
        let within = |hit: &Hit| if first { (hit.place >= from) != back } else { !last || (hit.place >= from) == back };
        let found = if back { hits(chapter, &blocks, &words).filter(within).last() } else { hits(chapter, &blocks, &words).find(within) };
        if let Some(hit) = found { return Ok(Some((hit, last || if back { chapter > from.chapter } else { chapter < from.chapter }))); }
    }
    Ok(None)
}
