//! The dialog that says which rows of a table are shown by one of its columns (259-APP-0292): the texts the column has
//! to tick, or two conditions.
use crate::book::{Seen, Test};
use crate::form::{Form, Told};
use crate::keys::{Code, Key};
use crate::tui::widgets::{dialog, Buttons, Edit, InputLine, ListState};
use crate::tui::{Grid, Rect, Theme};
use crate::formula::exact;
use crate::value::{read, Locale};
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// More different texts than that are not offered to be ticked.
pub const MOST: usize = 50_000;
const WIDE: usize = 58;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus { Find, List, Conditions }

pub struct Sieve {
    pub column: u32,
    title: String,
    /** The texts and which of them are ticked; none if there are too many. */ seen: Option<Vec<(Seen, bool)>>,
    // Those the typed text lets be seen, as places in `seen`.
    listed: Vec<usize>,
    find: InputLine,
    list: ListState,
    conditions: Form,
    focus: Focus,
    locale: Locale,
    rows: Rect,
    find_at: Rect,
    wrong: Option<&'static str>,
}

/// What came of a key: nothing yet, the dialog is left, or this is the column's test now.
pub enum Chosen { Nothing, Cancel, Test(Option<Test>) }

impl Sieve {
    pub fn new(column: u32, title: String, seen: Option<Vec<Seen>>, test: Option<&Test>, locale: Locale) -> Self {
        let among = match test { Some(Test::Among(texts)) => Some(texts), _ => None };
        let (tests, any) = match test { Some(Test::Where { tests, any }) => (&tests[..], *any), _ => (&[][..], false) };
        let typed = |index: usize| tests.get(index).map_or(String::new(), |test| turned(test, locale.neutral(), locale));
        let conditions = Form::new("").text("Or a condition: >5, <>Tea, T*, = (empty)", &typed(0)).text("And another one:", &typed(1)).tick("Either of the two is enough", any);
        let seen: Option<Vec<(Seen, bool)>> = seen.map(|seen| seen.into_iter().map(|seen| { let on = among.is_none_or(|among| among.contains(&seen.text)); (seen, on) }).collect());
        let mut sieve = Self { column, title, focus: if seen.is_none() || !tests.is_empty() { Focus::Conditions } else { Focus::List }, seen, listed: Vec::new(), find: InputLine::new(), list: ListState::default(), conditions, locale, rows: Rect::default(), find_at: Rect::default(), wrong: None };
        sieve.narrow();
        sieve
    }

    // Only the texts that have what is typed.
    fn narrow(&mut self) {
        let part = self.find.as_str().to_lowercase();
        self.listed = self.seen.iter().flatten().enumerate().filter(|(_, (seen, _))| part.is_empty() || seen.shown.to_lowercase().contains(&part)).map(|(at, _)| at).collect();
        self.list = ListState::default();
    }
    // A line of the list: the first one is for all of them.
    fn tick(&mut self, line: usize) {
        let Some(seen) = &mut self.seen else { return };
        match line.checked_sub(1) {
            None => { let on = !self.listed.iter().all(|&at| seen[at].1); for &at in &self.listed { seen[at].1 = on; } }
            Some(line) => if let Some(&at) = self.listed.get(line) { seen[at].1 = !seen[at].1; },
        }
        self.wrong = None;
    }

    pub fn key(&mut self, key: Key) -> Chosen {
        let height = self.rows.h;
        match key.code() {
            Code::Esc | Code::F(10) => return Chosen::Cancel,
            Code::Enter => return self.done(),
            Code::Tab => {
                self.focus = match (self.focus, key.shift()) {
                    _ if self.seen.is_none() => { self.conditions.key(key); Focus::Conditions }
                    (Focus::Find, false) | (Focus::Conditions, true) if self.focus == Focus::Find || self.conditions.first() => Focus::List,
                    (Focus::List, false) => { self.conditions.go(0); Focus::Conditions }
                    (Focus::List, true) => Focus::Find,
                    (Focus::Find, _) => { self.conditions.go(2); Focus::Conditions }
                    (Focus::Conditions, false) if self.conditions.last() => Focus::Find,
                    _ => { self.conditions.key(key); Focus::Conditions }
                };
            }
            _ => match self.focus {
                Focus::Conditions => {
                    // Up from the first one goes back to the list.
                    if key.code() == Code::Up && self.conditions.first() { if self.seen.is_some() { self.focus = Focus::List; } return Chosen::Nothing; }
                    if key.code() == Code::Down && self.conditions.last() { return Chosen::Nothing; }
                    if self.conditions.key(key) != Told::Nothing { return Chosen::Cancel; }
                    self.wrong = None;
                }
                Focus::List if key.text() == Some(' ') => self.tick(self.list.selected),
                Focus::List if key.code() == Code::Up && self.list.selected == 0 => self.focus = Focus::Find,
                Focus::List if key.code() == Code::Down && self.list.selected == self.listed.len() => { self.conditions.go(0); self.focus = Focus::Conditions; }
                Focus::List if self.list.key(key, self.listed.len() + 1, height) => {}
                Focus::Find if matches!(key.code(), Code::Down | Code::PageDown) => self.focus = Focus::List,
                // What is typed at the list looks for a text in it.
                _ => { self.focus = Focus::Find; if self.find.key(key) == Edit::Changed { self.narrow(); self.wrong = None; } }
            },
        }
        Chosen::Nothing
    }

    // What the dialog says: conditions before ticks, and of the ticks only those that are seen.
    fn done(&mut self) -> Chosen {
        let tests: Vec<String> = (0..2).map(|index| self.conditions.typed(index).trim()).filter(|typed| !typed.is_empty()).map(|typed| turned(typed, self.locale, self.locale.neutral())).collect();
        if !tests.is_empty() { return Chosen::Test(Some(Test::Where { any: tests.len() > 1 && self.conditions.ticked(2), tests })); }
        let Some(seen) = &self.seen else { return Chosen::Test(None) };
        let ticked: BTreeSet<String> = self.listed.iter().map(|&at| &seen[at]).filter(|(_, on)| *on).map(|(seen, _)| seen.text.clone()).collect();
        if ticked.len() == seen.len() { return Chosen::Test(None); }
        if ticked.is_empty() { self.wrong = Some("nothing is ticked: no row would be shown"); return Chosen::Nothing; }
        Chosen::Test(Some(Test::Among(ticked)))
    }

    /// The mouse in the dialog; none if nothing came of it.
    pub fn pointer(&mut self, x: usize, y: usize, pressed: bool, wheel: i32) -> bool {
        let lines = self.listed.len() + 1;
        if wheel != 0 && self.seen.is_some() { self.list.select((self.list.selected as i64 + wheel as i64).clamp(0, lines as i64 - 1) as usize, lines, self.rows.h); self.focus = Focus::List; return true; }
        if !pressed { return false; }
        if self.find_at.contains(x, y) { self.focus = Focus::Find; return true; }
        if self.rows.contains(x, y) {
            let line = self.list.top + y - self.rows.y;
            if line >= lines { return false; }
            (self.focus, self.list.selected) = (Focus::List, line);
            self.tick(line);
            return true;
        }
        let pressed = self.conditions.press(x, y);
        if pressed { self.focus = Focus::Conditions; }
        pressed
    }

    /// Draws it; returns where the cursor is, and the buttons.
    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> (Option<(usize, usize)>, Buttons) {
        // The list has what room there is; without it only the conditions are there.
        let rows = if self.seen.is_some() { (self.listed.len() + 1).max(6).min(grid.rows.saturating_sub(16).max(2)) } else { 0 };
        let mut inner = dialog(grid, &self.title, WIDE, rows + 9 + (rows > 0) as usize, theme);
        let foot = Buttons::foot(grid, inner, &["OK", "Cancel"], theme);
        inner.h = inner.h.saturating_sub(1);
        let (x, w) = (inner.x, inner.w);
        let mut cursor = None;
        let mut y = inner.y;
        if let Some(seen) = &self.seen {
            grid.text_max(x + 1, y, "Look for:", 10, theme.dialog);
            self.find_at = Rect::new(x + 11, y, w.saturating_sub(12), 1);
            let column = self.find.draw(grid, self.find_at.x, y, self.find_at.w, theme.input);
            if self.focus == Focus::Find { cursor = Some((column, y)); }
            y += 1;
            let lines = self.listed.len() + 1;
            self.rows = Rect::new(x, y, w, rows);
            self.list.scroll(lines, rows);
            for line in (self.list.top..lines).take(rows) {
                let style = if line == self.list.selected && self.focus == Focus::List { theme.selected } else { theme.dialog };
                let at = y + line - self.list.top;
                grid.text_padded(x, at, "", w, style);
                let (on, text, count) = match line.checked_sub(1) {
                    None => (self.listed.iter().all(|&at| seen[at].1), if self.find.is_empty() { "all" } else { "all of these" }, self.listed.iter().map(|&at| seen[at].0.count).sum()),
                    Some(line) => { let (seen, on) = &seen[self.listed[line]]; (*on, if seen.shown.is_empty() { "(empty)" } else { seen.shown.as_str() }, seen.count) }
                };
                grid.text(x + 1, at, if on { "[x]" } else { "[ ]" }, style);
                let text: String = text.chars().take(w).map(|c| if c.is_control() { ' ' } else { c }).collect();
                grid.text_max(x + 5, at, &text, w.saturating_sub(15), style);
                grid.text_right(x + w - 1, at, &count.to_string(), style);
            }
            y += rows;
        } else {
            grid.text_max(x + 1, y, &format!("The column has more than {} different texts.", MOST), w.saturating_sub(2), theme.dialog);
            y += 1;
        }
        let height = inner.bottom().saturating_sub(y + 1);
        let typed = self.conditions.draw_in(grid, Rect::new(x, y, w, height), self.focus == Focus::Conditions, theme);
        if self.focus == Focus::Conditions { cursor = typed; }
        let last = inner.bottom() - 1;
        match self.wrong {
            Some(wrong) => { grid.text_max(x + 1, last, wrong, w.saturating_sub(2), theme.error); }
            None => { grid.text_max(x + 1, last, "Space ticks, Enter takes, Esc leaves it", w.saturating_sub(2), theme.dialog); }
        }
        (cursor, foot)
    }
}

// A condition with its number written another way.
fn turned(test: &str, from: Locale, to: Locale) -> String {
    let signs = test.len() - test.trim_start_matches(['<', '>', '=']).len();
    match read(&test[signs..], from) { Some(number) if from != to => format!("{}{}", &test[..signs], exact(number, to)), _ => String::from(test) }
}
