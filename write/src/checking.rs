//! Going through the words of a document that are not in the dictionaries (258-APP-0345), one after another. No system calls:
//! tested on the host by tests/write_screen_host.rs.
use crate::editing::Place;
use crate::screen::{Dialog, Screen};
use crate::spelling::next_unknown;
use alloc::format;
use alloc::string::String;
use mind::misspelt::{Asked, Told, BESIDE};
use mind::spell::small;

/// Where the going through began, whether it goes on from the document's start, and how many words were changed.
#[derive(Clone, Copy, Debug)]
pub struct Going { began: Place, round: bool, changed: usize }

// How much of two words is the same at their beginnings and at their ends: letters that stay keep their looks. Those put in
// between others have the look of the one before them.
fn apart(old: &str, new: &str) -> (usize, usize) {
    let same = |pairs: &mut dyn Iterator<Item = (char, char)>| pairs.take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    let head = same(&mut old.chars().zip(new.chars()));
    let tail = same(&mut old[head..].chars().rev().zip(new[head..].chars().rev()));
    if head + tail < old.len() { return (head, tail); }
    match old[..head].chars().next_back() { Some(c) => (head - c.len_utf8(), tail), None => (0, tail - old.chars().next().map_or(0, char::len_utf8)) }
}

impl Screen {
    /// Goes through the words that are not known, from the one at the cursor on.
    pub(crate) fn check_spelling(&mut self) {
        let cursor = self.editor.selection().map_or(self.editor.cursor(), |(from, _)| from);
        let (from, _) = self.editor.word_at(cursor);
        self.spelling.look(&self.editor.document, self.editor.version);
        self.next_word(from, Going { began: from, round: false, changed: 0 });
    }

    // The next word from a place on; past the document's end those from its start to where it began.
    fn next_word(&mut self, from: Place, mut going: Going) {
        let Some(speller) = self.spelling.speller.take() else { return self.say(false, "The dictionaries cannot be read") };
        let (document, end, whole) = (&self.editor.document, Place { paragraph: usize::MAX, at: 0 }, self.spelling.whole);
        let mut found = next_unknown(document, from, if going.round { going.began } else { end }, (&speller, whole), self.stop);
        if found == Ok(None) && !going.round && going.began > Place::default() { going.round = true; found = next_unknown(document, Place::default(), going.began, (&speller, whole), self.stop); }
        if let Ok(Some((place, to))) = found {
            let text = document.paragraphs[place.paragraph].text();
            let bound = |at: usize| (0..=at.min(text.len())).rev().find(|&at| text.is_char_boundary(at)).unwrap_or(0);
            let (low, high) = (bound(place.at.saturating_sub(4 * BESIDE)), bound(to + 4 * BESIDE));
            self.dialog = Some(Dialog::Spelling(Asked::new(&text[low..high], place.at - low, to - low, &speller), going));
            self.editor.select(place, Place { at: to, ..place });
            self.follows(true);
        }
        self.spelling.speller = Some(speller);
        match found {
            Err(()) => self.say(false, "Stopped"),
            Ok(None) if going.changed > 0 => self.say(true, format!("All words are gone through, {} changed", going.changed)),
            Ok(None) => self.say(true, "All words are gone through"),
            Ok(Some(_)) => {}
        }
    }

    /// Does what was asked of the word, and goes on to the next.
    pub(crate) fn spelled(&mut self, asked: Asked, mut going: Going, told: Told) {
        let Some((from, to)) = self.editor.selection() else { return };
        let mut next = to;
        match told {
            Told::Stay => { self.dialog = Some(Dialog::Spelling(asked, going)); return; }
            Told::Leave => return,
            Told::Skip => {}
            Told::Change => {
                let (old, new) = (asked.word(), asked.new_word());
                if new != old {
                    let (head, tail) = apart(old, new);
                    let done = self.editor.exchange(&[(from.paragraph, from.at + head..to.at - tail, String::from(&new[head..new.len() - tail]))]);
                    if let Err(why) = done { return self.say(false, why); }
                    going.changed += 1;
                    next.at = from.at + new.len();
                    if going.round && going.began.paragraph == from.paragraph { going.began.at = going.began.at + new.len() - old.len(); }
                    self.editor.go(next, false);
                }
            }
            Told::Pass => { self.spelling.skipped.push(small(asked.word())); self.spelling.own(&self.settings.words); }
            Told::Own => {
                self.settings.words.push(small(asked.word()));
                if !self.settings.fit() { self.settings.words.pop(); return self.say(false, "The settings would be too long with it"); }
                self.setting(|_| {});
                self.spelling.own(&self.settings.words);
            }
        }
        self.next_word(next, going);
    }
}
