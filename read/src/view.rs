//! read's screen (266-APP-0274) on mind::tui, on its own screen or in a wm window: a page of the text under its name, how
//! far it is, and over them, when they are asked for, the buttons, a question, a list or a note; and the texts read before.
//! A book's pictures are drawn in cells, and on a screen of its own in pixels over them (266-APP-0276).
use crate::buttons::{self, lines, place, Buttons, Press};
use crate::book::{Block, Book, Lines, Look, Place, Tone};
use crate::charset;
use crate::find::Hit;
use crate::keep::Kept;
use crate::hyphen::Hyphens;
use crate::layout::{cells, Kind, Laid, Shown};
use crate::pages::{self, Pager, BETWEEN};
use crate::pictures::Pictures;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, POINTER_LEFT};
use mind::input::Pointer;
use mind::keys::{Code, Key};
use mind::picture::Picture;
use mind::tui::widgets::{dialog, input_dialog, Buttons as Foot, Edit, InputLine, ListState};
use mind::tui::{Cell, Grid, Line, Rect, Style, Terminal, DARK};

/// What a key or a press on the screen asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Next, Previous, Scroll(isize), Home, End,
    /// Words to find, a part of the way to go to: asked for, and typed.
    Find, Percent, Typed,
    Again, Before,
    Mark, Marks, Contents, Charsets, Lines, Back, Shelf, Quit,
    /// The notes and links of the page; one of them; the place of the note shown.
    Links, Follow(usize), There,
    /// A row of the list shown is taken, or removed.
    Take(usize), Remove(usize),
    /// How far through the text to go, in thousandths.
    Go(usize),
}

const READING: Buttons<Act> = &[("/ find", Act::Find), ("N next found", Act::Again), ("P found before", Act::Before), ("G go to %", Act::Percent), ("B back", Act::Back), ("M mark here", Act::Mark), ("L marks", Act::Marks),
    ("C contents", Act::Contents), ("O notes", Act::Links), ("E encoding", Act::Charsets), ("W lines of the file", Act::Lines), ("S texts read", Act::Shelf), ("Q close", Act::Quit)];
const SHELF: Buttons<Act> = &[("Enter read", Act::Take(0)), ("D forget", Act::Remove(0)), ("Q close", Act::Quit)];
const MENU: &str = " Menu ";
/// The button under a note.
const THERE: &str = "Enter goes there";
/// The most cells a note's lines have.
const NOTE: usize = 60;
/// Cells of the bottom line's percentage.
const PERCENT: usize = 9;

/// What is shown over the page.
enum Over { Nothing, Menu, Asked(Act, InputLine), List(Act, Vec<String>, ListState), /** Its blocks, its lines, the first shown, and its place. */ Note(Vec<Block>, Option<Laid>, usize, Place), /** A picture alone, and its size. */ Look(usize, (usize, usize)) }

/// A link on the page shown: its row and cells, what it is followed by, and its words.
struct Linked { y: usize, cells: core::ops::Range<usize>, link: usize, words: String }

/// A picture on the screen: where the first of its lines there is, its cells, the lines of it there, and the dots it is
/// shrunk to fit in.
struct Drawn { x: usize, y: usize, cols: usize, rows: usize, lines: core::ops::Range<usize>, link: usize, most: (usize, usize) }

/// The text being read.
pub struct Reading { pub title: String, pub book: Box<dyn Book>, pub pager: Pager, pub kept: Kept, pub hit: Option<Hit> }

pub struct View { term: Terminal, over: Over, /** What became of the last thing asked, until the next. */ pub said: String, shelf: ListState, button: Press, links: Vec<Linked>, hyphens: Hyphens, pictures: Pictures, drawn: Vec<Drawn>, /** The pointer's cell. */ at: Option<(usize, usize)>, /** The buttons under a line that is asked for. */ foot: Foot }

impl View {
    pub fn open(info: &BootInfo) -> Option<Self> {
        let mut term = Terminal::open(info, "read")?;
        mind::input::pointer(true);
        term.show_pointer(true);
        Some(Self { term, over: Over::Nothing, said: String::new(), shelf: ListState::default(), button: Press::default(), links: Vec::new(), hyphens: Hyphens::new(), pictures: Pictures::default(), drawn: Vec::new(), at: None, foot: Foot::default() })
    }

    pub fn title(&mut self, title: &str) { self.term.set_title(title); }
    /// Another text is read: the pictures were the last one's.
    pub fn begin(&mut self) { self.pictures = Pictures::default(); }

    /// Asks for words or a number.
    pub fn ask(&mut self, what: Act, text: &str) {
        let mut line = InputLine::new();
        line.set(text);
        self.over = Over::Asked(what, line);
        wants_text(true);
    }
    pub fn list(&mut self, what: Act, rows: Vec<String>, selected: usize) { self.over = Over::List(what, rows, ListState { selected, top: 0 }); }
    pub fn note(&mut self, blocks: Vec<Block>, place: Place) { self.over = Over::Note(blocks, None, 0, place); }
    /// A picture alone on the screen.
    pub fn look(&mut self, link: usize, size: (usize, usize)) { self.over = Over::Look(link, size); }
    /// The place of the note shown, which is closed.
    pub fn noted(&mut self) -> Option<Place> { match core::mem::replace(&mut self.over, Over::Nothing) { Over::Note(.., place) => Some(place), _ => None } }
    /// The links on the page, each once, with their words.
    pub fn links(&self) -> Vec<(usize, String)> {
        let mut links: Vec<(usize, String)> = Vec::new();
        for one in &self.links { match links.last_mut().filter(|last| last.0 == one.link) { Some(last) => if !one.words.is_empty() { last.1.push(' '); last.1.push_str(&one.words); }, None => links.push((one.link, one.words.clone())) } }
        links
    }
    /// What was asked for and typed, or the list's kind; the page alone is shown again.
    pub fn done(&mut self) -> Option<(Act, String)> {
        wants_text(false);
        match core::mem::replace(&mut self.over, Over::Nothing) { Over::Asked(what, line) => Some((what, String::from(line.as_str()))), Over::List(what, ..) => Some((what, String::new())), _ => None }
    }

    /// What a key asks for while a text is read.
    pub fn key(&mut self, key: Key) -> Option<Act> {
        let room = self.list_room();
        match &mut self.over {
            Over::Asked(_, line) => return match line.key(key) { Edit::Submit => Some(Act::Typed), Edit::Cancel => { self.done(); None } _ => None },
            Over::List(what, rows, state) => {
                if state.key(key, rows.len(), room) { return None; }
                let selected = state.selected;
                return match key.code() {
                    Code::Enter if !rows.is_empty() => Some(Act::Take(selected)),
                    Code::Esc => { self.done(); None }
                    _ if *what == Act::Marks && !rows.is_empty() && (key.code() == Code::Delete || letter(key) == Some('D')) => Some(Act::Remove(selected)),
                    _ if letter(key) == Some('Q') => { self.done(); None }
                    _ => None,
                };
            }
            Over::Look(..) => { self.over = Over::Nothing; return None; }
            Over::Menu if key.code() == Code::Esc => { self.over = Over::Nothing; return None; }
            Over::Note(_, _, top, _) => match key.code() {
                Code::Enter => return Some(Act::There),
                Code::Down | Code::PageDown => { *top += if key.code() == Code::Down { 1 } else { room }; return None; }
                Code::Up | Code::PageUp => { *top = top.saturating_sub(if key.code() == Code::Up { 1 } else { room }); return None; }
                _ => { self.over = Over::Nothing; return None; }
            },
            _ => {}
        }
        let act = match key.code() {
            Code::PageDown | Code::Right => Act::Next,
            Code::PageUp | Code::Left => Act::Previous,
            Code::Down => Act::Scroll(1),
            Code::Up => Act::Scroll(-1),
            Code::Home => Act::Home,
            Code::End => Act::End,
            Code::Backspace => Act::Back,
            Code::Esc => Act::Quit,
            Code::F(7) => if key.shift() { Act::Again } else { Act::Find },
            Code::F(1) | Code::Tab | Code::Menu | Code::Enter => { self.over = if matches!(self.over, Over::Menu) { Over::Nothing } else { Over::Menu }; return None; }
            _ if key.char() == Some(' ') => Act::Next,
            _ if key.is_ctrl('f') => Act::Find,
            _ => { let letter = letter(key)?; READING.iter().find(|(text, _)| text.starts_with(letter))?.1 }
        };
        self.over = Over::Nothing;
        Some(act)
    }

    /// A pointer event while a text is read: the wheel moves by lines; a press left of the middle goes a page back, right
    /// of it one on, in the middle shows the buttons, and on the bar at the bottom goes there.
    pub fn pointer(&mut self, p: Pointer) -> Option<Act> {
        let press = self.button.down(p.buttons & POINTER_LEFT != 0);
        let (cols, rows, room) = (self.term.cols(), self.term.rows(), self.list_room());
        if p.wheel != 0 {
            return match &mut self.over {
                Over::List(_, rows, state) => { state.select(state.selected.saturating_add_signed(p.wheel as isize), rows.len(), room); None }
                Over::Note(_, _, top, _) => { *top = top.saturating_add_signed(p.wheel as isize); None }
                Over::Nothing => Some(Act::Scroll(p.wheel as isize * 3)),
                _ => None,
            };
        }
        if !press { return None; }
        let area = Rect::new(0, 0, cols, rows);
        match &mut self.over {
            Over::Menu => {
                let from = rows.saturating_sub(1 + lines(READING, cols));
                self.over = Over::Nothing;
                return if (from..rows.saturating_sub(1)).contains(&p.y) { buttons::at(READING, cols, p.x, p.y - from) } else { None };
            }
            Over::Asked(..) if self.foot.at(p.x, p.y).is_some() => return self.foot.answer(p.x, p.y).and_then(|key| self.key(key)),
            Over::Asked(..) => { if !area.centered(ASKED.0, ASKED.1).contains(p.x, p.y) { self.done(); } return None; }
            Over::List(_, rows, state) => {
                let inner = list_area(area, rows).inner();
                if !inner.contains(p.x, p.y) { self.done(); return None; }
                let row = state.top + p.y - inner.y;
                if row >= rows.len() { return None; }
                state.select(row, rows.len(), room);
                return Some(Act::Take(row));
            }
            Over::Note(_, laid, ..) => {
                let inner = note_area(area, laid.as_ref()).inner();
                if p.y + 1 == inner.y + inner.h && inner.contains(p.x, p.y) { return Some(Act::There); }
                self.over = Over::Nothing;
                return None;
            }
            Over::Look(..) => { self.over = Over::Nothing; return None; }
            Over::Nothing => {}
        }
        if let Some(one) = self.links.iter().find(|one| one.y == p.y && one.cells.contains(&p.x)) { return Some(Act::Follow(one.link)); }
        if p.y + 1 == rows {
            let bar = bar(cols);
            if p.x >= cols.saturating_sub(MENU.len()) { self.over = Over::Menu; return None; }
            return bar.contains(&p.x).then(|| Act::Go((p.x - bar.start) * 1000 / (bar.len() - 1).max(1)));
        }
        if p.x < cols / 3 { Some(Act::Previous) } else if p.x >= cols - cols / 3 { Some(Act::Next) } else { self.over = Over::Menu; None }
    }

    // The rows a list or a note over the page has.
    fn list_room(&self) -> usize {
        let area = Rect::new(0, 0, self.term.cols(), self.term.rows());
        match &self.over { Over::List(_, rows, _) => list_area(area, rows).inner().h, Over::Note(_, laid, ..) => note_area(area, laid.as_ref()).inner().h.saturating_sub(2).max(1), _ => 1 }
    }

    /// The page, and what is over it; pictures not read yet are read once the rest of the page is on the screen.
    pub fn draw(&mut self, reading: &mut Reading) {
        self.compose(reading);
        let missing: Vec<(usize, (usize, usize))> = self.drawn.iter().map(|one| (one.link, one.most)).filter(|&(link, most)| self.pictures.get(link, most).is_none()).collect();
        if !missing.is_empty() {
            self.term.present();
            let screen = self.dots(self.term.cols(), self.term.rows());
            for (link, most) in missing {
                let started = mind::time::monotonic_ns();
                let read = self.pictures.read(&*reading.book, link, most, screen.0 * screen.1);
                let ms = (mind::time::monotonic_ns() - started) / 1_000_000;
                match read {
                    Ok(picture) => mind::println!("[READ] A {} OF {}x{} PIXELS SHOWN AS {}x{}, READ IN {} MS", picture.kind, picture.stored.0, picture.stored.1, picture.width, picture.height, ms),
                    Err(why) => mind::println!("[READ] A PICTURE IS NOT SHOWN: {}", why.to_uppercase()),
                }
            }
            self.compose(reading);
        }
        self.present();
    }

    // The dots of so many cells: pixels on a screen; in a window two across and two down, and twice that for better means.
    fn dots(&self, cols: usize, rows: usize) -> (usize, usize) { let cell = self.term.cell().unwrap_or((4, 4)); (cols * cell.0, rows * cell.1) }

    // What was drawn in cells goes to the screen, and the pictures' pixels over their cells, where nothing covers them.
    fn present(&mut self) {
        self.at = mind::input::pointer_cell();
        if self.term.present() > 0 { self.paint(None); }
    }

    // The pictures' pixels in the cells they still have, or only in the cell `one`; the pointer's stays as it is.
    fn paint(&mut self, one: Option<(usize, usize)>) {
        let (Some((screen, x0, y0)), Some(cell)) = (self.term.screen(), self.term.cell()) else { return };
        let grid = self.term.grid();
        for drawn in &self.drawn {
            // A coarse one has no more dots than the cells show.
            let Some(Ok(picture)) = self.pictures.get(drawn.link, drawn.most).filter(|read| read.as_ref().is_ok_and(|picture| !picture.coarse)) else { continue };
            let left = ((drawn.cols * cell.0).saturating_sub(picture.width) / 2, (drawn.rows * cell.1).saturating_sub(picture.height) / 2);
            for row in drawn.lines.clone() {
                for column in 0..drawn.cols {
                    let at = (drawn.x + column, drawn.y + row - drawn.lines.start);
                    if self.at == Some(at) || one.is_some_and(|one| one != at) || grid.get(at.0, at.1) != shown(picture, column, row, drawn) { continue; }
                    for y in 0..cell.1 {
                        for x in 0..cell.0 {
                            let dot = (column * cell.0 + x).checked_sub(left.0).zip((row * cell.1 + y).checked_sub(left.1)).filter(|&(x, y)| x < picture.width && y < picture.height);
                            screen.pixel(x0 + at.0 * cell.0 + x, y0 + at.1 * cell.1 + y, dot.map_or(DARK.panel.bg, |(x, y)| picture.dots[y * picture.width + x]));
                        }
                    }
                }
            }
        }
    }

    // The page and what is over it, in cells.
    fn compose(&mut self, reading: &mut Reading) {
        let theme = DARK;
        let mut cursor = None;
        let (scale, cell) = (self.dots(1, 1), self.term.cell());
        let mut grid = self.term.grid();
        let (cols, rows) = (grid.cols, grid.rows);
        grid.clear(theme.panel);
        self.drawn.clear();
        if let Over::Look(link, size) = self.over {
            self.links.clear();
            let room = rows.saturating_sub(1).max(1);
            // As large as it is, or in a window as large as gives each of its pixels a dot.
            let (wide, high) = cells(size, cell.unwrap_or((2, 4)), cols, room);
            let one = Drawn { x: (cols - wide) / 2, y: (room - high) / 2, cols: wide, rows: high, lines: 0..high, link, most: (wide * scale.0, high * scale.1) };
            draw_picture(&mut grid, &self.pictures, &one);
            let read = self.pictures.get(link, one.most);
            let kind = read.and_then(|read| read.as_ref().ok()).map_or("picture", |picture| picture.kind);
            if rows > 1 { grid.text_max(1, rows - 1, &format!("{}, {} × {} pixels; any key closes it", kind, size.0, size.1), cols.saturating_sub(2), theme.accent); }
            self.drawn.push(one);
            self.term.set_cursor(None);
            return;
        }
        // The name above and the bar below have a line each, and on a high screen an empty one beside it.
        let beside = (rows >= 16) as usize;
        let (setting, margin) = pages::setting(cols, rows.saturating_sub(2 + 2 * beside), reading.book.lines() == Lines::AsIs);
        let book = &*reading.book;
        if reading.pager.setting() != setting { reading.pager.set(book, setting); }
        let page = reading.pager.page(book);
        self.links.clear();
        grid.fill(Rect::new(0, 0, cols, 1), ' ', theme.status);
        let how = if book.charset() == charset::Charset::Utf8 { "" } else { book.charset().name() };
        let title = grid.text_max(1, 0, &reading.title, cols.saturating_sub(2), theme.status);
        if title + how.len() + 4 < cols { grid.text_right(cols - 1, 0, how, theme.status); }
        for (nth, column) in page.columns.iter().enumerate() {
            let x = margin + nth * (setting.width + BETWEEN);
            for (y, &spot) in column.iter().enumerate().map(|(y, spot)| (1 + beside + y, spot)) {
                let Some(line) = reading.pager.line(book, spot) else { continue };
                if line.kind == Kind::Blank { continue; }
                if line.kind == Kind::Picture {
                    if line.from == 0 && x > 0 && reading.kept.marks.iter().any(|mark| mark.place == Place { chapter: spot.chapter, at: line.at }) { grid.put(x - 1, y, '●', theme.accent); }
                    let shown = &reading.pager.chapter(book, spot.chapter).blocks[line.block];
                    let (Some((wide, high)), Some(link)) = (shown.picture, shown.link(0)) else { continue };
                    let at = x + line.indent;
                    self.links.push(Linked { y, cells: at..at + wide, link, words: String::from(if line.from > 0 { "" } else if shown.worded() { "picture:" } else { "picture" }) });
                    match self.drawn.last_mut().filter(|last| last.link == link && last.x == at && last.lines.end == line.from) {
                        Some(last) => last.lines.end += 1,
                        None => self.drawn.push(Drawn { x: at, y, cols: wide, rows: high, lines: line.from..line.from + 1, link, most: (wide * scale.0, high * scale.1) }),
                    }
                    continue;
                }
                let next = Place { chapter: spot.chapter, at: line.at + (line.to - line.from) };
                if x > 0 && reading.kept.marks.iter().any(|mark| (Place { chapter: spot.chapter, at: line.at }..next).contains(&mark.place)) { grid.put(x - 1, y, '●', theme.accent); }
                let found = reading.hit.filter(|hit| hit.place.chapter == spot.chapter && hit.block == line.block);
                let mut at = x + line.indent;
                let laid = reading.pager.chapter(book, spot.chapter);
                let shown = &laid.blocks[line.block];
                let mut last = theme.panel;
                for (i, ch) in laid.shown(&line) {
                    last = if found.is_some_and(|hit| (hit.from..hit.to).contains(&i)) { theme.selected } else { style(shown, i) };
                    grid.put(at, y, ch, last);
                    if let Some(link) = shown.link(i) {
                        match self.links.last_mut().filter(|one| one.y == y && one.link == link && one.cells.end == at) {
                            Some(one) => { one.cells.end += 1; one.words.push(ch); }
                            None => self.links.push(Linked { y, cells: at..at + 1, link, words: String::from(ch) }),
                        }
                    }
                    at += 1;
                }
                if line.hyphen { grid.put(at, y, '-', last); }
            }
        }
        for one in &self.drawn { draw_picture(&mut grid, &self.pictures, one); }
        if rows > 1 {
            let far = reading.pager.thousandths(book);
            let y = rows - 1;
            grid.text(1, y, &percent(far), theme.accent);
            if self.said.is_empty() { let bar = bar(cols); grid.bar(bar.start, y, bar.len(), far as u64, 1000, theme.accent, Style::new(theme.dim.fg, theme.dialog.bg)); }
            else { grid.text_max(PERCENT, y, &self.said, cols.saturating_sub(PERCENT + MENU.len() + 1), theme.accent); }
            grid.text_right(cols, y, MENU, theme.menu);
        }
        match &mut self.over {
            Over::Nothing | Over::Note(..) | Over::Look(..) => {}
            Over::Menu => {
                let high = lines(READING, cols);
                let from = rows.saturating_sub(1 + high);
                grid.fill(Rect::new(0, from, cols, high), ' ', theme.dialog);
                for (x, line, text, _) in place(READING, cols) { button(&mut grid, x, from + line, text, theme.dialog); }
            }
            Over::Asked(what, line) => {
                let (title, prompt) = if *what == Act::Find { ("Find", "Words to find, in any case:") } else { ("Go to", "How far through the text, in %:") };
                let (at, foot) = input_dialog(&mut grid, title, prompt, line, ASKED.0, &theme);
                (cursor, self.foot) = (Some(at), foot);
            }
            Over::List(what, rows, state) => {
                let area = list_area(grid.area(), rows);
                let inner = dialog(&mut grid, match what { Act::Marks => "Marks: Enter goes, D removes", Act::Contents => "Contents", Act::Links => "Notes and links", _ => "Encoding" }, area.w, area.h, &theme);
                state.scroll(rows.len(), inner.h);
                for (y, (index, row)) in rows.iter().enumerate().skip(state.top).take(inner.h).enumerate() {
                    grid.text_padded(inner.x, inner.y + y, row, inner.w, if index == state.selected { theme.selected } else { theme.dialog });
                }
            }
        }
        if let Over::Note(blocks, laid, top, _) = &mut self.over {
            let all = Rect::new(0, 0, cols, rows);
            let width = note_width(all);
            if laid.as_ref().is_none_or(|laid| laid.width != width) { *laid = Some(Laid::new(blocks, 0, width, 0, &self.hyphens)); }
            let area = note_area(all, laid.as_ref());
            let inner = dialog(&mut grid, "Note", area.w, area.h, &theme);
            let room = inner.h.saturating_sub(2);
            if let Some(laid) = laid {
                *top = (*top).min(laid.lines.len().saturating_sub(room));
                for (y, line) in laid.lines.iter().skip(*top).take(room).enumerate() {
                    let mut at = inner.x + 1 + line.indent;
                    if line.kind == Kind::Blank { continue; }
                    let shown = &laid.blocks[line.block];
                    for (i, ch) in laid.shown(line) { grid.put(at, inner.y + y, ch, Style::new(style(shown, i).fg, theme.dialog.bg)); at += 1; }
                    if line.hyphen { grid.put(at, inner.y + y, '-', theme.dialog); }
                }
                if *top + room < laid.lines.len() { grid.text_right(inner.x + inner.w, inner.y + room, "more below", theme.dialog); }
            }
            if inner.h > 0 { button(&mut grid, inner.x + 1, inner.y + inner.h - 1, THERE, theme.dialog); }
        }
        self.term.set_cursor(cursor);
    }

    /// The texts read before, the last first.
    pub fn draw_shelf(&mut self, kept: &[Kept]) {
        let theme = DARK;
        self.drawn.clear();
        let mut grid = self.term.grid();
        let (cols, rows) = (grid.cols, grid.rows);
        grid.clear(theme.panel);
        let foot = rows.saturating_sub(lines(SHELF, cols));
        grid.frame_titled(Rect::new(0, 0, cols, foot), Line::Double, "read", theme.frame, theme.header);
        let width = cols.saturating_sub(4);
        if !self.said.is_empty() { grid.text_max(2, 1, &self.said, width, theme.accent); }
        else { grid.text_max(2, 1, if kept.is_empty() { "No text has been read yet" } else { "Texts read, the last first" }, width, theme.dim); }
        if kept.is_empty() { grid.text_max(2, 3, "Enter on a text in fm opens it here, as read FILE does", width, theme.panel); }
        let room = foot.saturating_sub(SHELF_TOP + 1);
        self.shelf.scroll(kept.len(), room);
        for (y, (index, one)) in kept.iter().enumerate().skip(self.shelf.top).take(room).enumerate() {
            let style = if index == self.shelf.selected { theme.selected } else { theme.panel };
            grid.fill(Rect::new(1, SHELF_TOP + y, cols.saturating_sub(2), 1), ' ', style);
            let far = percent(one.thousandths);
            grid.text_max(2, SHELF_TOP + y, if one.name.is_empty() { crate::title(&one.path) } else { &one.name }, width.saturating_sub(far.len() + 2), style);
            grid.text_right(cols.saturating_sub(2), SHELF_TOP + y, &far, style);
        }
        for (x, line, text, _) in place(SHELF, cols) { button(&mut grid, x, foot + line, text, theme.panel); }
        self.term.set_cursor(None);
        self.term.present();
    }

    fn shelf_room(&self) -> usize { self.term.rows().saturating_sub(lines(SHELF, self.term.cols()) + SHELF_TOP + 1) }

    /// What a key asks for on the shelf of `count` texts.
    pub fn shelf_key(&mut self, key: Key, count: usize) -> Option<Act> {
        let room = self.shelf_room();
        if self.shelf.key(key, count, room) { return None; }
        let selected = self.shelf.selected;
        match key.code() {
            Code::Esc => Some(Act::Quit),
            Code::Enter if count > 0 => Some(Act::Take(selected)),
            Code::Delete if count > 0 => Some(Act::Remove(selected)),
            _ => match letter(key)? { 'Q' => Some(Act::Quit), 'D' if count > 0 => Some(Act::Remove(selected)), _ => None },
        }
    }
    pub fn shelf_pointer(&mut self, p: Pointer, count: usize) -> Option<Act> {
        let (press, room, cols) = (self.button.down(p.buttons & POINTER_LEFT != 0), self.shelf_room(), self.term.cols());
        if p.wheel != 0 { self.shelf.select(self.shelf.selected.saturating_add_signed(p.wheel as isize * 3), count, room); }
        if !press { return None; }
        let foot = self.term.rows().saturating_sub(lines(SHELF, cols));
        if p.y >= foot {
            return match buttons::at(SHELF, cols, p.x, p.y - foot)? { Act::Take(_) if count > 0 => Some(Act::Take(self.shelf.selected)), Act::Remove(_) if count > 0 => Some(Act::Remove(self.shelf.selected)), Act::Quit => Some(Act::Quit), _ => None };
        }
        let row = p.y.checked_sub(SHELF_TOP).filter(|&y| y < room)? + self.shelf.top;
        if row >= count { return None; }
        self.shelf.select(row, count, room);
        Some(Act::Take(row))
    }

    /// The pointer drawn where it is now (a window's manager draws its own).
    pub fn settle(&mut self) {
        if mind::windowed::active() { return; }
        let was = core::mem::replace(&mut self.at, mind::input::pointer_cell());
        // The cell it left has a picture's pixels again.
        if self.term.present() > 0 && was.is_some() { self.paint(was); }
    }
}

// A picture's cell as the screen of cells has it.
fn shown(picture: &Picture, column: usize, row: usize, drawn: &Drawn) -> Cell { let (ch, fg, bg) = picture.cell(column, row, drawn.cols, drawn.rows); Cell { ch, style: Style::new(fg, bg) } }

// A picture's lines in cells; what it is not shown for, or nothing until it is read.
fn draw_picture(grid: &mut Grid, pictures: &Pictures, drawn: &Drawn) {
    match pictures.get(drawn.link, drawn.most) {
        Some(Ok(picture)) => for row in drawn.lines.clone() { for column in 0..drawn.cols { let cell = shown(picture, column, row, drawn); grid.put(drawn.x + column, drawn.y + row - drawn.lines.start, cell.ch, cell.style); } },
        Some(Err(why)) => { grid.text_max(drawn.x, drawn.y, &format!("[picture: {}]", why), grid.cols.saturating_sub(drawn.x), DARK.dim); }
        None => {}
    }
}

/// The first row of the texts read.
const SHELF_TOP: usize = 3;
/// The size of a question.
const ASKED: (usize, usize) = (46, 5);

// In a window: its manager may show an on-screen keyboard.
fn wants_text(on: bool) { if let Some(surface) = mind::windowed::surface() { surface.set_wants_text(on); } }

// The letter of a button, in either layout.
fn letter(key: Key) -> Option<char> { key.latin().map(|ch| ch.to_ascii_uppercase()) }

fn percent(thousandths: usize) -> String { format!("{}.{} %", thousandths / 10, thousandths % 10) }

// The cells of the bottom line's bar.
fn bar(cols: usize) -> core::ops::Range<usize> { let end = cols.saturating_sub(MENU.len() + 1); PERCENT.min(end)..end }

fn list_area(area: Rect, rows: &[String]) -> Rect {
    let width = rows.iter().map(|row| row.chars().count()).max().unwrap_or(0).max(30);
    area.centered((width + 2).min(area.w), (rows.len().max(1) + 2).min(area.h.saturating_sub(2).max(3)))
}

// The cells of a note's lines, and its box: under them an empty line and the button.
fn note_width(area: Rect) -> usize { area.w.saturating_sub(6).clamp(1, NOTE) }
fn note_area(area: Rect, laid: Option<&Laid>) -> Rect { area.centered((note_width(area) + 4).min(area.w), (laid.map_or(1, |laid| laid.lines.len()) + 4).min(area.h.saturating_sub(2).max(5))) }

/// The colour of what is printed slanted, of a title, and of what is typed: a screen of cells has no other letters.
const SLANTED: Style = Style::new(0xE8D5A8, DARK.panel.bg);
const TYPED: Style = Style::new(0x9CCFD8, DARK.panel.bg);

// How a character is shown: by what its block is and by the innermost of its tones, but a link always as one.
fn style(shown: &Shown, i: usize) -> Style {
    let titled = matches!(shown.look, Look::Title | Look::Subtitle);
    let mut style = match shown.look { _ if titled => DARK.header, Look::Author => SLANTED, Look::Picture => DARK.dim, _ => DARK.panel };
    for tone in shown.tones(i) {
        match tone {
            Tone::Link(_) => return DARK.accent,
            Tone::Struck => style = DARK.dim,
            _ if titled => {}
            Tone::Strong => style = DARK.directory,
            Tone::Emphasis => style = SLANTED,
            Tone::Code => style = TYPED,
        }
    }
    style
}

fn button(grid: &mut Grid, x: usize, y: usize, text: &str, style: Style) {
    let key = text.split(' ').next().unwrap_or("").chars().count();
    grid.text(x, y, text, style);
    grid.restyle(Rect::new(x, y, key, 1), Style::new(DARK.header.fg, style.bg));
}
