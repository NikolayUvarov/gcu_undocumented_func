//! A dialog that chooses a file (257-APP-0285, shared since 259-APP-0291): a directory's names, those that hold what is
//! typed, and what is typed as a name of its own. It reads no directory: the program is asked for one's names. Host-tested
//! with the editor (tests/edit_host.rs) and `calc` (tests/calc_screen_host.rs).
use crate::fs::on_vfs;
use crate::keys::{Code, Key};
use crate::tui::widgets::{dialog, Buttons, Edit, InputLine, ListState};
use crate::tui::{Grid, Rect, Theme};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The directory a path lies in, as the path names it: `ram:` of `ram:a`, `data` of `data/a`, nothing of `a`.
pub fn parent(path: &str) -> &str { path.rfind('/').map_or_else(|| path.find(':').map_or("", |colon| &path[..=colon]), |slash| &path[..slash]) }
/// The path of `name` in the directory `dir`.
pub fn join(dir: &str, name: &str) -> String { let mut path = String::from(dir); if !dir.is_empty() && !dir.ends_with(':') { path.push('/'); } path.push_str(name); path }
/// Whether two paths name one file: the FAT volumes do not tell letters' cases apart, the store's do.
pub fn same(a: &str, b: &str) -> bool {
    let volume = |path: &str| path.find(':').map_or(0, |colon| colon + 1);
    let ((first, a), (second, b)) = (a.split_at(volume(a)), b.split_at(volume(b)));
    let (a, b) = (a.trim_start_matches('/'), b.trim_start_matches('/'));
    first.eq_ignore_ascii_case(second) && (a == b || on_vfs(first.trim_end_matches(':')) && a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase)))
}

/// A name in a directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry { pub name: String, pub dir: bool }

/// The names of a directory to choose a file from, those that hold what was typed.
pub struct Chooser { dir: String, /** The directory the program may go no higher than. */ root: String, line: InputLine, entries: Vec<Entry>, list: ListState, rows: Rect, foot: Buttons }

/// What a key or a press asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chosen { Nothing, Cancel, /** The names of this directory, for another chooser. */ List(String), Open(String) }

impl Chooser {
    pub fn new(dir: &str, root: &str, mut entries: Vec<Entry>) -> Self {
        entries.sort_by_key(|entry| (!entry.dir, entry.name.to_lowercase()));
        if !same(dir, root) && !dir.is_empty() && !dir.ends_with(':') { entries.insert(0, Entry { name: String::from(".."), dir: true }); }
        Self { dir: String::from(dir), root: String::from(root), line: InputLine::new(), entries, list: ListState::default(), rows: Rect::default(), foot: Buttons::default() }
    }

    // The rows offered: names that begin with what was typed, then those that hold it; and what was typed as a new name.
    fn offered(&self) -> (Vec<&Entry>, Option<&str>) {
        let typed = self.line.as_str().trim();
        let lower = typed.to_lowercase();
        if typed.contains(['/', ':']) { return (Vec::new(), Some(typed)); }
        let mut found: Vec<(bool, &Entry)> = self.entries.iter().filter_map(|entry| entry.name.to_lowercase().find(&lower).map(|at| (at > 0, entry))).filter(|(_, entry)| typed.is_empty() || entry.name != "..").collect();
        // The very name first, then one the volume takes for it.
        let named = |entry: &Entry| same(&join(&self.dir, &entry.name), &join(&self.dir, typed));
        found.sort_by_key(|&(inside, entry)| (entry.name != typed, !named(entry), inside));
        let new = !typed.is_empty() && !found.first().is_some_and(|(_, entry)| named(entry));
        (found.into_iter().map(|(_, entry)| entry).collect(), new.then_some(typed))
    }
    fn len(&self) -> usize { let (entries, new) = self.offered(); entries.len() + new.is_some() as usize }

    // The row that was taken: a directory is listed, a file opened.
    fn chosen(&self) -> Chosen {
        let (entries, new) = self.offered();
        let path = match (entries.get(self.list.selected), new) {
            (Some(entry), _) if entry.name == ".." => return Chosen::List(String::from(parent(&self.dir))),
            (Some(entry), _) if entry.dir => return Chosen::List(join(&self.dir, &entry.name)),
            (Some(entry), _) => join(&self.dir, &entry.name),
            (None, Some(typed)) if typed.trim_end_matches('/') == ".." && !same(&self.dir, &self.root) => return Chosen::List(String::from(parent(&self.dir))),
            // From the top directory, a path of its own, or one from the directory shown.
            (None, Some(typed)) if typed.starts_with('/') => join(&self.root, typed.trim_start_matches('/')),
            (None, Some(typed)) => if typed.contains(':') || (!self.root.is_empty() && typed.get(..self.root.len() + 1).is_some_and(|head| same(head, &join(&self.root, "")))) { String::from(typed) } else { join(&self.dir, typed) },
            (None, None) => return Chosen::Nothing,
        };
        if path.ends_with('/') { Chosen::List(String::from(path.trim_end_matches('/'))) } else { Chosen::Open(path) }
    }

    pub fn key(&mut self, key: Key) -> Chosen {
        match key.code() {
            Code::Esc | Code::F(3 | 10) => return Chosen::Cancel,
            Code::Enter => return self.chosen(),
            Code::Up | Code::Down | Code::PageUp | Code::PageDown => { let len = self.len(); self.list.key(key, len, self.rows.h); }
            _ => if self.line.key(key) == Edit::Changed { self.list = ListState::default(); },
        }
        Chosen::Nothing
    }

    /// A press takes a row or a button, the wheel moves along the rows; None: neither did anything.
    pub fn pointer(&mut self, x: usize, y: usize, pressed: bool, wheel: i32) -> Option<Chosen> {
        if let Some(key) = if pressed { self.foot.answer(x, y) } else { None } { return Some(self.key(key)); }
        let len = self.len();
        if wheel != 0 && len > 0 {
            let to = (self.list.selected as i64 + 3 * wheel as i64).clamp(0, len as i64 - 1) as usize;
            self.list.select(to, len, self.rows.h);
            return Some(Chosen::Nothing);
        }
        let row = self.list.top + y.saturating_sub(self.rows.y);
        if !pressed || !self.rows.contains(x, y) || row >= len { return None; }
        self.list.selected = row;
        Some(self.chosen())
    }

    /// Draws it with `height` rows of names, or as many as there is room for, `none` where there are none, and gives the
    /// text cursor's place.
    pub fn draw(&mut self, grid: &mut Grid, height: usize, none: &str, theme: &Theme) -> (usize, usize) {
        let title = format!("Open: {}", if self.dir.is_empty() { "/" } else { &self.dir });
        let inner = dialog(grid, &title, 64, height + 6, theme);
        let column = self.line.draw(grid, inner.x + 1, inner.y, inner.w.saturating_sub(2), theme.input);
        self.rows = Rect::new(inner.x, inner.y + 2, inner.w, inner.h.saturating_sub(4));
        self.foot = Buttons::foot(grid, inner, &["Open", "Cancel"], theme);
        let (mut list, (entries, new)) = (self.list, self.offered());
        let len = entries.len() + new.is_some() as usize;
        list.scroll(len, self.rows.h);
        if len == 0 { grid.text_max(inner.x + 1, self.rows.y, none, inner.w.saturating_sub(2), theme.dialog); }
        for index in list.top..len.min(list.top + self.rows.h) {
            let text = match entries.get(index) { Some(entry) => format!(" {}{}", entry.name, if entry.dir { "/" } else { "" }), None => format!(" {}   (as typed)", new.unwrap_or("")) };
            grid.text_padded(inner.x, self.rows.y + index - list.top, &text, inner.w, if index == list.selected { theme.selected } else { theme.dialog });
        }
        self.list = list;
        (column, inner.y)
    }
}
