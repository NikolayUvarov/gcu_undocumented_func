//! read's screen (266-APP-0274), on its own or in a wm window: a page of the text under its name, how far it is, and over
//! them, when they are asked for, the buttons, a question, a list or a note; and the texts read before. The page is set in
//! fonts (266-APP-0325) or in the screen's cells; pictures are drawn in their own pixels in both (266-APP-0276). The pages of
//! a PDF file are drawn as it has them (266-APP-0331).
use crate::buttons::{self, lines, place, Buttons, Press};
use crate::book::{Block, Book, Lines, Look, Place, Tone};
use crate::canvas::Canvas;
use crate::charset;
use crate::find::Hit;
use crate::fonts::{mixed, Dots, Fonts, Way};
use crate::keep::Kept;
use crate::leafing::Flows;
use crate::hyphen::Hyphens;
use crate::layout::{Kind, Laid, Shown};
use crate::looks::Looks;
use crate::page::{self, Area, Colours, Drawn, Linked, Painted};
use crate::pages::{self, Pager, Setting, BETWEEN};
use crate::inputs::Inputs;
use crate::pictures::Pictures;
use crate::sheets::{Piece, Sheets};
use crate::typeset::{self, Measures};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, POINTER_LEFT};
use mind::input::{KeyOrPointer, Pointer};
use mind::keys::{Code, Key};
use mind::tui::widgets::{dialog, input_dialog, Buttons as Foot, Edit, InputLine, ListState};
use mind::tui::{Grid, Line, Rect, Style, Theme, DARK};

/// What a key or a press on the screen asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Next, Previous, Scroll(isize), Home, End,
    /// Words to find, a part of the way to go to, what a file is locked with: asked for, and typed.
    Find, Percent, Password, Typed,
    Again, Before,
    Mark, Marks, Contents, Charsets, Lines, Back, Shelf, Quit,
    /// In fonts or in cells; the letters' size; the paper.
    Cells, Larger, Smaller, Paper,
    /// The book's own fonts, or ours alone.
    Fonts,
    /// The pages of a PDF file: as wide as the screen or whole, turned, moved to a side by a part of the screen, moved by dots.
    Whole, Turn, Side(isize), Pan(i32, i32),
    /// As `Go`, while the bar is held.
    Slide(usize),
    /// The notes and links of the page; one of them; the place of the note shown.
    Links, Follow(usize), There,
    /// A row of the list shown is taken, or removed.
    Take(usize), Remove(usize),
    /// How far through the text to go, in thousandths.
    Go(usize),
}

const READING: Buttons<Act> = &[("/ find", Act::Find), ("N next found", Act::Again), ("P found before", Act::Before), ("G go to %", Act::Percent), ("B back", Act::Back), ("M mark here", Act::Mark), ("L marks", Act::Marks),
    ("C contents", Act::Contents), ("O notes", Act::Links), ("E encoding", Act::Charsets), ("W lines of the file", Act::Lines), ("V fonts or cells", Act::Cells), ("F the book's fonts", Act::Fonts), ("+ larger", Act::Larger), ("- smaller", Act::Smaller), ("T paper", Act::Paper), ("S texts read", Act::Shelf), ("Q close", Act::Quit)];
const TEXTS: Buttons<Act> = &[("/ find", Act::Find), ("N next found", Act::Again), ("P found before", Act::Before), ("G go to page", Act::Percent), ("B back", Act::Back), ("M mark here", Act::Mark), ("L marks", Act::Marks),
    ("C contents", Act::Contents), ("O links", Act::Links), ("V the pages", Act::Cells), ("+ larger", Act::Larger), ("- smaller", Act::Smaller), ("T paper", Act::Paper), ("S texts read", Act::Shelf), ("Q close", Act::Quit)];
const SHEETS: Buttons<Act> = &[("/ find", Act::Find), ("N next found", Act::Again), ("P found before", Act::Before), ("G go to page", Act::Percent), ("B back", Act::Back), ("M mark here", Act::Mark), ("L marks", Act::Marks), ("C contents", Act::Contents), ("O links", Act::Links), ("+ larger", Act::Larger), ("- smaller", Act::Smaller),
    ("W width or whole", Act::Whole), ("R turn", Act::Turn), ("V text alone", Act::Cells), ("T paper", Act::Paper), ("S texts read", Act::Shelf), ("Q close", Act::Quit)];
const SHELF: Buttons<Act> = &[("Enter read", Act::Take(0)), ("D forget", Act::Remove(0)), ("Q close", Act::Quit)];
const MENU: &str = " Menu ";
/// The button under a note.
const THERE: &str = "Enter goes there";
/// The most cells a note's lines have.
const NOTE: usize = 60;
/// Cells of the bottom line's percentage.
const PERCENT: usize = 9;
/// Dots a press may move by and be one still.
const STILL: usize = 6;
/// A page that takes longer to draw is waited for with what there is on the screen.
const SOON_MS: u64 = 150;

/// What is shown over the page.
enum Over { Nothing, Menu, Asked(Act, InputLine), List(Act, Vec<String>, ListState), /** Its blocks, its lines, the first shown, and its place. */ Note(Vec<Block>, Option<Laid>, usize, Place), /** A picture alone, and its size. */ Look(usize, (usize, usize)) }

/// The pixels of a cell.
const CELL: (usize, usize) = (8, 16);

/// The text being read.
pub struct Reading { pub title: String, pub book: Box<dyn Book>, pub pager: Pager, pub kept: Kept, pub hit: Option<Hit>, /** What was looked for last. */ pub words: String, /** The PDF file it is the text of. */ pub flows: Option<Box<Flows>> }

/// The PDF file being read.
pub struct Leaves { pub title: String, pub sheets: Sheets, pub kept: Kept, /** What was said not to be shown of it. */ pub missing: Vec<&'static str>, /** What was looked for last, and the place of what was found. */ pub words: String, pub hit: Option<Place> }

/// What the pointer holds: where it was pressed and was last, whether that was on the bar, and whether it moved.
struct Grab { from: (usize, usize), last: (usize, usize), bar: bool, moved: bool }

pub struct View {
    canvas: Canvas, over: Over, /** What became of the last thing asked, until the next. */ pub said: String, pub looks: Looks, shelf: ListState, button: Press,
    /// The links, the pictures and the bar of the page shown, and the row its foot begins at.
    shown: Painted, below: usize,
    hyphens: Hyphens, pictures: Pictures, /** The answers under a question. */ foot: Foot,
    /// A note's box, its button and how many lines there is room for.
    note: (Area, Area, usize),
    /// How the last page was set, as it was told.
    told: Option<Setting>,
    /// Pages of a PDF file are shown; what the pointer holds there; the fonts of their foot.
    leaves: bool, grab: Option<Grab>, /** What is read is the text of a PDF file. */ pub flows: bool, fonts: Option<Fonts>,
}

impl View {
    pub fn open(info: &'static BootInfo, looks: Looks) -> Option<Self> {
        let canvas = Canvas::open(info, ((info.width * 5 / 8).clamp(320, 1200), (info.height * 3 / 4).clamp(240, 1000)), "read")?;
        let pictures = Pictures::new(under(&looks));
        Some(Self { canvas, over: Over::Nothing, said: String::new(), looks, shelf: ListState::default(), button: Press::default(), shown: Painted::default(), below: 0, hyphens: Hyphens::new(), pictures, foot: Foot::default(), note: Default::default(), told: None, leaves: false, flows: false, grab: None, fonts: None })
    }

    pub fn title(&mut self, title: &str) { self.canvas.title(title); }
    /// Another text is read, or on other paper: the pictures are read again.
    pub fn begin(&mut self) { (self.pictures, self.leaves) = (Pictures::new(under(&self.looks)), false); }
    /// The pages of a PDF file are read.
    pub fn leaf(&mut self) { (self.leaves, self.grab, self.over) = (true, None, Over::Nothing); }
    fn buttons(&self) -> Buttons<Act> { if self.leaves { SHEETS } else if self.flows { TEXTS } else { READING } }
    fn grid(&self) -> Rect { Rect::new(0, 0, self.canvas.width / CELL.0, self.canvas.height / CELL.1) }

    /// Says something at the foot while what was asked for is not done yet.
    pub fn tell(&mut self, said: &str) {
        let theme = self.theme();
        self.canvas.dialog(|grid| {
            let y = grid.rows.saturating_sub(1);
            grid.fill(Rect::new(0, y, grid.cols, 1), ' ', theme.dialog);
            grid.text_max(1, y, said, grid.cols.saturating_sub(2), theme.dialog);
        });
        self.canvas.show_all();
        self.canvas.point();
    }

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
        for one in &self.shown.links { match links.last_mut().filter(|last| last.0 == one.link) { Some(last) => if !one.words.is_empty() { last.1.push(' '); last.1.push_str(&one.words); }, None => links.push((one.link, one.words.clone())) } }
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
            Code::Right if self.leaves => Act::Side(1),
            Code::Left if self.leaves => Act::Side(-1),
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
            _ if matches!(key.char(), Some('+' | '=')) => Act::Larger,
            _ if matches!(key.char(), Some('-' | '_')) => Act::Smaller,
            _ if key.is_ctrl('f') => Act::Find,
            _ => { let letter = letter(key)?; self.buttons().iter().find(|(text, _)| text.starts_with(letter))?.1 }
        };
        self.over = Over::Nothing;
        Some(act)
    }

    /// A pointer event while a text is read: the wheel moves by lines; a press left of the middle goes a page back, right
    /// of it one on, in the middle shows the buttons, and on the bar at the bottom goes there.
    pub fn pointer(&mut self, p: Pointer) -> Option<Act> {
        let (down, buttons) = (p.buttons & POINTER_LEFT != 0, self.buttons());
        let press = self.button.down(down);
        let (area, room, at) = (self.grid(), self.list_room(), self.canvas.at(&p));
        // The page goes with the pointer; one that was let go where it was pressed is a press.
        if let Some(grab) = &mut self.grab {
            let (dx, dy) = (grab.last.0 as i32 - at.0 as i32, grab.last.1 as i32 - at.1 as i32);
            grab.moved |= grab.from.0.abs_diff(at.0).max(grab.from.1.abs_diff(at.1)) > STILL;
            let (moved, bar, from) = (grab.moved, grab.bar, grab.from);
            if moved { grab.last = at; }
            if !down { self.grab = None; }
            if !moved { return if down || bar { None } else { self.pressed(from) }; }
            return if (dx, dy) == (0, 0) { None } else if bar { Some(Act::Slide(self.along(at.0))) } else { Some(Act::Pan(dx, dy)) };
        }
        // The cell of what is drawn in cells over the page.
        let (cols, x, y) = (area.w, at.0 / CELL.0, at.1 / CELL.1);
        if p.wheel != 0 {
            return match &mut self.over {
                Over::List(_, rows, state) => { state.select(state.selected.saturating_add_signed(p.wheel as isize), rows.len(), room); None }
                Over::Note(_, _, top, _) => { *top = top.saturating_add_signed(p.wheel as isize); None }
                Over::Nothing => Some(Act::Scroll(p.wheel as isize * 3)),
                _ => None,
            };
        }
        if !press { return None; }
        match &mut self.over {
            Over::Menu => {
                let from = (self.below / CELL.1).saturating_sub(lines(buttons, cols));
                self.over = Over::Nothing;
                return if (from..self.below / CELL.1).contains(&y) { buttons::at(buttons, cols, x, y - from) } else { None };
            }
            Over::Asked(..) if self.foot.at(x, y).is_some() => return self.foot.answer(x, y).and_then(|key| self.key(key)),
            Over::Asked(..) => { if !area.centered(ASKED.0, ASKED.1).contains(x, y) { self.done(); } return None; }
            Over::List(_, rows, state) => {
                let inner = list_area(area, rows).inner();
                if !inner.contains(x, y) { self.done(); return None; }
                let row = state.top + y - inner.y;
                if row >= rows.len() { return None; }
                state.select(row, rows.len(), room);
                return Some(Act::Take(row));
            }
            Over::Note(..) => {
                if self.note.1.contains(at.0, at.1) { return Some(Act::There); }
                self.over = Over::Nothing;
                return None;
            }
            Over::Look(..) => { self.over = Over::Nothing; return None; }
            Over::Nothing => {}
        }
        let bar = at.1 >= self.below && self.shown.bar.contains(&at.0);
        if self.leaves && (bar || at.1 < self.below) { self.grab = Some(Grab { from: at, last: at, bar, moved: false }); return bar.then(|| Act::Go(self.along(at.0))); }
        self.pressed(at)
    }

    // How far through the text a place on the bar is, in thousandths.
    fn along(&self, x: usize) -> usize { let bar = &self.shown.bar; x.clamp(bar.start, bar.end).saturating_sub(bar.start) * 1000 / bar.len().saturating_sub(1).max(1) }

    // What a press on the page or its foot asks for.
    fn pressed(&mut self, at: (usize, usize)) -> Option<Act> {
        if let Some(one) = self.shown.links.iter().find(|one| one.area.contains(at.0, at.1)) { return Some(Act::Follow(one.link)); }
        if at.1 >= self.below {
            if at.0 >= self.shown.menu { self.over = Over::Menu; return None; }
            return self.shown.bar.contains(&at.0).then(|| Act::Go(self.along(at.0)));
        }
        let width = self.canvas.width;
        if at.0 < width / 3 { Some(Act::Previous) } else if at.0 >= width - width / 3 { Some(Act::Next) } else { self.over = Over::Menu; None }
    }

    // The rows a list or a note over the page has.
    fn list_room(&self) -> usize { match &self.over { Over::List(_, rows, _) => list_area(self.grid(), rows).inner().h, Over::Note(..) => self.note.2.max(1), _ => 1 } }

    /// The page, and what is over it; pictures not read yet are read once the rest of the page is on the screen.
    pub fn draw(&mut self, reading: &mut Reading) {
        self.canvas.resized();
        self.compose(reading);
        let missing: Vec<(usize, (usize, usize))> = self.shown.drawn.iter().map(|one| (one.link, (one.area.w, one.area.h))).filter(|&(link, most)| self.pictures.get(link, most).is_none()).collect();
        if !missing.is_empty() {
            self.canvas.show_all();
            for (link, most) in missing {
                let started = mind::time::monotonic_ns();
                let read = self.pictures.read(&*reading.book, link, most, self.canvas.width * self.canvas.height);
                let ms = (mind::time::monotonic_ns() - started) / 1_000_000;
                match read {
                    Ok(picture) => mind::println!("[READ] A {} OF {}x{} PIXELS SHOWN AS {}x{}, READ IN {} MS", picture.kind, picture.stored.0, picture.stored.1, picture.width, picture.height, ms),
                    Err(why) => mind::println!("[READ] A PICTURE IS NOT SHOWN: {}", why.to_uppercase()),
                }
            }
            self.compose(reading);
        }
        self.canvas.show_all();
        self.canvas.point();
    }

    /// The pages of a PDF file that are in sight and what is over them. Those not drawn yet are drawn, unless a key or a press
    /// comes first; the screen before stays while that takes no longer than a moment.
    pub fn draw_leaves(&mut self, leaves: &mut Leaves, inputs: &mut Inputs) {
        self.compose_leaves(leaves);
        let mut shown = None;
        while let Some(piece) = leaves.sheets.missing(false) {
            let until = (shown.is_none()).then(|| mind::time::monotonic_ns() / 1_000_000 + SOON_MS);
            if !leaf(leaves, &mut self.canvas, inputs, piece, until) { break; }
            self.compose_leaves(leaves);
            if leaves.sheets.missing(false).is_some() { self.canvas.show_all(); shown = Some(()); }
        }
        self.canvas.show_all();
        self.canvas.point();
    }

    /// Draws what is below the screen, until something comes.
    pub fn draw_ahead(&mut self, leaves: &mut Leaves, inputs: &mut Inputs) {
        while let Some(piece) = leaves.sheets.missing(true) { if !leaf(leaves, &mut self.canvas, inputs, piece, None) { break; } }
    }

    /// Lays the pages out for the screen as it is now.
    pub fn fit(&mut self, leaves: &mut Leaves) {
        self.canvas.resized();
        let (width, foot) = (self.canvas.width, page::low(self.canvas.width, self.canvas.height, self.looks.size));
        if leaves.sheets.resize((width, foot.y)) { mind::println!("[READ] PAGES AT {} % ON {}x{} DOTS", leaves.sheets.percent(), width, foot.y); }
    }

    fn compose_leaves(&mut self, leaves: &mut Leaves) {
        self.fit(leaves);
        let (width, height, size, colours) = (self.canvas.width, self.canvas.height, self.looks.size, self.looks.sheet());
        let foot = page::low(width, height, size);
        let mut to = Dots { dots: self.canvas.pixels(), width, height };
        self.shown = leaves.sheets.paint(&mut to, self.fonts.get_or_insert_with(Fonts::new), foot, size, colours, &mut leaves.kept.marks.iter().map(|mark| mark.place), &self.said);
        self.below = foot.y;
        self.compose_over(None);
    }

    /// Asks what a file is locked with; `said`: what became of the last answer. None when it is given up.
    pub fn password(&mut self, name: &str, said: &str, next: &mut dyn FnMut() -> Option<KeyOrPointer>) -> Option<String> {
        self.begin();
        (self.flows, self.said) = (false, String::from(said));
        self.ask(Act::Password, "");
        let mut told = String::from(name);
        loop {
            self.canvas.resized();
            let theme = DARK;
            let high = self.canvas.height;
            self.canvas.pixels().fill(theme.panel.bg);
            (self.shown, self.told, self.below) = (Painted::default(), None, high);
            let width = self.canvas.width.saturating_sub(2 * CELL.0);
            if !self.said.is_empty() { told = format!("{}: {}", name, self.said); }
            self.canvas.text(CELL.0, CELL.1, width, &told, theme.accent.fg);
            self.compose_over(None);
            self.canvas.show_all();
            self.canvas.point();
            let act = match next() { Some(KeyOrPointer::Key(key)) => self.key(key), Some(KeyOrPointer::Pointer(p)) => self.pointer(p), None => continue };
            if act == Some(Act::Typed) { self.said.clear(); return self.done().map(|(_, typed)| typed); }
            if !matches!(self.over, Over::Asked(..)) { self.said.clear(); return None; }
        }
    }

    // The colours of what is over the page.
    fn theme(&self) -> Theme { if self.leaves { over(self.looks.sheet()) } else if self.looks.page { over(self.looks.colours()) } else { DARK } }

    // The page and what is over it.
    fn compose(&mut self, reading: &mut Reading) {
        let (width, height) = (self.canvas.width, self.canvas.height);
        let theme = self.theme();
        if let Over::Look(link, size) = self.over {
            let room = height.saturating_sub(2 * CELL.1).max(1);
            // As large as it is, or as there is room for.
            let (w, h) = mind::picture::shrunk(size, (width, room));
            let one = Drawn { area: Area { x: (width - w) / 2, y: (room - h) / 2, w, h }, rows: 0..h, link };
            let kind = self.pictures.get(link, (w, h)).and_then(|read| read.as_ref().ok()).map_or("picture", |picture| picture.kind);
            self.canvas.pixels().fill(theme.panel.bg);
            self.canvas.text(CELL.0, (height / CELL.1).saturating_sub(1) * CELL.1, width.saturating_sub(2 * CELL.0), &format!("{}, {} × {} pixels; any key closes it", kind, size.0, size.1), theme.accent.fg);
            self.shown = Painted { drawn: alloc::vec![one], ..Painted::default() };
            self.pictures_in(theme.dim.fg);
            return;
        }
        let as_is = reading.book.lines() == Lines::AsIs;
        if self.looks.page {
            let plan = page::plan(width, height, self.looks.size, as_is);
            self.set(reading, plan.setting);
            let Reading { title, book, pager, kept, hit, .. } = reading;
            let mut to = Dots { dots: self.canvas.pixels(), width, height };
            let read = page::Reading { book: &**book, title: title.as_str(), marks: &mut kept.marks.iter().map(|mark| mark.place), hit: *hit };
            self.shown = page::paint(&mut to, read, pager, &plan, self.looks.colours(), &self.said);
            self.below = plan.foot.y;
        } else {
            let (cols, rows) = (width / CELL.0, height / CELL.1);
            // The name above and the bar below have a line each, and on a high screen an empty one beside it.
            let beside = (rows >= 16) as usize;
            let (setting, margin) = pages::setting(cols, rows.saturating_sub(2 + 2 * beside), as_is);
            self.set(reading, setting);
            self.canvas.pixels().fill(DARK.panel.bg);
            let said = &self.said;
            self.shown = self.canvas.dialog(|grid| in_cells(grid, reading, (margin, 1 + beside), said));
            self.below = rows.saturating_sub(1) * CELL.1;
        }
        self.pictures_in(theme.dim.fg);
        self.compose_over(Some(reading));
    }

    // What is over the page.
    fn compose_over(&mut self, reading: Option<&mut Reading>) {
        let (theme, buttons, leaves, flows) = (self.theme(), self.buttons(), self.leaves, self.flows);
        let mut cursor = None;
        let mut over = core::mem::replace(&mut self.over, Over::Nothing);
        match &mut over {
            Over::Nothing | Over::Look(..) => {}
            Over::Menu => {
                let below = self.below / CELL.1;
                self.canvas.dialog(|grid| {
                    let high = lines(buttons, grid.cols);
                    let from = below.saturating_sub(high);
                    grid.fill(Rect::new(0, from, grid.cols, high), ' ', theme.dialog);
                    for (x, line, text, _) in place(buttons, grid.cols) { button(grid, x, from + line, text, theme.dialog, &theme); }
                });
            }
            Over::Asked(what, line) => {
                let (title, prompt) = match what { Act::Find => ("Find", "Words to find, in any case:"), Act::Password => ("Password", "What the file was locked with:"), _ if leaves || flows => ("Go to", "A page, or how far through in %:"), _ => ("Go to", "How far through the text, in %:") };
                // A password is not shown, and its cursor is at the end.
                let mut hidden = InputLine::new();
                if *what == Act::Password { for _ in line.as_str().chars() { hidden.insert('*'); } }
                let (at, foot) = self.canvas.dialog(|grid| input_dialog(grid, title, prompt, if *what == Act::Password { &mut hidden } else { line }, ASKED.0, &theme));
                (cursor, self.foot) = (Some(at), foot);
            }
            Over::List(what, rows, state) => self.canvas.dialog(|grid| {
                let area = list_area(grid.area(), rows);
                let inner = dialog(grid, match what { Act::Marks => "Marks: Enter goes, D removes", Act::Contents => "Contents", Act::Links if leaves || flows => "Links", Act::Links => "Notes and links", _ => "Encoding" }, area.w, area.h, &theme);
                state.scroll(rows.len(), inner.h);
                for (y, (index, row)) in rows.iter().enumerate().skip(state.top).take(inner.h).enumerate() {
                    grid.text_padded(inner.x, inner.y + y, row, inner.w, if index == state.selected { theme.selected } else { theme.dialog });
                }
            }),
            Over::Note(blocks, laid, top, _) => if let Some(reading) = reading { self.note = if self.looks.page { self.note_page(reading, blocks, laid, top) } else { let hyphens = &self.hyphens; self.canvas.dialog(|grid| note_cells(grid, blocks, laid, top, hyphens)) } },
        }
        self.over = over;
        if let Some((x, y)) = cursor { self.canvas.screen().fill(x * CELL.0, y * CELL.1 + CELL.1 - 2, CELL.0, 2, theme.input.fg); }
    }

    // The book is laid out for a page, if the last was another.
    fn set(&mut self, reading: &mut Reading, setting: Setting) {
        if reading.pager.setting() != setting || reading.pager.uses_own() != self.looks.own { reading.pager.use_own(self.looks.own); reading.pager.set(&*reading.book, setting); }
        if self.told == Some(setting) { return; }
        self.told = Some(setting);
        let Setting { width, rows, columns, size } = setting;
        if size > 0 { mind::println!("[READ] A PAGE IN LETTERS OF {}: {} COLUMNS OF {}x{} PIXELS", size, columns, width, rows); } else { mind::println!("[READ] A PAGE IN CELLS: {} COLUMNS OF {}x{}", columns, width, rows); }
    }

    // The pictures read, in the room left for them; what one is not shown for.
    fn pictures_in(&mut self, dim: u32) {
        for one in &self.shown.drawn {
            let Area { x, y, w, h } = one.area;
            match self.pictures.get(one.link, (w, h)) {
                Some(Ok(picture)) => {
                    let mut to = Dots { width: self.canvas.width, height: self.canvas.height, dots: self.canvas.pixels() };
                    page::picture(&mut to, picture, one);
                }
                Some(Err(why)) => { self.canvas.text(x, y, self.canvas.width.saturating_sub(x), &format!("[picture: {}]", why), dim); }
                None => {}
            }
        }
    }

    // A note over a page set in fonts, set as the page is: its box, its button, and how many of its lines there is room for.
    fn note_page(&mut self, reading: &mut Reading, blocks: &[Block], laid: &mut Option<Laid>, top: &mut usize) -> (Area, Area, usize) {
        let (width, height, size, colours) = (self.canvas.width, self.canvas.height, self.looks.size, self.looks.colours());
        let (em, lead) = (size as usize, Measures::new(size).lead);
        let wide = (30 * em).min(width.saturating_sub(4 * em)).max(em);
        let fonts = reading.pager.fonts();
        let fonts = &mut *fonts.borrow_mut();
        if laid.as_ref().is_none_or(|laid| laid.width != wide) { *laid = Some(typeset::set_in(&*reading.book, blocks, 0, (wide, 0), size, &self.hyphens, fonts)); }
        let Some(laid) = laid else { return Default::default() };
        let foot = lead * 3 / 2;
        let most = (height * 4 / 5).saturating_sub(2 * em + foot).max(lead);
        let room = laid.lines.iter().map(|line| line.high).sum::<usize>().min(most);
        // The first line from which all the others fit.
        let mut left = room;
        let last = laid.lines.iter().rposition(|line| match left.checked_sub(line.high) { Some(less) => { left = less; false } None => true }).map_or(0, |line| line + 1);
        *top = (*top).min(last);
        let area = Area { x: (width - wide.min(width)) / 2, y: height.saturating_sub(room + 2 * em + foot) / 2, w: wide, h: room };
        let around = Area { x: area.x.saturating_sub(em), y: area.y, w: wide + 2 * em, h: room + 2 * em + foot };
        let mut to = Dots { dots: self.canvas.pixels(), width, height };
        let paper = Colours { paper: mixed(colours.paper, 0xFF_FFFF, if colours.paper & 0xFF > 0x80 { 140 } else { 16 }), ..*colours };
        to.fill(around.x as i32 - 2, around.y as i32 - 2, around.w as i32 + 4, around.h as i32 + 4, colours.faint);
        to.fill(around.x as i32, around.y as i32, around.w as i32, around.h as i32, paper.paper);
        let (mut y, mut shown) = (around.y + em, 0);
        for line in &laid.lines[*top..] {
            if y + line.high > around.y + em + room { break; }
            if line.kind == Kind::Text { page::words(&mut to, laid, line, size, fonts, (area.x + line.indent, y), &paper, None, &mut Vec::new()); }
            y += line.high;
            shown += 1;
        }
        let small = Way { size: size * 4 / 5, ..Way::default() };
        let base = (around.y + around.h - em * 3 / 4) as i32;
        let there = page::text(&mut to, fonts, THERE, small, (area.x, base), wide, paper.link);
        if *top + shown < laid.lines.len() { page::text_right(&mut to, fonts, "more below", small, (area.x + wide, base), wide.saturating_sub(there + em), paper.faint); }
        (around, Area { x: around.x, y: (base as usize).saturating_sub(foot), w: there + 2 * em, h: around.y + around.h - (base as usize).saturating_sub(foot) }, shown.max(1))
    }

    /// The texts read before, the last first.
    pub fn draw_shelf(&mut self, kept: &[Kept]) {
        let theme = DARK;
        self.canvas.resized();
        (self.shown, self.told) = (Painted::default(), None);
        self.canvas.pixels().fill(theme.panel.bg);
        let Self { canvas, shelf, said, .. } = self;
        canvas.dialog(|grid| {
            let (cols, rows) = (grid.cols, grid.rows);
            grid.clear(theme.panel);
            let foot = rows.saturating_sub(lines(SHELF, cols));
            grid.frame_titled(Rect::new(0, 0, cols, foot), Line::Double, "read", theme.frame, theme.header);
            let width = cols.saturating_sub(4);
            if !said.is_empty() { grid.text_max(2, 1, said, width, theme.accent); }
            else { grid.text_max(2, 1, if kept.is_empty() { "No text has been read yet" } else { "Texts read, the last first" }, width, theme.dim); }
            if kept.is_empty() { grid.text_max(2, 3, "Enter on a text in fm opens it here, as read FILE does", width, theme.panel); }
            let room = foot.saturating_sub(SHELF_TOP + 1);
            shelf.scroll(kept.len(), room);
            for (y, (index, one)) in kept.iter().enumerate().skip(shelf.top).take(room).enumerate() {
                let style = if index == shelf.selected { theme.selected } else { theme.panel };
                grid.fill(Rect::new(1, SHELF_TOP + y, cols.saturating_sub(2), 1), ' ', style);
                let far = percent(one.thousandths);
                grid.text_max(2, SHELF_TOP + y, if one.name.is_empty() { crate::title(&one.path) } else { &one.name }, width.saturating_sub(far.len() + 2), style);
                grid.text_right(cols.saturating_sub(2), SHELF_TOP + y, &far, style);
            }
            for (x, line, text, _) in place(SHELF, cols) { button(grid, x, foot + line, text, theme.panel, &theme); }
        });
        self.canvas.show_all();
        self.canvas.point();
    }

    fn shelf_room(&self) -> usize { let grid = self.grid(); grid.h.saturating_sub(lines(SHELF, grid.w) + SHELF_TOP + 1) }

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
        let (press, room, grid) = (self.button.down(p.buttons & POINTER_LEFT != 0), self.shelf_room(), self.grid());
        let (cols, at) = (grid.w, self.canvas.at(&p));
        let (x, y) = (at.0 / CELL.0, at.1 / CELL.1);
        if p.wheel != 0 { self.shelf.select(self.shelf.selected.saturating_add_signed(p.wheel as isize * 3), count, room); }
        if !press { return None; }
        let foot = grid.h.saturating_sub(lines(SHELF, cols));
        if y >= foot {
            return match buttons::at(SHELF, cols, x, y - foot)? { Act::Take(_) if count > 0 => Some(Act::Take(self.shelf.selected)), Act::Remove(_) if count > 0 => Some(Act::Remove(self.shelf.selected)), Act::Quit => Some(Act::Quit), _ => None };
        }
        let row = y.checked_sub(SHELF_TOP).filter(|&y| y < room)? + self.shelf.top;
        if row >= count { return None; }
        self.shelf.select(row, count, room);
        Some(Act::Take(row))
    }

    /// The pointer drawn where it is now (a window's manager draws its own).
    pub fn settle(&mut self) { self.canvas.point(); }
}

// Draws a part of a page, as long as nothing comes, and says so; whether it is there. The canvas is shown if it takes longer
// than `until`.
fn leaf(leaves: &mut Leaves, canvas: &mut Canvas, inputs: &mut Inputs, piece: Piece, until: Option<u64>) -> bool {
    let started = mind::time::monotonic_ns();
    let held = core::cell::RefCell::new((canvas, inputs, until));
    let (there, missing) = leaves.sheets.draw(piece, &|| {
        let (canvas, inputs, until) = &mut *held.borrow_mut();
        if until.is_some_and(|until| mind::time::monotonic_ns() / 1_000_000 >= until) { canvas.show_all(); *until = None; }
        !inputs.come(&mut || canvas.point())
    });
    if !there { return false; }
    let ([left, top, right, bottom], (width, height)) = (piece.area, piece.size);
    let part = if (right - left) as usize == width && (bottom - top) as usize == height { String::new() } else { format!(", {}x{} AT {}:{}", right - left, bottom - top, left, top) };
    mind::println!("[READ] PAGE {}: {}x{} DOTS{}, DRAWN IN {} MS", piece.page + 1, width, height, part, (mind::time::monotonic_ns() - started) / 1_000_000);
    for what in missing {
        if leaves.missing.contains(&what) { continue; }
        mind::println!("[READ] PAGE {} IS NOT SHOWN WHOLE: {}", piece.page + 1, what.to_uppercase());
        leaves.missing.push(what);
    }
    true
}

// What a picture that is clear in places lies on: the page, if it is light, as the paper it was drawn for.
fn under(looks: &Looks) -> u32 { let paper = looks.colours().paper; if looks.page && paper & 0xFF > 0x80 { paper } else { 0xFF_FFFF } }

// The colours of what is over a page.
fn over(colours: &Colours) -> Theme {
    if colours.paper & 0xFF <= 0x80 { return DARK; }
    let ground = mixed(colours.paper, colours.ink, 28);
    Theme {
        panel: Style::new(colours.ink, colours.paper), header: Style::new(colours.link, colours.paper), selected: Style::new(colours.paper, colours.link), dialog: Style::new(colours.ink, ground), dialog_frame: Style::new(colours.title, ground),
        input: Style::new(colours.ink, colours.paper), accent: Style::new(colours.title, colours.paper), dim: Style::new(colours.faint, colours.paper), ..DARK
    }
}

// The page in cells, its first column at `left` and its first line on row `top`; what is on it, in pixels.
fn in_cells(grid: &mut Grid, reading: &mut Reading, (left, top): (usize, usize), said: &str) -> Painted {
    let theme = DARK;
    let (cols, rows) = (grid.cols, grid.rows);
    let (book, setting) = (&*reading.book, reading.pager.setting());
    let mut painted = Painted::default();
    let area = |x: usize, y: usize, w: usize, h: usize| Area { x: x * CELL.0, y: y * CELL.1, w: w * CELL.0, h: h * CELL.1 };
    grid.clear(theme.panel);
    let page = reading.pager.page(book);
    grid.fill(Rect::new(0, 0, cols, 1), ' ', theme.status);
    let how = if book.charset() == charset::Charset::Utf8 { "" } else { book.charset().name() };
    let title = grid.text_max(1, 0, &reading.title, cols.saturating_sub(2), theme.status);
    if title + how.len() + 4 < cols { grid.text_right(cols - 1, 0, how, theme.status); }
    for (nth, column) in page.columns.iter().enumerate() {
        let x = left + nth * (setting.width + BETWEEN);
        for (y, &spot) in column.iter().enumerate().map(|(y, spot)| (top + y, spot)) {
            let Some(line) = reading.pager.line(book, spot) else { continue };
            if line.kind == Kind::Blank { continue; }
            if line.kind == Kind::Picture {
                if line.from == 0 && x > 0 && reading.kept.marks.iter().any(|mark| mark.place == Place { chapter: spot.chapter, at: line.at }) { grid.put(x - 1, y, '●', theme.accent); }
                let shown = &reading.pager.chapter(book, spot.chapter).blocks[line.block];
                let (Some((wide, high)), Some(link)) = (shown.picture, shown.link(0)) else { continue };
                let whole = area(x + line.indent, y, wide, high);
                let words = if line.from > 0 { "" } else if shown.worded() { "picture:" } else { "picture" };
                painted.links.push(Linked { area: Area { h: CELL.1, ..whole }, link, words: String::from(words) });
                let strip = line.from * CELL.1..(line.from + 1) * CELL.1;
                match painted.drawn.last_mut().filter(|last| last.link == link && last.area.x == whole.x && last.rows.end == strip.start) { Some(last) => last.rows.end = strip.end, None => painted.drawn.push(Drawn { area: whole, rows: strip, link }) }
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
                    let cell = area(at, y, 1, 1);
                    match painted.links.last_mut().filter(|one| one.link == link && one.area.y == cell.y && one.area.x + one.area.w == cell.x) {
                        Some(one) => { one.area.w += cell.w; one.words.push(ch); }
                        None => painted.links.push(Linked { area: cell, link, words: String::from(ch) }),
                    }
                }
                at += 1;
            }
            if line.hyphen { grid.put(at, y, '-', last); }
        }
    }
    if rows > 1 {
        let (far, y, bar) = (reading.pager.thousandths(book), rows - 1, bar(cols));
        grid.text(1, y, &percent(far), theme.accent);
        if said.is_empty() { grid.bar(bar.start, y, bar.len(), far as u64, 1000, theme.accent, Style::new(theme.dim.fg, theme.dialog.bg)); }
        else { grid.text_max(PERCENT, y, said, cols.saturating_sub(PERCENT + MENU.len() + 1), theme.accent); }
        grid.text_right(cols, y, MENU, theme.menu);
        (painted.bar, painted.menu) = (bar.start * CELL.0..bar.end * CELL.0, cols.saturating_sub(MENU.len()) * CELL.0);
    }
    painted
}

// A note over a page in cells: its box, its button, and how many of its lines there is room for.
fn note_cells(grid: &mut Grid, blocks: &[Block], laid: &mut Option<Laid>, top: &mut usize, hyphens: &Hyphens) -> (Area, Area, usize) {
    let (theme, all) = (DARK, grid.area());
    let width = note_width(all);
    if laid.as_ref().is_none_or(|laid| laid.width != width) { *laid = Some(Laid::new(blocks, 0, width, 0, hyphens)); }
    let area = note_area(all, laid.as_ref());
    let inner = dialog(grid, "Note", area.w, area.h, &theme);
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
    if inner.h > 0 { button(grid, inner.x + 1, inner.y + inner.h - 1, THERE, theme.dialog, &theme); }
    let pixels = |rect: Rect| Area { x: rect.x * CELL.0, y: rect.y * CELL.1, w: rect.w * CELL.0, h: rect.h * CELL.1 };
    (pixels(area), pixels(Rect::new(inner.x, (inner.y + inner.h).saturating_sub(1), inner.w, 1)), room)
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
            Tone::Family(_) => {}
            Tone::Strong => style = DARK.directory,
            Tone::Emphasis => style = SLANTED,
            Tone::Code => style = TYPED,
        }
    }
    style
}

fn button(grid: &mut Grid, x: usize, y: usize, text: &str, style: Style, theme: &Theme) {
    let key = text.split(' ').next().unwrap_or("").chars().count();
    grid.text(x, y, text, style);
    grid.restyle(Rect::new(x, y, key, 1), Style::new(theme.header.fg, style.bg));
}
