//! A dialog over one word that is not in the dictionaries (257-APP-0321, 258-APP-0345): what may have been meant, a line for
//! what is put in its place, and what is done with it; for `edit` and `write`.
use crate::abi::{KEY_ENTER, KEY_ESC, KEY_F1};
use crate::keys::{Code, Key};
use crate::spell::Speller;
use crate::tui::widgets::{dialog, Buttons, Edit, InputLine, ListState};
use crate::tui::{Grid, Rect, Theme};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// How much of a text is shown on either side of the word.
pub const BESIDE: usize = 30;

/// A word that is asked about.
pub struct Asked {
    /// The text before it, the word, and the text after it.
    around: [String; 3],
    /// What may have been meant.
    meant: Vec<String>,
    list: ListState,
    // What is put in the word's place.
    line: InputLine,
    // Where the list and the buttons are on the screen.
    rows: Rect,
    foot: Buttons,
}

/// What is asked of the word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told { Stay, Leave, Change, Skip, /** All like it are passed over. */ Pass, /** It is a word of the user's. */ Own }

impl Asked {
    /// The word is `from..to` of `text`, a part of a line or of a paragraph.
    pub fn new(text: &str, from: usize, to: usize, speller: &Speller) -> Self {
        let shown = |text: &str| text.replace(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{FFFC}'), " ");
        let (before, after) = (shown(&text[..from]), shown(&text[to..]));
        let count = before.chars().count();
        let around = [before.chars().skip(count.saturating_sub(BESIDE)).collect(), String::from(&text[from..to]), after.chars().take(BESIDE).collect()];
        let mut asked = Self { meant: speller.suggest(&around[1]), around, list: ListState::default(), line: InputLine::new(), rows: Rect::default(), foot: Buttons::default() };
        asked.line.set(&asked.around[1]);
        asked.take();
        asked
    }
    pub fn word(&self) -> &str { &self.around[1] }
    /// What is put in its place.
    pub fn new_word(&self) -> &str { self.line.as_str() }

    // The one chosen goes into the line.
    fn take(&mut self) { if let Some(one) = self.meant.get(self.list.selected) { self.line.set(one); } }

    pub fn key(&mut self, key: Key) -> Told {
        match key.code() {
            Code::Esc | Code::F(10) => return Told::Leave,
            Code::Enter => return Told::Change,
            Code::F(1 | 7) => return Told::Skip,
            Code::F(8) => return Told::Pass,
            Code::F(2) => return Told::Own,
            Code::Up | Code::Down | Code::PageUp | Code::PageDown => { self.list.key(key, self.meant.len(), self.rows.h); self.take(); }
            _ => if self.line.key(key) == Edit::Cancel { return Told::Leave; },
        }
        Told::Stay
    }

    /// The mouse at a cell; none: nothing is another one for it.
    pub fn pointer(&mut self, x: usize, y: usize, pressed: bool, wheel: i32) -> Option<Told> {
        if let Some(key) = self.foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_F1 + 6, 0), (KEY_F1 + 7, 0), (KEY_F1 + 1, 0), (KEY_ESC, 0)]).filter(|_| pressed) { return Some(self.key(key)); }
        let len = self.meant.len();
        if wheel != 0 && len > 0 {
            self.list.select((self.list.selected as i64 + 3 * wheel as i64).clamp(0, len as i64 - 1) as usize, len, self.rows.h);
            self.take();
            return Some(Told::Stay);
        }
        let row = self.list.top + y.saturating_sub(self.rows.y);
        if !pressed || !self.rows.contains(x, y) || row >= len { return None; }
        self.list.selected = row;
        self.take();
        Some(Told::Change)
    }

    /// Draws it; gives where the cursor is.
    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
        let height = self.meant.len().clamp(1, grid.rows.saturating_sub(8).max(1));
        let inner = dialog(grid, "Not in the dictionaries", 76, height + 8, theme);
        let mut x = inner.x + 1;
        for (part, style) in self.around.iter().zip([theme.dialog, theme.error, theme.dialog]) { x += grid.text_max(x, inner.y, part, inner.right().saturating_sub(x), style); }
        let column = self.line.draw(grid, inner.x + 1, inner.y + 2, inner.w.saturating_sub(2), theme.input);
        self.rows = Rect::new(inner.x, inner.y + 4, inner.w, inner.h.saturating_sub(6).min(height));
        self.foot = Buttons::words(grid, inner.x + 1, inner.bottom().saturating_sub(1), inner.w.saturating_sub(2), &["Enter: change it", "F7: skip", "F8: skip all", "F2: my word", "Esc: close"], theme.dialog);
        self.list.scroll(self.meant.len(), self.rows.h);
        for row in 0..self.rows.h {
            let index = self.list.top + row;
            let text = self.meant.get(index).map_or(String::from(if self.meant.is_empty() { " Nothing like it is known: write it above" } else { "" }), |one| format!(" {one}"));
            grid.text_padded(inner.x, self.rows.y + row, &text, inner.w, if index == self.list.selected && !self.meant.is_empty() { theme.selected } else { theme.dialog });
        }
        Some((column, inner.y + 2))
    }

    /// For the log.
    pub fn status(&self) -> String { format!("WORD={} PLACE={}/{}", self.word(), (self.list.selected + 1).min(self.meant.len()), self.meant.len()) }
}
