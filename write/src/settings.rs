//! What `write` keeps of how the user has it (258-APP-0340): a text in the program's own directory, a line for each setting.
//! No system calls: tested on the host by tests/write_screen_host.rs.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::spell::small;

/// The file they are in, and the most bytes read of it.
pub const NAME: &str = "settings";
pub const READ: usize = 64 << 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings { /** White on a dark ground. */ pub night: bool, /** The text takes the whole width of the screen. */ pub wide: bool, /** What is not saved is kept for a crash. */ pub texts: bool, /** The document is seen as its pages, or as a text; none: not chosen yet. */ pub pages: Option<bool>, /** Words that are in no dictionary are marked (258-APP-0345). */ pub spelling: bool, /** Comments are seen beside the text. */ pub comments: bool, /** There is a ruler above the pages (258-APP-0360). */ pub ruler: bool, /** Who writes the comments. */ pub name: String, /** The user's own words, in small letters. */ pub words: Vec<String> }

impl Default for Settings { fn default() -> Self { Self { night: false, wide: false, texts: true, pages: None, spelling: true, comments: true, ruler: true, name: String::new(), words: Vec::new() } } }

const ROWS: [(&str, &str, &str); 7] = [("colours", "night", "paper"), ("width", "whole", "narrow"), ("texts", "kept", "not-kept"), ("spelling", "marked", "not-marked"), ("comments", "shown", "hidden"), ("ruler", "shown", "hidden"), ("view", "pages", "text")];

impl Settings {
    fn row(&self, row: usize) -> Option<bool> { match row { 0 => Some(self.night), 1 => Some(self.wide), 2 => Some(self.texts), 3 => Some(self.spelling), 4 => Some(self.comments), 5 => Some(self.ruler), _ => self.pages } }
    fn sets(&mut self, row: usize, on: bool) { match row { 0 => self.night = on, 1 => self.wide = on, 2 => self.texts = on, 3 => self.spelling = on, 4 => self.comments = on, 5 => self.ruler = on, _ => self.pages = Some(on) } }

    pub fn text(&self) -> String {
        let mut text: String = ROWS.iter().enumerate().filter_map(|(row, (name, yes, no))| Some(format!("{} = {}\n", name, if self.row(row)? { yes } else { no }))).collect();
        if !self.name.is_empty() { text += &format!("name = {}\n", self.name); }
        // The words that are right though no dictionary has them, so many on a line as are easily read.
        let mut column = usize::MAX;
        for word in &self.words {
            let count = word.chars().count() + 1;
            if column.saturating_add(count) > 118 { text += if column == usize::MAX { "words =" } else { "\nwords =" }; column = 7; }
            text.push(' ');
            text += word;
            column += count;
        }
        if !self.words.is_empty() { text.push('\n'); }
        text
    }
    /// Whether all of it is read again.
    pub fn fit(&self) -> bool { self.text().len() <= READ }

    /// The settings of a text, and the first line of it that says none.
    pub fn read(text: &str) -> (Self, Option<usize>) {
        let (mut all, mut wrong) = (Self::default(), None);
        for (nth, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            if let Some(("words", words)) = line.split_once('=').map(|(name, words)| (name.trim(), words)) {
                for word in words.split_whitespace().map(small) { if !all.words.contains(&word) { all.words.push(word); } }
                continue;
            }
            if let Some(("name", name)) = line.split_once('=').map(|(name, value)| (name.trim(), value.trim())) { all.name = name.into(); continue; }
            let one = line.split_once('=').and_then(|(name, value)| {
                let row = ROWS.iter().position(|one| one.0 == name.trim())?;
                Some((row, match value.trim() { value if value == ROWS[row].1 => true, value if value == ROWS[row].2 => false, _ => return None }))
            });
            match one { Some((row, on)) => all.sets(row, on), None => { wrong.get_or_insert(nth + 1); } }
        }
        (all, wrong)
    }
}
