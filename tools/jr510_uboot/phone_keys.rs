//! POCO touch keyboard bench (100005-MOB-0071). A panel is part of the desk and never takes focus.
use super::{
    abi::*,
    desk::{Mode, Wm},
    input::{KeyEvent, Pointer},
    tui::{Grid, Rect, Style},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Empty,
    Window(u32, u64),
    Run,
    Menu,
    Launcher,
    More,
    Settings(usize, usize, usize),
    Other,
}

impl Target {
    pub fn of(w: &Wm) -> Self {
        match &w.mode {
            Mode::Normal => w.desk.focused().map_or(Self::Empty, |win| Self::Window(win.id, win.owner)),
            Mode::Run(_) => Self::Run,
            Mode::Menu(_) => Self::Menu,
            Mode::Launcher(_) => Self::Launcher,
            Mode::More { .. } => Self::More,
            Mode::Settings(s) => Self::Settings(s.page, s.row, s.clock_row),
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Char(char),
    Shift,
    Change,
    Symbols,
    Space,
    Back,
    Left,
    Up,
    Down,
    Right,
    Enter,
    Esc,
    Tab,
    Show,
    Hide,
    Move,
}

impl Key {
    fn label(self) -> &'static str {
        match self {
            Self::Shift => "⇑",
            Self::Change => "RU",
            Self::Symbols => "123",
            Self::Space => "Space",
            Self::Back => "BS",
            Self::Left => "←",
            Self::Up => "↑",
            Self::Down => "↓",
            Self::Right => "→",
            Self::Enter => "Enter",
            Self::Esc => "Esc",
            Self::Tab => "Tab",
            Self::Show => "KBD",
            Self::Hide => "Hide",
            Self::Move => "Move",
            Self::Char(_) => "",
        }
    }

    fn event(self) -> Option<KeyEvent> {
        let (key, ch) = match self {
            Self::Char(c) => (KEY_CHAR, Some(c)),
            Self::Space => (KEY_CHAR, Some(' ')),
            Self::Back => (KEY_BACKSPACE, Some('\x08')),
            Self::Enter => (KEY_ENTER, Some('\n')),
            Self::Tab => (KEY_TAB, Some('\t')),
            Self::Esc => (KEY_ESC, Some('\x1b')),
            Self::Left => (KEY_LEFT, None),
            Self::Up => (KEY_UP, None),
            Self::Down => (KEY_DOWN, None),
            Self::Right => (KEY_RIGHT, None),
            _ => return None,
        };
        Some(KeyEvent { byte: 0, key, ch, pressed: true, mods: 0 })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Tap {
    Pass,
    Eat,
    Type(KeyEvent),
    Show,
    Hide,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Layout {
    button: Rect,
    top: Rect,
    bottom: Rect,
}

impl Layout {
    pub fn new(cols: usize, rows: usize, cell: (usize, usize), edges: [u16; 5]) -> Self {
        let [t, r, b, l, radius] = edges.map(usize::from);
        let (cw, ch) = cell;
        let left = l.max(radius / 2).div_ceil(cw);
        let right = cols.saturating_sub(r.max(radius / 2).div_ceil(cw));
        let first = t.max(radius / 2).div_ceil(ch).max(1);
        let last = rows.saturating_sub(b.max(radius / 2).div_ceil(ch).max(1));
        let width = right.saturating_sub(left);
        let row = 78usize.div_ceil(ch).min(last.saturating_sub(first) / 10);
        if width < 36 || row < 1 || last < 80usize.div_ceil(ch) {
            return Self::default();
        }
        let height = row * 5;
        let w = 112usize.div_ceil(cw).max(6);
        let h = 80usize.div_ceil(ch);
        let button = Rect::new(right - w, last - h, w, h);
        Self {
            button,
            top: Rect::new(left, first, width, height),
            bottom: Rect::new(left, last - height, width, height),
        }
    }
}

#[derive(Default)]
pub struct Keyboard {
    layout: Layout,
    pub open: bool,
    russian: bool,
    symbols: bool,
    shift: bool,
    above: bool,
    captured: bool,
    pressed: Option<(Key, Target)>,
    previous: u8,
}

impl Keyboard {
    pub fn dismiss(&mut self) {
        self.open = false;
        self.shift = false;
        self.pressed = None;
    }

    pub fn resize(&mut self, layout: Layout) {
        if self.layout != layout {
            self.pressed = None;
            self.layout = layout;
        }
    }

    fn area(&self) -> Rect {
        if !self.open {
            self.layout.button
        } else if self.above {
            self.layout.top
        } else {
            self.layout.bottom
        }
    }

    // One layout for hit testing and painting. Distribute remainders across the row.
    fn keys(&self, mut visit: impl FnMut(Key, Rect)) {
        use Key::*;
        let rect = self.area();
        if rect.w == 0 {
            return;
        }
        if !self.open {
            visit(Show, rect);
            return;
        }
        let rows = if self.symbols && self.shift {
            ["[]{}<>/\\|~", "^%&*+_-=`'", ".,?!:;@#$№"]
        } else if self.symbols {
            ["1234567890", "@#$%&*()-+", ".,?!:;/_=\""]
        } else if self.russian {
            ["йцукенгшщзхъ", "фывапролджэ", "ячсмитьбюё"]
        } else {
            ["qwertyuiop", "asdfghjkl", "zxcvbnm,."]
        };
        let h = rect.h / 5;
        let slot = |row, i, n| {
            let x = rect.w * i / n;
            Rect::new(rect.x + x, rect.y + row * h, rect.w * (i + 1) / n - x, h)
        };
        for (r, chars) in rows.iter().enumerate() {
            let n = chars.chars().count();
            for (i, c) in chars.chars().enumerate() {
                let c = if self.shift { c.to_uppercase().next().unwrap_or(c) } else { c };
                visit(Char(c), slot(r, i, n));
            }
        }
        let controls = [Shift, Change, Symbols, Left, Up, Down, Right, Back];
        for (i, key) in controls.into_iter().enumerate() {
            visit(key, slot(3, i, controls.len()));
        }
        for (i, key) in [Esc, Tab, Space, Enter, Move, Hide].into_iter().enumerate() {
            visit(key, slot(4, i, 6));
        }
    }

    fn hit(&self, x: usize, y: usize) -> Option<Key> {
        let mut hit = None;
        if self.area().contains(x, y) {
            self.keys(|key, rect| {
                if rect.contains(x, y) {
                    hit = Some(key)
                }
            });
        }
        hit
    }

    pub fn touch(&mut self, p: Pointer, target: Target) -> Tap {
        let previous = self.previous;
        self.previous = p.buttons;
        if !self.captured {
            if previous != 0 || p.buttons != POINTER_LEFT || target == Target::Other {
                return Tap::Pass;
            }
            let Some(key) = self.hit(p.x, p.y) else { return Tap::Pass };
            self.captured = true;
            self.pressed = Some((key, target));
            return Tap::Eat;
        }
        if self
            .pressed
            .is_some_and(|(k, t)| t != target || self.hit(p.x, p.y) != Some(k) || p.buttons & !POINTER_LEFT != 0)
        {
            self.pressed = None;
        }
        if p.buttons != 0 {
            return Tap::Eat;
        }
        self.captured = false;
        let Some((key, _)) = self.pressed.take() else { return Tap::Eat };
        match key {
            Key::Show => {
                self.open = true;
                return Tap::Show;
            }
            Key::Hide => {
                self.dismiss();
                return Tap::Hide;
            }
            Key::Change => {
                self.russian = !self.russian;
                self.symbols = false;
                self.shift = false;
            }
            Key::Symbols => {
                self.symbols = !self.symbols;
                self.shift = false;
            }
            Key::Shift => self.shift = !self.shift,
            Key::Move => self.above = !self.above,
            _ => {
                if let Some(event) = key.event() {
                    if matches!(key, Key::Char(_)) {
                        self.shift = false;
                    }
                    return Tap::Type(event);
                }
            }
        }
        Tap::Eat
    }

    pub fn draw(&mut self, grid: &mut Grid, owner: &mut [u16], cursor: Option<(usize, usize)>, target: Target) {
        if target == Target::Other || owner.len() < grid.cols * grid.rows {
            self.pressed = None;
            return;
        }
        if self.open && !self.captured && cursor.is_some_and(|(x, y)| self.area().contains(x, y)) {
            self.above = !self.above;
        }
        let panel = self.area();
        if panel.w == 0 {
            return;
        }
        for y in panel.y..panel.bottom() {
            owner[y * grid.cols + panel.x..y * grid.cols + panel.right()].fill(0);
        }
        grid.fill(panel, ' ', Style::new(0xc9dbe8, 0x091520));
        self.keys(|key, rect| {
            let active = self.pressed.is_some_and(|(k, _)| k == key) || (self.shift && key == Key::Shift);
            let style = if active {
                Style::new(0x071723, 0x92e4e0)
            } else if matches!(key, Key::Show | Key::Hide | Key::Enter) {
                Style::new(0xffffff, 0x046967)
            } else if matches!(key, Key::Char(_)) {
                Style::new(0xf4f8ff, 0x273d52)
            } else {
                Style::new(0xcde4ee, 0x152c40)
            };
            let face =
                Rect::new(rect.x, rect.y, rect.w - usize::from(rect.w > 3), rect.h - usize::from(rect.h > 2));
            grid.fill(face, ' ', style);
            let y = face.y + face.h / 2;
            if let Key::Char(c) = key {
                grid.put(face.x + face.w / 2, y, c, style);
            } else {
                let label = match key {
                    Key::Change if self.russian => "EN",
                    Key::Symbols if self.symbols => "ABC",
                    Key::Shift if self.symbols => "#+",
                    Key::Move if self.above => "Base",
                    Key::Move => "Top",
                    _ => key.label(),
                };
                grid.text_max(face.x + face.w.saturating_sub(label.chars().count()) / 2, y, label, face.w, style);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        desk::{Action, Content, Mode, Win},
        keys,
        tui::Cell,
    };
    use super::*;

    fn at(k: &Keyboard, key: Key) -> (usize, usize) {
        let mut hit = None;
        k.keys(|found, r| {
            if found == key {
                hit = Some((r.x + r.w / 2, r.y + r.h / 2));
            }
        });
        hit.unwrap_or_else(|| panic!("key missing: {key:?}"))
    }

    fn point((x, y): (usize, usize), buttons: u8) -> Pointer {
        Pointer { x, y, buttons, dx: 0, dy: 0, across: 0, wheel: 0 }
    }

    fn tap(k: &mut Keyboard, key: Key, t: Target) -> Tap {
        let xy = at(k, key);
        assert_eq!(k.touch(point(xy, POINTER_LEFT), t), Tap::Eat);
        k.touch(point(xy, 0), t)
    }

    #[test]
    fn keyboard_taps_cover_the_safe_area_in_all_turns_and_scales() {
        for turn in 0..4 {
            let mut edges = [80, 0, 0, 0, 40];
            edges[..4].rotate_left(turn);
            for (cw, ch) in [(8, 16), (12, 24), (16, 32)] {
                let (w, h) = if turn % 2 == 0 { (720, 1650) } else { (1650, 720) };
                let (cols, rows) = (w / cw, h / ch);
                let mut k = Keyboard::default();
                k.resize(Layout::new(cols, rows, (cw, ch), edges));
                let mut cells = vec![Cell::BLANK; cols * rows];
                let mut g = Grid::new(&mut cells, cols, rows);
                let mut owner = vec![7; cols * rows];
                for key in [Key::Show, Key::Change, Key::Symbols, Key::Shift, Key::Move, Key::Hide] {
                    k.draw(&mut g, &mut owner, None, Target::Run);
                    let a = k.area();
                    assert!(a.x * cw >= usize::from(edges[3]) && (cols - a.right()) * cw >= usize::from(edges[1]));
                    assert!(a.y * ch >= usize::from(edges[0]) && (rows - a.bottom()) * ch >= usize::from(edges[2]));
                    k.keys(|c, r| {
                        assert!(r.w >= 3 && r.h >= 2);
                        for (x, y) in [(r.x, r.y), (r.right() - 1, r.bottom() - 1)] {
                            assert_eq!(k.hit(x, y), Some(c));
                            assert_eq!(owner[y * cols + x], 0);
                        }
                    });
                    if k.open {
                        for (dir, label, code) in [
                            (Key::Left, '←', KEY_LEFT),
                            (Key::Up, '↑', KEY_UP),
                            (Key::Down, '↓', KEY_DOWN),
                            (Key::Right, '→', KEY_RIGHT),
                        ] {
                            let (x, y) = at(&k, dir);
                            assert_eq!(k.hit(x, y), Some(dir));
                            let mut found = false;
                            k.keys(|c, r| {
                                if c == dir {
                                    found = (r.x..r.right()).any(|x| (r.y..r.bottom()).any(|y| g.get(x, y).ch == label));
                                }
                            });
                            assert!(found, "missing {label}");
                            let Tap::Type(event) = tap(&mut k, dir, Target::Run) else { panic!() };
                            assert_eq!(event.to_word(), keys::event(code, 0, 0));
                        }
                    }
                    assert_ne!(tap(&mut k, key, Target::Run), Tap::Pass);
                }
                assert!(!k.open);
            }
        }
    }

    fn type_key(k: &mut Keyboard, w: &mut Wm, key: Key) -> Action {
        let Tap::Type(e) = tap(k, key, Target::of(w)) else { panic!("no event for {key:?}") };
        let press = keys::Key::from_event(e.to_word()).unwrap();
        if key != Key::Enter {
            assert_eq!(press.char(), None);
        }
        w.key(press)
    }

    #[test]
    fn four_keys_navigate_the_top_menu_and_launcher_without_clicking_through() {
        use crate::menu::Item;
        use Key::*;
        for (cols, rows, cell, edges) in [
            (90, 103, (8, 16), [80, 0, 0, 0, 40]),
            (103, 22, (16, 32), [0, 0, 0, 80, 40]),
        ] {
            let mut w = Wm::new(cols, rows);
            w.programs = vec![
                Item::submenu("Files", vec![Item::program("Edit", "edit"), Item::program("View", "view")]),
                Item::program("Other", "other"),
            ];
            let mut k = Keyboard::default();
            k.resize(Layout::new(cols, rows, cell, edges));
            w.pointer(1, 0, 1, 0);
            w.pointer(1, 0, 0, 0);
            assert_eq!(Target::of(&w), Target::Menu);
            assert_eq!(tap(&mut k, Show, Target::of(&w)), Tap::Show);
            for (key, path) in [
                (Down, "Files"), (Right, "Files>Edit"), (Down, "Files>View"),
                (Up, "Files>Edit"), (Left, "Files"), (Right, "Files>Edit"),
            ] {
                assert_eq!(type_key(&mut k, &mut w, key), Action::Redraw);
                let Mode::Menu(m) = &w.mode else { panic!("menu closed") };
                assert_eq!(m.path(&w.programs), path);
            }
            assert_eq!(tap(&mut k, Hide, Target::of(&w)), Tap::Hide);
            assert_eq!(tap(&mut k, Show, Target::of(&w)), Tap::Show);
            assert_eq!(type_key(&mut k, &mut w, Enter), Action::Run("edit".into()));
            w.open_launcher();
            assert_eq!(Target::of(&w), Target::Launcher);
            for key in [Down, Right, Down, Left, Right, Up] {
                assert_eq!(type_key(&mut k, &mut w, key), Action::Redraw);
            }
            assert_eq!(type_key(&mut k, &mut w, Enter), Action::Run("view".into()));
        }
    }

    #[test]
    fn hide_and_reopen_keep_the_run_draft_caret_and_layout() {
        let mut k = Keyboard::default();
        let mut w = Wm::new(90, 103);
        k.resize(Layout::new(90, 103, (8, 16), [80, 0, 0, 0, 40]));
        assert_eq!(tap(&mut k, Key::Show, Target::of(&w)), Tap::Show);
        w.key(keys::Key(keys::event(KEY_CHAR, 'r' as u32, MOD_ALT)));
        use Key::*;
        for key in [
            Shift,
            Char('M'),
            Char('x'),
            Back,
            Char('i'),
            Space,
            Change,
            Shift,
            Char('Я'),
            Char('ё'),
            Left,
            Hide,
            Show,
            Char('ж'),
            Right,
            Symbols,
            Char('4'),
            Char('0'),
            Char('!'),
        ] {
            if let Tap::Type(e) = tap(&mut k, key, Target::of(&w)) {
                w.key(keys::Key::from_event(e.to_word()).unwrap());
            }
        }
        let Mode::Run(line) = &w.mode else { panic!("submitted by a toggle") };
        assert_eq!(line.as_str(), "Mi Яжё40!");
        let Tap::Type(e) = tap(&mut k, Enter, Target::Run) else { panic!() };
        assert!(matches!(w.key(keys::Key(e.to_word())),Action::Run(s) if s == "Mi Яжё40!"));
    }

    #[test]
    fn release_cannot_type_into_a_replacement_window_or_after_a_turn_or_drag() {
        let mut k = Keyboard::default();
        k.resize(Layout::new(90, 103, (8, 16), [80, 0, 0, 0, 40]));
        let mut w = Wm::new(90, 103);
        w.desk.add(Win::new(1, 44, Content::Text, (60, 12), "edit"));
        let t = Target::of(&w);
        assert_eq!(tap(&mut k, Key::Show, t), Tap::Show);
        let a = at(&k, Key::Char('a'));
        assert_eq!(k.touch(point(a, 1), t), Tap::Eat);
        w.desk.add(Win::new(2, 55, Content::Text, (60, 12), "new"));
        assert_eq!(k.touch(point(a, 0), Target::of(&w)), Tap::Eat);
        assert_eq!(k.touch(point(a, 1), t), Tap::Eat);
        assert_eq!(k.touch(point((0, 0), 1), t), Tap::Eat);
        assert_eq!(k.touch(point(a, 0), t), Tap::Eat);
        assert_eq!(k.touch(point(a, 1), t), Tap::Eat);
        k.resize(Layout::new(206, 45, (8, 16), [0, 0, 0, 80, 40]));
        assert_eq!(k.touch(point(a, 0), t), Tap::Eat);
        assert!(k.open);
        let mut cells = vec![Cell::BLANK; 206 * 45];
        let mut owner = vec![1; 206 * 45];
        let caret = at(&k, Key::Enter);
        k.draw(&mut Grid::new(&mut cells, 206, 45), &mut owner, Some(caret), t);
        assert!(!k.area().contains(caret.0, caret.1));
        let Tap::Type(e) = tap(&mut k, Key::Char('a'), Target::of(&w)) else { panic!() };
        assert!(matches!(w.key(keys::Key(e.to_word())), Action::Forward));
        assert_eq!(w.desk.focus(), Some(2));
        assert_eq!(k.touch(point((0, 0), 1), t), Tap::Pass);
        assert_eq!(k.touch(point(at(&k, Key::Enter), 0), t), Tap::Pass);
    }
}
