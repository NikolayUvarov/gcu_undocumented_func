//! What `write` keeps of how the user has it (258-APP-0340): a text in the program's own directory, a line for each setting.
//! No system calls: tested on the host by tests/write_screen_host.rs.
use alloc::format;
use alloc::string::String;

/// The file they are in, and the most bytes read of it.
pub const NAME: &str = "settings";
pub const READ: usize = 4 << 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings { /** White on a dark ground. */ pub night: bool, /** The text takes the whole width of the screen. */ pub wide: bool, /** What is not saved is kept for a crash. */ pub texts: bool, /** The document is seen as its pages, or as a text; none: not chosen yet. */ pub pages: Option<bool> }

impl Default for Settings { fn default() -> Self { Self { night: false, wide: false, texts: true, pages: None } } }

const ROWS: [(&str, &str, &str); 4] = [("colours", "night", "paper"), ("width", "whole", "narrow"), ("texts", "kept", "not-kept"), ("view", "pages", "text")];

impl Settings {
    fn row(&self, row: usize) -> Option<bool> { match row { 0 => Some(self.night), 1 => Some(self.wide), 2 => Some(self.texts), _ => self.pages } }
    fn sets(&mut self, row: usize, on: bool) { match row { 0 => self.night = on, 1 => self.wide = on, 2 => self.texts = on, _ => self.pages = Some(on) } }

    pub fn text(&self) -> String {
        ROWS.iter().enumerate().filter_map(|(row, (name, yes, no))| Some(format!("{} = {}\n", name, if self.row(row)? { yes } else { no }))).collect()
    }

    /// The settings of a text, and the first line of it that says none.
    pub fn read(text: &str) -> (Self, Option<usize>) {
        let (mut all, mut wrong) = (Self::default(), None);
        for (nth, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            let one = line.split_once('=').and_then(|(name, value)| {
                let row = ROWS.iter().position(|one| one.0 == name.trim())?;
                Some((row, match value.trim() { value if value == ROWS[row].1 => true, value if value == ROWS[row].2 => false, _ => return None }))
            });
            match one { Some((row, on)) => all.sets(row, on), None => { wrong.get_or_insert(nth + 1); } }
        }
        (all, wrong)
    }
}
