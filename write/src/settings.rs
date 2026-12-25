//! What `write` keeps of how the user has it (258-APP-0340): a text in the program's own directory, a line for each setting.
//! No system calls: tested on the host by tests/write_screen_host.rs.
use alloc::format;
use alloc::string::String;

/// The file they are in, and the most bytes read of it.
pub const NAME: &str = "settings";
pub const READ: usize = 4 << 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings { /** White on a dark ground. */ pub night: bool, /** The text takes the whole width of the screen. */ pub wide: bool, /** What is not saved is kept for a crash. */ pub texts: bool }

impl Default for Settings { fn default() -> Self { Self { night: false, wide: false, texts: true } } }

const ROWS: [(&str, &str, &str); 3] = [("colours", "night", "paper"), ("width", "whole", "narrow"), ("texts", "kept", "not-kept")];

impl Settings {
    fn row(&mut self, row: usize) -> &mut bool { match row { 0 => &mut self.night, 1 => &mut self.wide, _ => &mut self.texts } }

    pub fn text(&self) -> String {
        let mut all = self.clone();
        ROWS.iter().enumerate().map(|(row, (name, yes, no))| format!("{} = {}\n", name, if *all.row(row) { yes } else { no })).collect()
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
            match one { Some((row, on)) => *all.row(row) = on, None => { wrong.get_or_insert(nth + 1); } }
        }
        (all, wrong)
    }
}
