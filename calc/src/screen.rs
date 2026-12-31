//! `calc`'s screen (259-APP-0289): the sheet, the line above it, keys, the mouse and dialogs. It does no I/O: the
//! clipboard and the files (259-APP-0291) are asked of the program with an [`Outcome`].
use crate::abi::{KEY_DELETE, KEY_DOWN, KEY_ENTER, KEY_ESC, KEY_F1, KEY_PAGE_DOWN, KEY_UP, MOD_ALT, POINTER_LEFT};
use crate::book::{Book, Look, GENERAL, WIDTH};
use crate::cell_styles::{self, line_at, Edge, Kind as Drawn, Line, LINES_OFFERED};
use crate::charset::Charset;
use crate::chart::{Chart, CHARTS};
use crate::charting::{self, Shown};
use crate::chooser::{join, parent, same, Chooser, Chosen, Entry as Name};
use crate::csv::Reading;
use crate::entry::Entry;
use crate::face::{colour_name, readable, shade, Face, Side, COLOURS};
use crate::files::{self, File, Kind, Opened, Parsed};
use crate::form::{Form, Told};
use crate::format::{Colour, Format};
use crate::formula::{column_name, read_range, sheet_prefix, Area, At, COLUMNS, ROWS};
use crate::keys::{self, Code, Key};
use crate::tui::widgets::{buttons_key, dialog, fkey_at, fkey_bar, message, Buttons, KeyBars, ListState, MenuAction, MenuBar};
use crate::tui::{Grid, Rect, Style, Theme};
use crate::value::{general, Value};
use crate::rules::{Dress, Dresser, Known, Paint, Rule, AREAS};
use crate::ruling::{self, Which};
use crate::sieve::{self, Sieve};
use crate::text_form::TextForm;
use crate::kept::Keeping;
use crate::unsaved::{when, Answer, Offer, Stamp};
use crate::work::{area_name, is_general, By, Clip, Done, Find, Place, What, Whole, Work, PLACES};
use alloc::borrow::Cow;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;

/// What a key asks of the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome { Redraw, Ignored, Quit, /** This chart is shown in a window; if it can have none, [`Screen::show_chart`]. */ Chart(u32), /** This text for the clipboard; the screen keeps the cells themselves. */ Copy(String), /** The clipboard's text is given to [`Screen::pasted`]. */ Paste,
    /** The book is written to this path as [`Screen::bytes`], then [`Screen::saved`]; if it is not `sure` and there is such a file, [`Screen::exists`] instead. */
    Save { path: String, sure: bool },
    /** This file is read and given to [`Screen::opened`]. */ Open(String),
    /** The first rows of this file, a text, are given to [`Screen::text`] as [`Screen::reading`] says. */ Read(String),
    /** The same rows read so, given to [`Screen::first`]. */ First(Reading), /** All of that file read so, for [`Screen::opened`] or [`Screen::refused`]. */ ReadSo(Reading),
    /** The names in this directory are given to [`Screen::listed`]. */ List(String) }

/// What follows once a changed book was saved or given up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then { Stay, Quit, New, /** The text the book is from is read another way. */ Read, Open(String), /** What was not saved last time is offered in its file. */ Kept(Box<Offer>) }

const TITLES: [&str; 7] = ["File", "Edit", "Insert", "Sheet", "Format", "Data", "View"];
const FILE: [&str; 8] = ["New", "Open  F3", "Save  F4", "Save as  Shift+F4", "What of the file is not shown", "How the text is read", "Not saved last time", "Quit  F10"];
const EDIT: [&str; 13] = ["Undo  Ctrl+U", "Redo  Ctrl+Y", "Cut  Ctrl+X", "Copy  Ctrl+C", "Paste  Ctrl+V", "Paste values only", "Paste formats only", "Clear  Del", "Select all  Ctrl+A", "Find  F7", "Find next  Shift+F7", "Replace  Ctrl+F7", "Go to  F5"];
const INSERT: [&str; 10] = ["Rows above", "Columns before", "Take rows out", "Take columns out", "Fill down  Ctrl+D", "Fill right  Ctrl+R", "Series down  Alt+D", "Series right  Alt+R", "Name for the cells", "Charts  F11"];
const SHEET: [&str; 8] = ["New sheet", "Rename", "Remove", "Move left", "Move right", "Next  F6", "Previous  Shift+F6", "Names"];
const FORMAT: [&str; 11] = ["Numbers and dates  F8", "Look: letters, place, colours  Shift+F8", "Bold  Ctrl+B", "Italic", "Lines around cells", "By conditions", "Column width", "Hide columns", "Hide rows", "Show hidden in the selection", "As usual"];
const DATA: [&str; 7] = ["Sort", "Smallest first by this column", "Largest first by this column", "Filter on / off  Ctrl+L", "Filter by this column  Alt+Down", "Show all rows", "Filter again"];
const VIEW: [&str; 5] = ["Keep the rows above and columns before", "Formulas in cells / their values", "Decimal point / comma", "Compute again  Shift+F9", "Keys  F1"];
const ITEMS: [&[&str]; 7] = [&FILE, &EDIT, &INSERT, &SHEET, &FORMAT, &DATA, &VIEW];
const KEYS: KeyBars<'static> = KeyBars { plain: ["Help", "Edit", "Open", "Save", "Go to", "Sheet", "Find", "Format", "Menu", "Quit"], shift: ["", "", "", "Save as", "Charts", "Back", "Next", "Look", "Compute", ""], ctrl: ["", "", "", "", "", "", "Replace", "", "", ""], alt: ["", "", "", "", "", "", "", "", "", ""] };
const TYPING: [&str; 10] = ["Help", "Inside", "Open", "$A$1", "", "Sheet", "", "", "Menu", "Quit"];
const HELP: [&str; 20] = [
    "Type a number, a date, a text or a formula after =. Enter goes down, Tab right",
    "F2: edit the cell. Esc: leave it as it was. Del: clear it",
    "In a formula the arrows or a click put a cell in after a sign, Shift a range",
    "F4 in a formula: $ before column and row. Tab: the rest of a function's name",
    "Alt+Enter: what was typed goes into all selected cells",
    "Ctrl+arrows: the edge of a block. Ctrl+Home, Ctrl+End: the first and last cell",
    "Shift+movement selects. Shift+Space: rows. Ctrl+Space: columns. Ctrl+A: all",
    "Ctrl+C, Ctrl+X, Ctrl+V: copy, cut, paste; the references go along",
    "Ctrl+U: undo. Ctrl+Y: do it again",
    "Ctrl+D, Ctrl+R: fill down, right. Alt+D, Alt+R: go on with 1, 2 or with dates",
    "F5: go to a cell or a name. F7: find. Ctrl+F7: replace",
    "F8: formats of numbers and dates. Shift+F8: colours, places. Ctrl+B: bold",
    "Ctrl+L: a filter on the table, or none. Alt+Down: which rows a column shows",
    "F11: charts of the table here, or of the selected cells",
    "F6: the next sheet. F9: menu. Shift+F9: today's date and random numbers again",
    "The mouse: cells, columns, rows by a press or a drag; one more press on a cell",
    "edits it; the line after a column's name is dragged for the column's width",
    "F3: open. F4: save, with Shift under another name. .ods and .xlsx keep",
    "the whole book, .csv and .tsv the values of one sheet",
    "Esc closes this.",
];
/// The formats offered.
const FORMATS: [&str; 18] = [GENERAL, "0", "0.00", "#,##0", "#,##0.00", "0%", "0.00%", "0.00E+00", "$#,##0.00", "#,##0.00 €", "yyyy-mm-dd", "dd.mm.yyyy", "d mmmm yyyy", "dddd, d mmmm", "hh:mm", "hh:mm:ss", "[h]:mm:ss", "@"];

pub(crate) enum Asked { SaveAs, Goto, Width, NewSheet, SheetName, Name, Find, Replace, /** The table to be sorted, and the selected cells alone if they are fewer. */ Sort(Area, Option<Area>), /** The look the cursor's cell had. */ Look(Face), Lines, /** The rule of this number, or a new one for these cells. */ Rule(Option<usize>, Area, Which), /** The chart it was, and whether it is new. */ Chart(Rc<Chart>, bool) }
pub(crate) enum Dialog { Help, Form(Asked, Form), /** Formats, and one of the user's own. */ Formats(ListState, Form), /** The sheet's rules after a line for a new one. */ Rules(ListState), /** Conditions to choose from. */ Conditions(ListState), /** The sheet's charts after a line for a new one. */ Charts(ListState), /** One as text. */ Chart(Box<Shown>), Names(ListState), Remove(usize), Choose(Chooser),
    /** Which rows are shown by a column. */ Sieve(Box<Sieve>), /** How a text is read. */ Text(Box<TextForm>),
    /** What was not saved, and the button chosen; all there is of it (000-APP-0390). */ Kept(Offer, usize), NotSaved(Vec<Offer>, ListState), /** Another program changed this file since. */ Changed(String, usize),
    /** The book has changed: save it, not, or stay. */ Unsaved(usize), /** This path is there already. */ Over(String, usize), /** What the file at this path will not have. */ Loses(String, Vec<String>, usize), /** What of the file is not shown. */ Left }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drag { No, Cells, Columns, Rows, /** A column's edge, from where it begins. */ Edge(u32, usize), Point }

/// The sheet's place on the screen.
#[derive(Clone, Default)]
struct Laid { /** The width of the rows' numbers. */ side: usize, columns: Vec<(u32, usize, usize)>, rows: Vec<(u32, usize)>, tabs: Vec<(Option<u32>, usize, usize)> }

/// Sum, count and the numbers' count of what is selected.
#[derive(Clone, Copy, Default)]
struct Totals { sum: f64, count: usize, numbers: usize }

pub struct Screen {
    pub work: Work,
    /// The first column and row shown after those that stay, and what was selected, by sheet.
    views: BTreeMap<u32, ((u32, u32), Place)>,
    top: (u32, u32),
    // Whether the screen goes where the cursor is; the wheel leaves it.
    follow: bool,
    pub(crate) entry: Option<Entry>,
    // The sheet shown while a formula is typed in a cell of another one.
    over: Option<u32>,
    // The column Enter goes back to after Tab.
    began: Option<u32>,
    pub(crate) dialog: Option<Dialog>,
    pub menu: MenuBar<'static>,
    notice: Option<(bool, String)>,
    clip: Option<Clip>,
    // What of it the clipboard got.
    clip_text: Option<String>,
    /// Whether the program holds the system's clipboard.
    pub system: bool,
    find: Find,
    with: String,
    /** Where lines were drawn last, which and of what colour. */
    lined: [usize; 3],
    /// Cells show their formulas.
    pub formulas: bool,
    pub file: File,
    /// The directory the program's files are in; it can go no higher.
    pub root: String,
    then: Then,
    // Where the book is being written, and whether as a copy, which is not the book's own file.
    saving: Option<(String, Kind, bool)>,
    pub modifiers: u8,
    buttons: u8,
    drag: Drag,
    // How a sheet lay before a column's edge was dragged.
    widened: Option<(u32, Look)>,
    size: (usize, usize),
    laid: Laid,
    // The open dialog's list, and its buttons.
    list: Rect,
    foot: Buttons,
    totals: Option<(Area, u64, Totals)>,
    // What the sheet's rules make of the cells.
    dresses: RefCell<Known>,
    pub(crate) keeping: Keeping,
    /// The program is asked for the time, for [`Screen::time`].
    pub ask_time: bool,
}

// Italic letters' colour: the screen has no slanted ones.
const SLANTED: u32 = 0xFFD8A0;
// At the name of each column of a filtered table.
const SIGN: char = '▼';
const SELECTED: Style = Style::new(0xFFFFFF, 0x0060B0);

impl Screen {
    pub fn new(work: Work) -> Self {
        let file = File::new("", work.book.locale);
        Self { work, views: BTreeMap::new(), top: (0, 0), follow: true, entry: None, over: None, began: None, dialog: None, menu: MenuBar::new(&TITLES, &ITEMS), notice: None, clip: None, clip_text: None, system: false, find: Find::default(), with: String::new(), lined: [0; 3], formulas: false, file, root: String::new(), then: Then::Stay, saving: None, modifiers: 0, buttons: 0, drag: Drag::No, widened: None, size: (80, 25), laid: Laid::default(), list: Rect::default(), foot: Buttons::default(), totals: None, dresses: RefCell::default(), keeping: Keeping::default(), ask_time: true }
    }

    // --- What is shown and selected ---

    fn sheet(&self) -> u32 { self.over.unwrap_or(self.work.place.cursor.sheet) }
    // The cell the screen follows: the one pointed at, or the cursor's.
    fn followed(&self) -> At {
        match self.entry.as_ref().and_then(|entry| entry.pointed) { Some(pointed) if pointed.to.sheet == self.sheet() => pointed.to, _ if self.over.is_some() => At { sheet: self.sheet(), column: self.top.0, row: self.top.1 }, _ => self.work.place.cursor }
    }
    fn look(&self) -> Look { self.work.book.sheet(self.sheet()).map(|sheet| sheet.look.clone()).unwrap_or_default() }
    pub(crate) fn say(&mut self, good: bool, text: impl Into<String>) { self.notice = Some((good, text.into())); }
    fn told(&mut self, done: Done) { if let Err(why) = done { self.say(false, why); } }
    /// The time it is, in days: TODAY and NOW are computed again, and RAND.
    pub fn time(&mut self, now: f64) { self.ask_time = false; self.work.book.refresh(now); self.work.version += 1; }
    /// The program could not do what was asked.
    pub fn refused(&mut self, why: String) {
        if let Some(Dialog::Text(form)) = &mut self.dialog { return form.refuse(why); }
        if self.takes_without_file() { self.new_book(); }
        self.say(false, why);
    }

    fn show_sheet(&mut self, sheet: u32) {
        if sheet == self.sheet() { return; }
        self.views.insert(self.sheet(), (self.top, self.work.place));
        let (top, place) = self.views.get(&sheet).copied().unwrap_or(((0, 0), Place::at(At { sheet, column: 0, row: 0 })));
        self.top = top;
        self.follow = true;
        if self.entry.is_some() { self.over = (self.work.place.cursor.sheet != sheet).then_some(sheet); } else { self.work.place = place; }
    }
    fn next_sheet(&mut self, back: bool) {
        let sheets = self.work.book.sheets();
        let at = sheets.iter().position(|&sheet| sheet == self.sheet()).unwrap_or(0);
        self.show_sheet(sheets[(at + if back { sheets.len() - 1 } else { 1 }) % sheets.len()]);
    }

    // The next column or row that is not hidden, `by` steps on; the last one there is, if there are fewer.
    fn stepped(&self, look: &Look, columns: bool, from: u32, by: i64) -> u32 {
        let hidden = |at: u32| if columns { look.width(at) == 0 } else { look.hides(at) };
        let (mut at, mut left, last) = (from, by.unsigned_abs(), if columns { COLUMNS } else { ROWS } - 1);
        let mut seen = from;
        while left > 0 && if by < 0 { at > 0 } else { at < last } { at = if by < 0 { at - 1 } else { at + 1 }; if !hidden(at) { seen = at; left -= 1; } }
        seen
    }
    fn filled(&self, at: At) -> bool { self.work.book.cell(at).is_some_and(|cell| cell.value != Value::Empty || cell.formula.is_some()) }
    // Ctrl and an arrow: the last cell of a block, or the first of the next one.
    fn edge(&self, from: At, (column, row): (i64, i64)) -> At {
        let next = |at: At| -> Option<At> { Some(At { sheet: at.sheet, column: u32::try_from(at.column as i64 + column).ok().filter(|&column| column < COLUMNS)?, row: u32::try_from(at.row as i64 + row).ok().filter(|&row| row < ROWS)? }) };
        let Some(first) = next(from) else { return from };
        if self.filled(from) && self.filled(first) {
            let mut at = first;
            while let Some(other) = next(at).filter(|&other| self.filled(other)) { at = other; }
            return at;
        }
        // Over empty cells by what there is, not cell by cell.
        let Some(sheet) = self.work.book.sheet(from.sheet) else { return from };
        let there = |held: &crate::column::Column, row: u32| held.get(row).is_some_and(|cell| cell.value != Value::Empty || cell.formula.is_some());
        let found = if row != 0 {
            sheet.columns_in((from.column, from.column)).next().and_then(|(_, held)| {
                let full = |(&row, cell): (&u32, &crate::book::Cell)| (cell.value != Value::Empty || cell.formula.is_some()).then_some(row);
                if row > 0 { held.range(first.row..=ROWS - 1).find_map(full) } else { held.range(0..=first.row).rev().find_map(full) }
            }).map(|row| At { row, ..from })
        } else if column > 0 { sheet.columns_in((first.column, COLUMNS - 1)).find(|(_, held)| there(held, from.row)).map(|(column, _)| At { column, ..from }) }
        else { sheet.columns_in((0, first.column)).filter(|(_, held)| there(held, from.row)).last().map(|(column, _)| At { column, ..from }) };
        found.unwrap_or(match (column, row) { (0, 1..) => At { row: ROWS - 1, ..from }, (0, _) => At { row: 0, ..from }, (1.., _) => At { column: COLUMNS - 1, ..from }, _ => At { column: 0, ..from } })
    }
    // Where a key that moves goes from a cell.
    fn goes(&self, key: Key, from: At) -> Option<At> {
        let look = self.look();
        let page = self.laid.rows.len().max(2) as i64 - 1;
        let used = self.work.book.sheet(from.sheet).map_or((0, 0), |sheet| sheet.used());
        let direction = match key.code() { Code::Up => (0, -1), Code::Down => (0, 1), Code::Left => (-1, 0), Code::Right => (1, 0), _ => (0, 0) };
        Some(match key.code() {
            Code::Up | Code::Down | Code::Left | Code::Right if key.ctrl() => self.edge(from, direction),
            Code::Up | Code::Down => At { row: self.stepped(&look, false, from.row, direction.1), ..from },
            Code::Left | Code::Right => At { column: self.stepped(&look, true, from.column, direction.0), ..from },
            Code::PageUp if !key.ctrl() => At { row: self.stepped(&look, false, from.row, -page), ..from },
            Code::PageDown if !key.ctrl() => At { row: self.stepped(&look, false, from.row, page), ..from },
            Code::Home if key.ctrl() => At { sheet: from.sheet, column: 0, row: 0 },
            Code::Home => At { column: 0, ..from },
            Code::End if key.ctrl() => At { sheet: from.sheet, column: used.0.max(1) - 1, row: used.1.max(1) - 1 },
            Code::End => At { column: (0..used.0).rev().find(|&column| self.filled(At { column, ..from })).unwrap_or(0), ..from },
            _ => return None,
        })
    }
    fn go(&mut self, to: At, select: bool) {
        let place = &mut self.work.place;
        if select { place.anchor.get_or_insert(place.cursor); place.cursor = to; } else { *place = Place::at(to); }
        if place.anchor == Some(place.cursor) && place.whole == Whole::No { place.anchor = None; }
        self.follow = true;
    }
    // After Enter or Tab.
    fn on(&mut self, key: Key) {
        let from = self.work.place.cursor;
        let look = self.look();
        let back = if key.shift() { -1 } else { 1 };
        if key.code() == Code::Tab {
            self.began.get_or_insert(from.column);
            self.go(At { column: self.stepped(&look, true, from.column, back), ..from }, false);
        } else {
            let column = self.began.take().unwrap_or(from.column);
            self.go(At { column, row: self.stepped(&look, false, from.row, back), ..from }, false);
        }
    }

    /// What is going on, in a line, for the log.
    pub fn status(&self) -> String {
        let (book, place) = (&self.work.book, self.work.place);
        let name = book.sheet(self.sheet()).map_or("", |sheet| &sheet.name);
        let mut text = format!("SHEET={} AT={} SELECTED={} SHOWN={} TYPED={}", name, area_name(Area::cell(place.cursor)), area_name(place.area()), book.shown(place.cursor).0, book.typed_text(place.cursor));
        let (done, undone) = self.work.steps();
        text += &format!(" UNDO={}/{}{}", done, undone, if self.work.modified() { " CHANGED" } else { "" });
        let look = self.look_in_words(&book.style(place.cursor).face);
        if !look.is_empty() { text += &format!(" LOOK={}", look); }
        let dress = Dresser::new(book, Area::cell(place.cursor), self.work.version, &mut self.dresses.borrow_mut()).at(place.cursor);
        let own = &book.style(place.cursor).face;
        if let Cow::Owned(look) = worn(own, &dress) { text += &format!(" WORN={}", self.look_in_words(&look)); }
        if let Some((from, to, ink)) = dress.bar { text += &format!(" BAR={}-{}% {}", (from * 100.0) as u32, (to * 100.0) as u32, colour_name(ink)); }
        if let Some((sign, _)) = dress.sign { text += &format!(" SIGN={}", sign); }
        if let Some((shown, rows)) = self.work.filtered() { text += &format!(" ROWS={}/{}", shown, rows); }
        if !self.file.path.is_empty() { text += &format!(" FILE={}", self.file.path); }
        if let Some(entry) = &self.entry { text += &format!(" ENTRY={}", entry.text()); }
        if let Some(dialog) = &self.dialog { text += match dialog { Dialog::Help => " DIALOG=HELP", Dialog::Form(Asked::SaveAs, _) => " DIALOG=SAVEAS", Dialog::Form(..) => " DIALOG=FORM", Dialog::Rules(_) => " DIALOG=RULES", Dialog::Conditions(_) => " DIALOG=CONDITIONS", Dialog::Charts(_) => " DIALOG=CHARTS", Dialog::Chart(_) => " DIALOG=CHART", Dialog::Formats(..) => " DIALOG=FORMATS", Dialog::Names(_) => " DIALOG=NAMES", Dialog::Remove(_) => " DIALOG=REMOVE", Dialog::Choose(_) => " DIALOG=OPEN", Dialog::Sieve(_) => " DIALOG=FILTER", Dialog::Text(_) => " DIALOG=TEXT", Dialog::Kept(..) => " DIALOG=KEPT", Dialog::NotSaved(..) => " DIALOG=NOTSAVED", Dialog::Changed(..) => " DIALOG=CHANGED", Dialog::Unsaved(_) => " DIALOG=UNSAVED", Dialog::Over(..) => " DIALOG=EXISTS", Dialog::Loses(..) => " DIALOG=LOSES", Dialog::Left => " DIALOG=LEFT" }; }
        if let Some((good, notice)) = &self.notice { text += &format!(" {}={}", if *good { "SAID" } else { "WRONG" }, notice); }
        text
    }

    // --- Typing ---

    // The cell's text to be changed, or a new one.
    fn begin(&mut self, text: &str, inside: bool) { self.entry = Some(Entry::new(text, inside)); self.follow = true; }
    fn edit(&mut self) { let text = self.work.book.typed_text(self.work.place.cursor); self.work.place = Place::at(self.work.place.cursor); self.begin(&text, true); }

    // The cell takes what was typed; false if it cannot.
    fn commit(&mut self, all: bool) -> bool {
        let Some(mut entry) = self.entry.take() else { return true };
        let text = entry.text();
        if !all && text == self.work.book.typed_text(self.work.place.cursor) { self.back_home(); return true; }
        let mut result = self.work.enter(&text, all);
        // Parentheses left open at the end are closed.
        for closed in 1..=8 { if result.is_err_and(|wrong| wrong.why.starts_with("a ( without")) { result = self.work.enter(&format!("{}{}", text, ")".repeat(closed)), all); } }
        match result {
            Ok(()) => { self.back_home(); true }
            Err(wrong) => {
                self.say(false, wrong.why);
                entry.cursor = wrong.at.min(text.chars().count());
                (entry.inside, entry.pointed) = (true, None);
                self.entry = Some(entry);
                self.back_home();
                false
            }
        }
    }
    // From the sheet a formula pointed into, to its own.
    fn back_home(&mut self) { if self.over.is_some() { let sheet = self.work.place.cursor.sheet; self.views.insert(self.sheet(), (self.top, Place::at(At { sheet: self.sheet(), column: self.top.0, row: self.top.1 }))); self.over = None; if let Some(((column, row), _)) = self.views.get(&sheet) { self.top = (*column, *row); } } self.follow = true; }

    // The cells from one to another go into the formula being typed.
    fn point(&mut self, from: At, to: At) {
        let home = self.work.place.cursor.sheet;
        let sheet = if from.sheet == home { String::new() } else { self.work.book.sheet(from.sheet).map_or(String::new(), |sheet| sheet_prefix(&sheet.name)) };
        if let Some(entry) = &mut self.entry { entry.point(from, to, &sheet); }
        self.follow = true;
    }

    fn entry_key(&mut self, key: Key) -> Outcome {
        let comma = self.work.book.locale.comma;
        let sheet = self.sheet();
        let Some(entry) = &mut self.entry else { return Outcome::Ignored };
        match key.code() {
            Code::Esc => { self.entry = None; self.back_home(); }
            Code::Enter => { let all = key.alt() || key.ctrl(); if self.commit(all) && !all { self.on(key); } }
            Code::Tab if !key.shift() && entry.complete() => {}
            Code::Tab => { if self.commit(false) { self.on(key); } }
            Code::F(1) => self.dialog = Some(Dialog::Help),
            Code::F(2) => entry.inside = !entry.inside,
            Code::F(4) => { entry.fix(); }
            Code::F(6) => self.next_sheet(key.shift()),
            Code::PageUp | Code::PageDown if key.ctrl() => { let back = key.code() == Code::PageUp; self.next_sheet(back); }
            Code::Char if key.ctrl() && key.letter() == Some('v') => return Outcome::Paste,
            // The cell takes what was typed first.
            Code::F(3 | 9 | 10) => if self.commit(false) { return self.key(key); },
            Code::Char if key.ctrl() && matches!(key.letter(), Some('s' | 'o')) => if self.commit(false) { return self.key(key); },
            Code::Up | Code::Down | Code::Left | Code::Right | Code::Home | Code::End | Code::PageUp | Code::PageDown if !entry.inside => {
                if entry.may_point(comma) {
                    let pointed = entry.pointed.filter(|pointed| pointed.to.sheet == sheet);
                    let from = pointed.map_or(if self.over.is_some() { At { sheet, column: self.top.0, row: self.top.1 } } else { self.work.place.cursor }, |pointed| pointed.to);
                    // On another sheet the first key points at the first cell seen there.
                    let to = if pointed.is_none() && self.over.is_some() { Some(from) } else { self.goes(key, from) };
                    if let Some(to) = to { self.point(if key.shift() { pointed.map_or(from, |pointed| pointed.from) } else { to }, to); }
                } else if self.commit(false) { self.began = None; return self.key(key); }
            }
            _ => if !entry.key(key) { return Outcome::Ignored; },
        }
        Outcome::Redraw
    }

    // --- Copies ---

    fn copy(&mut self, cut: bool) -> Outcome {
        let clip = match self.work.clip(cut) { Ok(clip) => clip, Err(why) => { self.say(false, why); return Outcome::Redraw; } };
        let text = self.work.copied_text(crate::CLIPBOARD);
        self.say(true, format!("{} {}: Ctrl+V pastes, Esc forgets{}", if cut { "Cut" } else { "Copied" }, area_name(clip.area), if self.system && text.is_none() { "; too much for the clipboard, so here only" } else { "" }));
        self.clip = Some(clip);
        self.clip_text = text.clone();
        match text { Some(text) if self.system => Outcome::Copy(text), _ => Outcome::Redraw }
    }
    /// The clipboard's text; none where it did not answer. The cells copied here, if it is theirs.
    pub fn pasted(&mut self, text: Option<&str>) {
        if let Some(entry) = &mut self.entry { if let Some(line) = text.or(self.clip_text.as_deref()).and_then(|text| text.lines().next()) { entry.insert(line); } return; }
        let own = self.clip.is_some() && (text.is_none() || self.clip_text.is_none() || text == self.clip_text.as_deref());
        match text { Some(text) if !own => { let done = self.work.paste_text(text); self.told(done); self.follow = true; } _ => self.paste_own(What::All) }
    }
    fn paste_own(&mut self, what: What) {
        let Some(clip) = self.clip.take() else { return self.say(false, "nothing was copied") };
        let mut clip = clip;
        if what != What::All { clip.cut = false; }
        let done = self.work.paste(&clip, what);
        // Cells that were cut are pasted once.
        if !clip.cut || done.is_err() { self.clip = Some(clip); }
        self.told(done);
        self.follow = true;
    }

    // --- Commands ---

    fn ask(&mut self, asked: Asked) {
        let place = self.work.place;
        let sheet = self.work.book.sheet(place.cursor.sheet).map_or("", |sheet| &sheet.name);
        let form = match asked {
            Asked::SaveAs => Form::new("Save as").text("The file: .ods or .xlsx for the whole book, .csv or .tsv for a sheet:", &if self.file.path.is_empty() { join(&self.root, "book.ods") } else { self.file.path.clone() }),
            Asked::Sort(table, cells) => {
                let names = self.work.has_names(table);
                let columns: Vec<String> = (table.columns.0..=table.columns.1).map(|column| { let first = single(&self.work.book.shown(At { sheet: table.sheet, column, row: table.rows.0 }).0); if first.is_empty() { column_name(column) } else { format!("{}  {}", column_name(column), first) } }).collect();
                let others: Vec<String> = core::iter::once(String::from("no other column")).chain(columns.iter().cloned()).collect();
                let form = Form::new("Sort").note(format!("The rows of {}", area_name(table))).pick("By", columns, (place.cursor.column.clamp(table.columns.0, table.columns.1) - table.columns.0) as usize).tick("The largest first", false).pick("Then by", others.clone(), 0).tick("The largest first", false).pick("Then by", others, 0).tick("The largest first", false).tick("The first row has the columns' names and stays", names);
                if cells.is_some() { form.tick("Only the selected cells, not their whole rows", false) } else { form }
            }
            Asked::Goto => Form::new("Go to").text("A cell, cells or a name (B7, C2:D9, Sheet2!A1):", ""),
            Asked::Look(ref face) => {
                let form = Form::new(format!("Look of {}", self.selected_name())).tick("Bold", face.bold).tick("Italic", face.slanted).pick("Place:", SIDES.iter().map(|(name, _)| String::from(*name)).collect(), SIDES.iter().position(|(_, side)| *side == face.side).unwrap_or(0));
                colour_field(colour_field(form, "Letters:", face.ink, "as usual"), "Behind them:", face.ground, "nothing")
            }
            Asked::Lines => {
                let names = |names: &mut dyn Iterator<Item = &'static str>| names.map(String::from).collect::<Vec<String>>();
                let kinds = names(&mut LINES_OFFERED.iter().map(|(name, _)| *name).chain(["no line"]));
                Form::new(format!("Lines of {}", self.selected_name())).pick("Where:", names(&mut PLACES.iter().map(|(name, _)| *name)), self.lined[0]).pick("The line:", kinds, self.lined[1]).pick("Its colour:", names(&mut COLOURS.iter().map(|(name, _)| *name)), self.lined[2])
            }
            Asked::Rule(index, area, which) => ruling::form(which, index.and_then(|index| self.look().rules.get(index).cloned()).as_deref(), area, &self.work.book, colour_field),
            Asked::Chart(ref chart, new) => charting::form(chart, new, place.cursor.sheet, &self.work.book),
            Asked::Width => Form::new("Column width").text("Characters, from 1 to 200:", &format!("{}", self.look().width(place.cursor.column))),
            Asked::NewSheet => Form::new("New sheet").text("Its name:", &self.work.free_name()),
            Asked::SheetName => Form::new("The sheet's name").text("Its name:", sheet),
            Asked::Name => Form::new("A name for formulas").text("The name of the selected cells:", ""),
            Asked::Find => Form::new("Find").text("Text:", &self.find.text).tick("Capital letters are others than small ones", self.find.case).tick("The cell has nothing else", self.find.whole).tick("In formulas, not in what they give", self.find.typed),
            Asked::Replace => Form::new("Replace").text("Text:", &self.find.text).text("With:", &self.with).tick("Capital letters are others than small ones", self.find.case).tick("The cell has nothing else", self.find.whole),
        };
        self.dialog = Some(Dialog::Form(asked, form));
    }

    // What a form asked for; what it cannot take stays in it.
    fn answer(&mut self, asked: Asked, mut form: Form) -> Outcome {
        let typed = String::from(form.typed(0));
        let done: Done = match asked {
            Asked::SaveAs => return self.save_as(form),
            Asked::Sort(table, cells) => {
                let area = if form.ticked(7) { cells.unwrap_or(table) } else { table };
                let mut by: Vec<By> = Vec::new();
                // The second and the third choice begin with none.
                for (index, none) in [(0, 0), (2, 1), (4, 1)] { if let Some(column) = form.picked(index).checked_sub(none) { let column = table.columns.0 + column as u32; if by.iter().all(|by| by.column != column) { by.push(By { column, down: form.ticked(index + 1) }); } } }
                if by.iter().any(|by| by.column < area.columns.0 || by.column > area.columns.1) { Err("it is sorted by a column that is not among the cells") } else { self.sort(area, form.ticked(6), &by) }
            }
            Asked::Goto => {
                let at = At { sheet: self.sheet(), ..self.work.place.cursor };
                match read_range(&typed, at, &self.work.book).or_else(|| self.work.book.named(typed.trim()).ok()) {
                    Some(area) => { self.show_sheet(area.sheet); self.select(area); Ok(()) }
                    None if typed.trim().is_empty() => Ok(()),
                    None => Err("neither a cell nor a name"),
                }
            }
            Asked::Look(ref was) => {
                // Only what was changed: the cells may look in many ways.
                let new = looked(was, &form);
                if new == *was { Ok(()) } else {
                    self.work.face(|face| {
                        if new.bold != was.bold { face.bold = new.bold; }
                        if new.slanted != was.slanted { face.slanted = new.slanted; }
                        if new.side != was.side { face.side = new.side; }
                        if new.ink != was.ink { face.ink = new.ink; }
                        if new.ground != was.ground { face.ground = new.ground; }
                    })
                }
            }
            Asked::Lines => {
                // The next cells are offered the same.
                self.lined = [form.picked(0), form.picked(1), form.picked(2)];
                let line = LINES_OFFERED.get(self.lined[1]).map(|(_, line)| format!("{} #{:06x}", line, COLOURS[self.lined[2]].1));
                self.work.lines(PLACES[self.lined[0]].1, line.as_deref())
            }
            Asked::Rule(index, area, which) => {
                let was = index.and_then(|index| self.work.look().rules.get(index).cloned());
                match self.ruled(which, &form, was.as_deref(), area) {
                    Ok(rule) => {
                        let mut rules = self.work.look().rules.clone();
                        match (index, rule) { (Some(index), Some(rule)) => rules[index] = Rc::new(rule), (Some(index), None) => { rules.remove(index); } (None, Some(rule)) => rules.insert(0, Rc::new(rule)), (None, None) => {} }
                        self.set_rules(rules)
                    }
                    Err(why) => Err(why),
                }
            }
            Asked::Chart(ref was, new) => match charting::made(&form, was, new, self.work.place.cursor.sheet, &self.work.book) {
                Ok(chart) => {
                    let (id, chart) = (chart.id, Rc::new(chart));
                    if new || chart != *was { self.work.relook("a chart", |look| match look.charts.iter_mut().find(|chart| chart.id == id) { Some(old) => *old = chart, None => look.charts.push(chart) }); }
                    self.follow = true;
                    return Outcome::Chart(id);
                }
                Err(why) => Err(why),
            },
            Asked::Width => match typed.trim().parse::<u16>() {
                Ok(width @ 1..=200) => { let columns = self.columns_selected(); self.work.relook("a column's width", |look| for column in columns { set_width(look, column, width); }); Ok(()) }
                _ => Err("a number from 1 to 200"),
            },
            Asked::NewSheet => { self.views.insert(self.sheet(), (self.top, self.work.place)); let done = self.work.add_sheet(typed.trim()); if done.is_ok() { self.top = (0, 0); } done }
            Asked::SheetName => self.work.rename_sheet(typed.trim()),
            Asked::Name => self.work.name(typed.trim(), true),
            Asked::Find => {
                self.find = Find { text: typed, case: form.ticked(1), whole: form.ticked(2), typed: form.ticked(3) };
                self.search(false);
                Ok(())
            }
            Asked::Replace => {
                self.find = Find { text: typed, case: form.ticked(2), whole: form.ticked(3), typed: true };
                self.with = String::from(form.typed(1));
                if !self.find.text.is_empty() {
                    let with = self.with.clone();
                    let (count, wrong) = self.work.replace(&self.find.clone(), &with);
                    let more = if wrong > 0 { format!("; {} left as they were, no formula would be there", wrong) } else { String::new() };
                    self.say(count > 0, if count > 0 || wrong > 0 { format!("Replaced in {} cells{}", count, more) } else { String::from("Not found") });
                }
                Ok(())
            }
        };
        self.follow = true;
        if let Err(why) = done { form.wrong = Some(String::from(why)); self.dialog = Some(Dialog::Form(asked, form)); }
        Outcome::Redraw
    }

    fn search(&mut self, back: bool) {
        if self.find.text.is_empty() { return self.ask(Asked::Find); }
        match self.work.find(&self.find, back) { Some(at) => self.go(at, false), None => self.say(false, format!("Not found: {}", self.find.text)) }
    }

    fn select(&mut self, area: Area) {
        let whole = match (area.columns == (0, COLUMNS - 1), area.rows == (0, ROWS - 1)) { (true, true) => Whole::All, (false, true) => Whole::Columns, (true, false) => Whole::Rows, _ => Whole::No };
        let corner = |column: u32, row: u32| At { sheet: area.sheet, column, row };
        // Of whole columns the cursor is in the row it was in.
        let (first, last) = match whole {
            Whole::No => (corner(area.columns.0, area.rows.0), corner(area.columns.1, area.rows.1)),
            Whole::Columns => (corner(area.columns.0, self.top.1), corner(area.columns.1, self.top.1)),
            Whole::Rows => (corner(self.top.0, area.rows.0), corner(self.top.0, area.rows.1)),
            Whole::All => (self.work.place.cursor, self.work.place.cursor),
        };
        self.work.place = Place { cursor: first, anchor: (first != last || whole != Whole::No).then_some(last), whole };
        self.follow = true;
    }
    fn sort(&mut self, area: Area, names: bool, by: &[By]) -> Done {
        let rows = self.work.sort(area, names, by)?;
        let columns: Vec<String> = by.iter().map(|by| format!("{}{}", column_name(by.column), if by.down { ", the largest first" } else { "" })).collect();
        self.say(true, format!("{} rows of {} are in order by {}", rows, area_name(area), columns.join(", then ")));
        Ok(())
    }
    // By the cursor's column at once.
    fn sort_by(&mut self, down: bool) -> Done { let (table, _) = self.work.table(); let names = self.work.has_names(table); self.sort(table, names, &[By { column: self.work.place.cursor.column, down }]) }
    // Says how much of the table is seen; the cursor leaves a row that is not.
    fn sifted(&mut self) {
        self.step_out();
        if let Some((shown, rows)) = self.work.filtered() { self.say(true, format!("{} of {} rows are shown", shown, rows)); }
    }
    // The dialog for a column of the filter's table; without a filter, one is put on first.
    fn sieve(&mut self, column: u32) -> Done {
        if self.work.filtered().is_none() { self.work.filter_on()?; }
        let sheet = self.sheet();
        let look = self.work.look();
        let Some(filter) = &look.filter else { return Ok(()) };
        if column < filter.columns.0 || column > filter.columns.1 { return Err("this column is not in the filter's table"); }
        let name = single(&self.work.book.shown(At { sheet, column, row: filter.rows.0 }).0);
        let title = if name.is_empty() { format!("Column {}", column_name(column)) } else { name.chars().take(40).collect() };
        self.dialog = Some(Dialog::Sieve(Box::new(Sieve::new(column, title, self.work.book.texts_of(sheet, column, sieve::MOST), filter.tests.get(&column), self.work.book.locale))));
        Ok(())
    }
    fn sieve_done(&mut self, sieve: Box<Sieve>, chosen: sieve::Chosen) {
        match chosen { sieve::Chosen::Nothing => self.dialog = Some(Dialog::Sieve(sieve)), sieve::Chosen::Cancel => {} sieve::Chosen::Test(test) => { self.work.filter_by(sieve.column, test); self.sifted(); } }
    }
    // At most as many as there is something to say about: a whole row selected is no sixteen thousand widths.
    fn columns_selected(&self) -> Vec<u32> {
        let area = self.work.place.area();
        let used = self.work.book.sheet(area.sheet).map_or(0, |sheet| sheet.used().0);
        (area.columns.0..=if self.work.place.whole == Whole::No || self.work.place.whole == Whole::Columns { area.columns.1 } else { area.columns.1.min(used.max(self.work.place.cursor.column + 1) - 1) }).collect()
    }

    fn command(&mut self, menu: usize, item: usize) -> Outcome {
        let area = self.work.place.area();
        let done: Done = match (menu, item) {
            (0, 0) => return self.then(Then::New),
            (0, 1) => return Outcome::List(String::from(if self.file.path.is_empty() { &self.root } else { parent(&self.file.path) })),
            (0, 2) => { self.then = Then::Stay; return self.save(); }
            (0, 3) => { self.then = Then::Stay; self.ask(Asked::SaveAs); Ok(()) }
            (0, 4) => { if self.file.left.is_empty() && self.kept().is_empty() { self.say(true, "The book has all of its file"); } else { self.dialog = Some(Dialog::Left); } Ok(()) }
            (0, 5) => { if !matches!(self.file.kind, Kind::Text(_)) || self.file.path.is_empty() { Err("only a text, such as a .csv file, can be read another way") } else { return self.then(Then::Read); } }
            (0, 6) => { self.lists_kept(); Ok(()) }
            (0, _) => return self.then(Then::Quit),
            (1, 0) => { match self.work.undo() { Some(what) => self.say(true, format!("Undone: {}", what)), None => self.say(false, "nothing to undo") } self.follow = true; Ok(()) }
            (1, 1) => { match self.work.redo() { Some(what) => self.say(true, format!("Done again: {}", what)), None => self.say(false, "nothing to do again") } self.follow = true; Ok(()) }
            (1, 2) => return self.copy(true),
            (1, 3) => return self.copy(false),
            (1, 4) => { if self.system { return Outcome::Paste; } self.pasted(None); Ok(()) }
            (1, 5) => { self.paste_own(What::Values); Ok(()) }
            (1, 6) => { self.paste_own(What::Formats); Ok(()) }
            (1, 7) => { self.work.clear(); Ok(()) }
            (1, 8) => { self.select(Area { sheet: area.sheet, columns: (0, COLUMNS - 1), rows: (0, ROWS - 1) }); Ok(()) }
            (1, 9) => { self.ask(Asked::Find); Ok(()) }
            (1, 10) => { self.search(false); Ok(()) }
            (1, 11) => { self.ask(Asked::Replace); Ok(()) }
            (1, _) => { self.ask(Asked::Goto); Ok(()) }
            (2, 0) => self.work.shift(true, false),
            (2, 1) => self.work.shift(false, false),
            (2, 2) => self.work.shift(true, true),
            (2, 3) => self.work.shift(false, true),
            (2, 4) => self.work.fill(true),
            (2, 5) => self.work.fill(false),
            (2, 6) => self.work.series(true),
            (2, 7) => self.work.series(false),
            (2, 8) => { self.ask(Asked::Name); Ok(()) }
            (2, _) => { self.charts(); Ok(()) }
            (3, 0) => { self.ask(Asked::NewSheet); Ok(()) }
            (3, 1) => { self.ask(Asked::SheetName); Ok(()) }
            (3, 2) => { if self.work.book.sheets().len() > 1 { self.dialog = Some(Dialog::Remove(1)); Ok(()) } else { Err("a book has at least one sheet") } }
            (3, 3) => { self.work.move_sheet(false); Ok(()) }
            (3, 4) => { self.work.move_sheet(true); Ok(()) }
            (3, 5) => { self.next_sheet(false); Ok(()) }
            (3, 6) => { self.next_sheet(true); Ok(()) }
            (3, _) => { if self.work.book.names().next().is_some() { self.dialog = Some(Dialog::Names(ListState::default())); Ok(()) } else { Err("no cells have a name: Insert, Name for the cells") } }
            (4, 0) => {
                let format = self.work.book.style(self.work.place.cursor).format.clone();
                let mut list = ListState::default();
                if let Some(at) = FORMATS.iter().position(|other| **other == *format) { list.selected = at; }
                let own = if FORMATS.contains(&&*format) { "" } else { &*format };
                self.dialog = Some(Dialog::Formats(list, Form::new("").text("One of your own:", own)));
                Ok(())
            }
            (4, 1) => { self.ask(Asked::Look(self.work.book.style(self.work.place.cursor).face.clone())); Ok(()) }
            (4, 2) => { let bold = !self.work.book.style(self.work.place.cursor).face.bold; self.work.face(|face| face.bold = bold) }
            (4, 3) => { let slanted = !self.work.book.style(self.work.place.cursor).face.slanted; self.work.face(|face| face.slanted = slanted) }
            (4, 4) => { self.ask(Asked::Lines); Ok(()) }
            (4, 5) => { self.rules(); Ok(()) }
            (4, 6) => { self.ask(Asked::Width); Ok(()) }
            (4, 7) if self.work.place.whole == Whole::Rows || area.width() == COLUMNS => Err("all columns are selected"),
            (4, 7) => { let columns = self.columns_selected(); self.work.relook("hiding columns", |look| for column in columns { set_width(look, column, 0); }); self.step_out(); Ok(()) }
            (4, 8) if area.height() == ROWS => Err("all rows are selected"),
            (4, 8) if area.height() > crate::work::AT_ONCE as u32 => Err("too many rows at once"),
            (4, 8) => { self.work.relook("hiding rows", |look| look.hidden.extend(area.rows.0..=area.rows.1)); self.step_out(); Ok(()) }
            (4, 9) => { self.work.relook("showing what was hidden", |look| { look.hidden.retain(|&row| row < area.rows.0 || row > area.rows.1); look.widths.retain(|&column, width| *width != 0 || column < area.columns.0 || column > area.columns.1); }); Ok(()) }
            (4, _) => self.work.as_usual(),
            (5, 0) => { let (table, cells) = self.work.table(); if table.height() < 2 { Err("there is no table here to put in order") } else { self.ask(Asked::Sort(table, cells)); Ok(()) } }
            (5, 1) => self.sort_by(false),
            (5, 2) => self.sort_by(true),
            (5, 3) => { let done = self.work.filter_on(); if done.is_ok() { self.say(true, if self.work.filtered().is_some() { "Alt+Down: which rows are shown by this column" } else { "No filter: all rows are shown" }); } done }
            (5, 4) => self.sieve(self.work.place.cursor.column),
            (5, 5) if self.work.filtered().is_none() => Err("there is no filter on this sheet"),
            (5, 6) if self.work.filtered().is_none() => Err("there is no filter on this sheet"),
            (5, 5) => { self.work.filter_nothing(); self.sifted(); Ok(()) }
            (5, 6) => { self.work.filter_again(); self.sifted(); Ok(()) }
            (6, 0) => {
                let cursor = self.work.place.cursor;
                let (first, top) = (self.look().frozen, self.top);
                // Again, or in the first cell: nothing stays any more. What is scrolled away above does not stay either.
                let frozen = if first != (0, 0) { (0, 0) } else { (cursor.column, cursor.row) };
                if frozen.0 as usize > self.laid.columns.len() || frozen.1 as usize > self.laid.rows.len().saturating_sub(1) || top != (0, 0) && first == (0, 0) { self.say(false, "go to the sheet's start first: only what is on the screen can stay there"); return Outcome::Redraw; }
                self.work.relook("what stays on the screen", |look| look.frozen = frozen);
                self.top = (0, 0);
                Ok(())
            }
            (6, 1) => { self.formulas = !self.formulas; Ok(()) }
            (6, 2) => { let locale = &mut self.work.book.locale; locale.comma = !locale.comma; Ok(()) }
            (6, 3) => { self.ask_time = true; Ok(()) }
            _ => { self.dialog = Some(Dialog::Help); Ok(()) }
        };
        if matches!(menu, 1 | 2 | 4) { self.follow = true; }
        self.told(done);
        Outcome::Redraw
    }
    // --- Formats by conditions ---

    // The rule a form has: none if it is to be taken away.
    fn ruled(&self, which: Which, form: &Form, was: Option<&Rule>, area: Area) -> Result<Option<Rule>, &'static str> {
        let paint = ruling::painted(which, form, was, &self.work.book, |field, was| picked_colour(form, field, was));
        ruling::made(which, form, was, area, &self.work.book, paint)
    }
    fn set_rules(&mut self, rules: crate::rules::Rules) -> Done {
        if rules.iter().map(|rule| rule.areas.len()).sum::<usize>() > AREAS { return Err("too many cells apart from each other"); }
        self.work.relook("a format by a condition", |look| look.rules = rules);
        Ok(())
    }
    // The list of rules, with the first of those for the cursor's cell chosen.
    fn rules(&mut self) {
        let at = self.work.place.cursor;
        let mut list = ListState::default();
        list.selected = self.work.look().rules.iter().position(|rule| rule.has(at)).map_or(0, |index| index + 1);
        self.dialog = Some(Dialog::Rules(list));
    }
    fn rules_key(&mut self, mut list: ListState, key: Key) {
        let (count, height, chosen) = (self.work.look().rules.len(), self.list.h, list.selected);
        match (key.code(), chosen.checked_sub(1)) {
            (Code::Esc | Code::F(10), _) => return,
            (Code::Enter, None) => { self.dialog = Some(Dialog::Conditions(ListState::default())); return; }
            (Code::Enter, Some(index)) => {
                let which = self.work.look().rules.get(index).map(|rule| Which::of(&rule.kind));
                if let Some(which) = which { self.ask(Asked::Rule(Some(index), self.work.place.area(), which)); }
                return;
            }
            (Code::Delete, Some(index)) => { let mut rules = self.work.look().rules.clone(); rules.remove(index); let done = self.set_rules(rules); self.told(done); list.scroll(count, height); }
            // The first that goes for a cell is the one it looks by.
            (Code::Up, Some(index)) if key.alt() => if index > 0 { let mut rules = self.work.look().rules.clone(); rules.swap(index, index - 1); let done = self.set_rules(rules); self.told(done); list.select(chosen - 1, count + 1, height); },
            (Code::Down, Some(index)) if key.alt() => if index + 1 < count { let mut rules = self.work.look().rules.clone(); rules.swap(index, index + 1); let done = self.set_rules(rules); self.told(done); list.select(chosen + 1, count + 1, height); },
            _ => { list.key(key, count + 1, height); }
        }
        self.dialog = Some(Dialog::Rules(list));
    }

    // --- Charts ---

    // The sheet's charts, or the form for its first one.
    fn charts(&mut self) {
        if self.work.look().charts.is_empty() { self.new_chart(); return; }
        let mut list = ListState::default();
        list.selected = 1;
        self.dialog = Some(Dialog::Charts(list));
    }
    fn new_chart(&mut self) {
        if self.work.look().charts.len() >= CHARTS { return self.say(false, "too many charts are on this sheet"); }
        self.ask(Asked::Chart(Rc::new(charting::new(&self.work)), true));
    }
    fn charts_key(&mut self, mut list: ListState, key: Key) -> Outcome {
        let (count, height) = (self.work.look().charts.len(), self.list.h);
        let id = list.selected.checked_sub(1).and_then(|index| self.work.look().charts.get(index)).map(|chart| chart.id);
        match (key.code(), id) {
            (Code::Esc | Code::F(10), _) => return Outcome::Redraw,
            (Code::Enter, None) => { self.new_chart(); return Outcome::Redraw; }
            (Code::Enter, Some(id)) => return Outcome::Chart(id),
            (Code::F(2), Some(id)) => { self.change_chart(id); return Outcome::Redraw; }
            (Code::Delete, Some(id)) => { self.work.relook("taking a chart away", |look| look.charts.retain(|chart| chart.id != id)); list.scroll(count, height); if count == 1 { self.say(true, "Taken away. Ctrl+U brings it back"); return Outcome::Redraw; } }
            _ => { list.key(key, count + 1, height); }
        }
        self.dialog = Some(Dialog::Charts(list));
        Outcome::Redraw
    }
    fn change_chart(&mut self, id: u32) { if let Some(chart) = self.work.book.chart(id).map(|(_, chart)| chart.clone()) { self.ask(Asked::Chart(chart, false)); } }
    /// Shows a chart as text: it can have no window.
    pub fn show_chart(&mut self, id: u32) { if let Some((_, chart)) = self.work.book.chart(id) { self.dialog = Some(Dialog::Chart(Box::new(Shown::new(chart)))); } }

    // The cursor leaves a column or row that was hidden.
    fn step_out(&mut self) {
        let (look, area, mut at) = (self.look(), self.work.place.area(), self.work.place.cursor);
        if look.width(at.column) == 0 { at.column = self.stepped(&look, true, area.columns.1, 1); if look.width(at.column) == 0 { at.column = self.stepped(&look, true, area.columns.0, -1); } }
        if look.hides(at.row) { at.row = self.stepped(&look, false, area.rows.1, 1); if look.hides(at.row) { at.row = self.stepped(&look, false, area.rows.0, -1); } }
        self.go(at, false);
    }

    // --- Files ---

    // What of the cells' looks is not shown and yet kept.
    fn kept(&self) -> Vec<String> {
        let sheets = self.work.book.sheets().iter().filter_map(|&sheet| self.work.book.sheet(sheet));
        let charts = sheets.flat_map(|sheet| &sheet.look.charts).filter_map(|chart| Some((chart.called(), chart.kept.as_ref().filter(|kept| !kept.more.is_empty())?)));
        cell_styles::kept_in_words(self.work.book.styles().iter().map(|style| &style.face)).into_iter().map(String::from).chain(charts.map(|(name, kept)| format!("of the chart {}, in {} alone: {}", single(name), if kept.office { ".xlsx" } else { ".ods" }, kept.more.join(", ")))).collect()
    }

    /// What the book is called.
    fn title(&self) -> &str { if self.file.path.is_empty() { "a new book" } else { files::name_of(&self.file.path) } }

    // What is asked for; a changed book is saved or given up first.
    fn then(&mut self, then: Then) -> Outcome {
        if !self.work.modified() { return self.go_on(then); }
        self.then = then;
        self.dialog = Some(Dialog::Unsaved(0));
        Outcome::Redraw
    }
    /// Its window was closed (000-APP-0323): as F10, once what is open is put away. The question about a changed book stays.
    pub fn closes(&mut self) -> Outcome {
        if matches!((&self.dialog, &self.then), (Some(Dialog::Unsaved(_)), Then::Quit)) { return Outcome::Redraw; }
        // A list in a list goes with the second one.
        for _ in 0..8 { if self.waits() || self.menu.open { self.key(Key(keys::event(KEY_ESC, 0, 0))); } }
        (self.dialog, self.menu.open) = (None, false);
        // The cell takes what was typed first.
        if self.entry.is_some() && !self.commit(false) { return Outcome::Redraw; }
        self.then(Then::Quit)
    }
    /// Whether it waits for an answer.
    pub fn waits(&self) -> bool { self.dialog.is_some() }
    fn go_on(&mut self, then: Then) -> Outcome {
        match then {
            Then::Stay => {}
            Then::Quit => return Outcome::Quit,
            Then::Open(path) => return Outcome::Open(path),
            // It may have been saved as a file of another kind on the way.
            Then::Read => if let Kind::Text(_) = self.file.kind { return Outcome::Read(self.file.path.clone()); },
            Then::New => self.new_book(),
            Then::Kept(offer) => match self.takes(*offer) { Some(outcome) => return outcome, None => self.new_book() },
        }
        Outcome::Redraw
    }
    fn new_book(&mut self) {
        let locale = self.work.book.locale;
        let book = Book::new("Sheet1", locale);
        let at = At { sheet: book.sheets()[0], column: 0, row: 0 };
        self.opened(Opened { book, at, file: File::new("", locale), said: String::new() });
    }
    // One chosen among all that was not saved; it may be of the book that is here.
    fn take_up(&mut self, offer: Offer) -> Outcome {
        if same(&offer.head.path, &self.file.path) && !self.work.modified() { self.dialog = Some(Dialog::Kept(offer, 0)); return Outcome::Redraw; }
        self.then(Then::Kept(Box::new(offer)))
    }

    fn save(&mut self) -> Outcome {
        if self.file.path.is_empty() || self.file.read_only { self.ask(Asked::SaveAs); return Outcome::Redraw; }
        self.save_to(self.file.path.clone(), self.file.kind)
    }
    // A file of another name that does not hold the whole book is a copy: the book stays with its own.
    fn save_to(&mut self, path: String, kind: Kind) -> Outcome {
        let own = !self.file.path.is_empty() && same(&path, &self.file.path);
        let mut lost = files::lost(&self.work.book, self.sheet(), kind);
        let copy = !own && !lost.is_empty();
        if own { lost.extend(self.file.left_in_words()); if lost.len() <= self.file.agreed { lost.clear(); } }
        self.saving = Some((path.clone(), kind, copy));
        if lost.is_empty() { return Outcome::Save { path, sure: own }; }
        self.dialog = Some(Dialog::Loses(path, lost, 0));
        Outcome::Redraw
    }
    // The name typed for the book's file.
    fn save_as(&mut self, mut form: Form) -> Outcome {
        let typed = form.typed(0).trim();
        if typed.is_empty() { self.then = Then::Stay; return Outcome::Redraw; }
        let dir = if self.file.path.is_empty() { &self.root } else { parent(&self.file.path) };
        let mut path = if typed.contains([':', '/']) { String::from(typed) } else { join(dir, typed) };
        let name = files::name_of(&path);
        if !name.is_empty() && !name.contains('.') { path.push_str(".ods"); }
        match if same(&path, &self.file.path) { Some(self.file.kind) } else { files::kind_of(&path, self.work.book.locale) } {
            Some(kind) => self.save_to(path, kind),
            None => { form.wrong = Some(String::from("the name ends with .ods, .xlsx, .csv or .tsv")); self.dialog = Some(Dialog::Form(Asked::SaveAs, form)); Outcome::Redraw }
        }
    }

    /// What is written for [`Outcome::Save`]; `when`: the time now.
    pub fn bytes(&self, when: Option<((u32, u32, u32), u32)>) -> Vec<u8> {
        files::write(&self.work.book, self.work.place.cursor, self.saving.as_ref().map_or(self.file.kind, |(_, kind, _)| *kind), when)
    }
    /// There is such a file already, and it was not said that it may go.
    pub fn exists(&mut self, path: String) { self.dialog = Some(Dialog::Over(path, 1)); }
    /// Whether the file `path`, as it is `now` on the disk, is asked about before it is written over: it is another one, or
    /// another program changed it since it was read here.
    pub fn asks_first(&mut self, path: &str, sure: bool, now: Option<Stamp>) -> bool {
        if !sure {
            let there = now.flatten().is_some();
            if there { self.exists(String::from(path)); }
            return there;
        }
        let changed = same(path, &self.file.path) && matches!((self.file.stamp, now), (Some(known), Some(now)) if known != now);
        if changed { (self.file.stamp, self.dialog) = (now, Some(Dialog::Changed(String::from(path), 1))); }
        changed
    }
    /// The file was written, of so many bytes, or not.
    pub fn saved(&mut self, result: Result<usize, String>) -> Outcome {
        let then = core::mem::replace(&mut self.then, Then::Stay);
        let Some((path, kind, copy)) = self.saving.take() else { return Outcome::Redraw };
        let bytes = match result { Ok(bytes) => bytes, Err(why) => { self.say(false, format!("Not saved: {}", why)); return Outcome::Redraw; } };
        if copy {
            let own = if self.file.path.is_empty() { String::from("in no file yet") } else { format!("in {}", self.title()) };
            self.say(true, format!("A copy in {}: {} bytes. The book itself is {}", files::name_of(&path), bytes, own));
        } else {
            self.work.mark_saved();
            // A text is in UTF-8 now.
            let reading = match kind { Kind::Text(manner) => Reading { separator: Some(manner.separator), comma: Some(manner.comma), charset: Some(Charset::Utf8), ..self.file.reading }, _ => Reading::default() };
            self.file = File { path, kind, left: Vec::new(), read_only: false, agreed: files::lost(&self.work.book, self.sheet(), kind).len(), stamp: None, reading };
            self.say(true, format!("Saved {} bytes", bytes));
        }
        self.go_on(then)
    }

    /// The names in the directory `dir`, asked for with [`Outcome::List`].
    pub fn listed(&mut self, dir: &str, names: Vec<Name>) { self.dialog = Some(Dialog::Choose(Chooser::new(dir, &self.root, names))); }
    // What the chooser asked for.
    fn chosen(&mut self, chosen: Chosen) -> Outcome {
        match chosen { Chosen::List(dir) => Outcome::List(dir), Chosen::Open(path) => self.then(Then::Open(path)), Chosen::Nothing | Chosen::Cancel => Outcome::Redraw }
    }

    /// How the text the book is from was read.
    pub fn reading(&self) -> Reading { self.file.reading }
    /// The first rows of that text, asked for with [`Outcome::Read`]: another way is asked for.
    pub fn text(&mut self, first: Result<Parsed, String>) { self.dialog = Some(Dialog::Text(Box::new(TextForm::new(first, self.file.reading, self.work.book.locale)))); }
    /// The same read as the dialog says now, asked for with [`Outcome::First`].
    pub fn first(&mut self, first: Result<Parsed, String>) { if let Some(Dialog::Text(form)) = &mut self.dialog { form.show(first); } }
    /// Whether it is still being asked, and that text needed.
    pub fn asks_how(&self) -> bool { matches!(self.dialog, Some(Dialog::Text(_))) }

    /// Another book is shown, with nothing to undo.
    pub fn opened(&mut self, opened: Opened) {
        let Opened { book, at, file, said } = opened;
        self.work = Work::new(book);
        self.work.place = Place::at(at);
        self.file = file;
        self.shows_another();
        if !said.is_empty() { self.say(true, said); }
        self.begins_keeping();
    }
    // Nothing of how another book was shown holds any more.
    pub(crate) fn shows_another(&mut self) {
        self.views.clear();
        (self.top, self.follow, self.ask_time) = ((0, 0), true, true);
        (self.entry, self.over, self.began, self.dialog, self.notice) = (None, None, None, None, None);
        // The cells kept are of the other book; their text is the clipboard's.
        (self.clip, self.clip_text, self.widened, self.totals) = (None, None, None, None);
        self.dresses = RefCell::default();
        (self.drag, self.then, self.saving) = (Drag::No, Then::Stay, None);
    }

    // --- Keys ---

    pub fn key(&mut self, key: Key) -> Outcome {
        if self.dialog.is_some() { return self.dialog_key(key); }
        if self.menu.open {
            if key.code() == Code::F(10) { self.menu.open = false; return self.then(Then::Quit); }
            if let MenuAction::Chosen(menu, item) = self.menu.key(key) { return self.command(menu, item); }
            return Outcome::Redraw;
        }
        self.notice = None;
        if self.entry.is_some() { return self.entry_key(key); }
        let (shift, ctrl, alt) = (key.shift(), key.ctrl(), key.alt());
        if !matches!(key.code(), Code::Tab | Code::Enter | Code::Char) { self.began = None; }
        if alt && key.code() == Code::Down { return self.command(5, 4); }
        if let Some(to) = self.goes(key, self.work.place.cursor) { if !shift { self.work.place.whole = Whole::No; } self.go(to, shift); return Outcome::Redraw; }
        match key.code() {
            Code::PageUp => self.next_sheet(true),
            Code::PageDown => self.next_sheet(false),
            Code::Enter | Code::Tab => self.on(key),
            Code::Backspace if alt => return self.command(1, 0),
            Code::Backspace => { self.work.place = Place::at(self.work.place.cursor); self.begin("", false); }
            Code::Delete => return self.command(1, 7),
            Code::Esc => { if self.clip.take().is_none() { self.work.place = Place::at(self.work.place.cursor); } self.clip_text = None; }
            Code::F(1) => self.dialog = Some(Dialog::Help),
            Code::F(2) => self.edit(),
            Code::F(3) => return self.command(0, 1),
            Code::F(4) => return self.command(0, if shift { 3 } else { 2 }),
            Code::F(5) if shift => return self.command(2, 9),
            Code::F(5) => return self.command(1, 12),
            Code::F(6) => self.next_sheet(shift),
            Code::F(7) => return if ctrl { self.command(1, 11) } else if shift || alt { self.search(alt); Outcome::Redraw } else { self.command(1, 9) },
            Code::F(8) => return self.command(4, shift as usize),
            Code::F(9) if shift => return self.command(6, 3),
            Code::F(9) => { self.menu.open = true; self.menu.menu = 0; self.menu.item = 0; }
            Code::F(10) => return self.then(Then::Quit),
            Code::F(11) => return self.command(2, 9),
            Code::Char if ctrl => {
                return match key.letter() {
                    Some('c') => self.command(1, 3), Some('x') => self.command(1, 2), Some('v') => self.command(1, 4), Some('u') => self.command(1, 0), Some('y') => self.command(1, 1),
                    Some('o') => self.command(0, 1), Some('s') => self.command(0, 2), Some('a') => self.command(1, 8), Some('d') => self.command(2, 4), Some('r') => self.command(2, 5), Some('l') => self.command(5, 3), Some('b') => self.command(4, 2),
                    Some(' ') => { let area = self.work.place.area(); self.select(Area { rows: (0, ROWS - 1), ..area }); Outcome::Redraw }
                    _ => Outcome::Ignored,
                };
            }
            Code::Char if alt => return match key.letter() { Some('d') => self.command(2, 6), Some('r') => self.command(2, 7), _ => Outcome::Ignored },
            Code::Char if shift && key.char() == Some(' ') => { let area = self.work.place.area(); self.select(Area { columns: (0, COLUMNS - 1), ..area }); }
            Code::Char => match key.text() { Some(c) => { self.begin("", false); if let Some(entry) = &mut self.entry { entry.insert(c.encode_utf8(&mut [0; 4])); } } None => return Outcome::Ignored },
            _ => return Outcome::Ignored,
        }
        Outcome::Redraw
    }

    fn dialog_key(&mut self, key: Key) -> Outcome {
        let height = self.list.h;
        match self.dialog.take() {
            None => return Outcome::Ignored,
            Some(Dialog::Help) => if !matches!(key.code(), Code::Esc | Code::Enter | Code::F(1) | Code::F(10)) { self.dialog = Some(Dialog::Help); },
            Some(Dialog::Form(asked, mut form)) => match form.key(key) { Told::Nothing => self.dialog = Some(Dialog::Form(asked, form)), Told::Cancel => self.then = Then::Stay, Told::Go => return self.answer(asked, form) },
            Some(Dialog::Formats(mut list, mut form)) => match key.code() {
                Code::Up | Code::Down | Code::PageUp | Code::PageDown => { list.key(key, FORMATS.len(), height); self.dialog = Some(Dialog::Formats(list, form)); }
                _ => match form.key(key) { Told::Nothing => self.dialog = Some(Dialog::Formats(list, form)), Told::Cancel => {} Told::Go => self.format(list, form) },
            },
            Some(Dialog::Names(mut list)) => {
                let names: Vec<String> = self.work.book.names().map(|(name, _)| String::from(name)).collect();
                let name = names.get(list.selected).cloned().unwrap_or_default();
                match key.code() {
                    Code::Esc | Code::F(10) => {}
                    Code::Enter => match self.work.book.named(&name) { Ok(area) => { self.show_sheet(area.sheet); self.select(area); } Err(_) => self.say(false, "its cells are gone") },
                    Code::Delete => { let done = self.work.name(&name, false); self.told(done); if names.len() > 1 { list.scroll(names.len() - 1, height); self.dialog = Some(Dialog::Names(list)); } }
                    _ => { list.key(key, names.len(), height); self.dialog = Some(Dialog::Names(list)); }
                }
            }
            Some(Dialog::Rules(list)) => self.rules_key(list, key),
            Some(Dialog::Charts(list)) => return self.charts_key(list, key),
            Some(Dialog::Chart(mut shown)) => {
                let page = height as i64 - 1;
                match key.code() {
                    Code::Esc | Code::Enter | Code::F(10) => return Outcome::Redraw,
                    Code::F(2) => { self.change_chart(shown.id); return Outcome::Redraw; }
                    Code::Up => shown.scroll(-1, height), Code::Down => shown.scroll(1, height), Code::PageUp => shown.scroll(-page, height), Code::PageDown => shown.scroll(page, height),
                    Code::Home => shown.top = 0, Code::End => shown.scroll(i32::MAX as i64, height),
                    _ => {}
                }
                self.dialog = Some(Dialog::Chart(shown));
            }
            Some(Dialog::Conditions(mut list)) => match key.code() {
                Code::Esc | Code::F(10) => self.rules(),
                Code::Enter => self.ask(Asked::Rule(None, self.work.place.area(), ruling::ALL[list.selected].1)),
                _ => { list.key(key, ruling::ALL.len(), height); self.dialog = Some(Dialog::Conditions(list)); }
            },
            Some(Dialog::Sieve(mut sieve)) => { let chosen = sieve.key(key); self.sieve_done(sieve, chosen); }
            Some(Dialog::Text(mut form)) => match form.key(key) {
                Told::Cancel => {}
                told => {
                    let outcome = match form.reading() { Ok(reading) if told == Told::Go => Outcome::ReadSo(reading), _ => form.next().map_or(Outcome::Redraw, Outcome::First) };
                    self.dialog = Some(Dialog::Text(form));
                    return outcome;
                }
            },
            Some(Dialog::Choose(mut chooser)) => match chooser.key(key) { Chosen::Nothing => self.dialog = Some(Dialog::Choose(chooser)), chosen => return self.chosen(chosen) },
            Some(Dialog::Kept(offer, mut selected)) => match buttons_key(key, &mut selected, 3) {
                Some(chosen) => self.answers_kept(offer, match chosen { Some(0) => Answer::Restore, Some(2) => Answer::Drop, _ => Answer::Later }),
                None => self.dialog = Some(Dialog::Kept(offer, selected)),
            },
            Some(Dialog::NotSaved(mut offers, mut list)) => match key.code() {
                Code::Enter => return self.take_up(offers.swap_remove(list.selected)),
                Code::Esc | Code::F(10) => {}
                _ => { list.key(key, offers.len(), height); self.dialog = Some(Dialog::NotSaved(offers, list)); }
            },
            Some(Dialog::Changed(path, mut selected)) => match buttons_key(key, &mut selected, 3) {
                Some(Some(0)) => return Outcome::Save { path, sure: true },
                Some(Some(1)) => self.ask(Asked::SaveAs),
                Some(_) => self.then = Then::Stay,
                None => self.dialog = Some(Dialog::Changed(path, selected)),
            },
            Some(Dialog::Unsaved(mut selected)) => match buttons_key(key, &mut selected, 3) {
                Some(Some(0)) => return self.save(),
                Some(Some(1)) => { let then = core::mem::replace(&mut self.then, Then::Stay); return self.go_on(then); }
                Some(_) => self.then = Then::Stay,
                None => self.dialog = Some(Dialog::Unsaved(selected)),
            },
            Some(Dialog::Over(path, mut selected)) => match buttons_key(key, &mut selected, 3) {
                Some(Some(0)) => return Outcome::Save { path, sure: true },
                Some(Some(1)) => self.ask(Asked::SaveAs),
                Some(_) => self.then = Then::Stay,
                None => self.dialog = Some(Dialog::Over(path, selected)),
            },
            Some(Dialog::Loses(path, lost, mut selected)) => match buttons_key(key, &mut selected, 3) {
                Some(Some(0)) => { let sure = same(&path, &self.file.path); return Outcome::Save { path, sure }; }
                Some(Some(1)) => self.ask(Asked::SaveAs),
                Some(_) => self.then = Then::Stay,
                None => self.dialog = Some(Dialog::Loses(path, lost, selected)),
            },
            Some(Dialog::Left) => if !matches!(key.code(), Code::Esc | Code::Enter | Code::F(10)) { self.dialog = Some(Dialog::Left); },
            Some(Dialog::Remove(mut selected)) => match buttons_key(key, &mut selected, 2) {
                Some(Some(0)) => { let sheet = self.sheet(); let done = self.work.remove_sheet(); if done.is_ok() { self.views.remove(&sheet); self.top = (0, 0); self.follow = true; } self.told(done); }
                Some(_) => {}
                None => self.dialog = Some(Dialog::Remove(selected)),
            },
        }
        Outcome::Redraw
    }
    fn format(&mut self, list: ListState, mut form: Form) {
        let own = String::from(form.typed(0));
        let format = if own.trim().is_empty() { FORMATS[list.selected] } else { &own };
        if let Err(why) = self.work.format(format) { form.wrong = Some(String::from(why)); self.dialog = Some(Dialog::Formats(list, form)); }
    }

    // --- The mouse ---

    /// The mouse at cell (x, y) of the screen last drawn; `wheel` goes up and down, `across` to the sides.
    pub fn pointer(&mut self, x: usize, y: usize, buttons: u8, wheel: i32, across: i32) -> Outcome {
        let held = buttons & POINTER_LEFT != 0;
        let pressed = held && self.buttons & POINTER_LEFT == 0;
        self.buttons = buttons;
        if !held {
            self.drag = Drag::No;
            // The whole drag of a column's edge is one step.
            if let Some((sheet, before)) = self.widened.take() { self.work.relooked("a column's width", sheet, before); }
        }
        if self.dialog.is_some() { return self.dialog_pointer(x, y, pressed, wheel); }
        if self.menu.open {
            let before = (self.menu.menu, self.menu.item);
            return match self.menu.pointer(x, y, 0, pressed) { Some(MenuAction::Chosen(menu, item)) => self.command(menu, item), Some(MenuAction::None) if (self.menu.menu, self.menu.item) == before => Outcome::Ignored, _ => Outcome::Redraw };
        }
        let (width, height) = self.size;
        if wheel != 0 || across != 0 {
            let look = self.look();
            let frozen = look.frozen;
            let by = if self.modifiers & crate::abi::MOD_SHIFT != 0 { (wheel, 0) } else { (across, wheel) };
            let top = (self.stepped(&look, true, self.top.0.max(frozen.0), by.0 as i64).max(frozen.0), self.stepped(&look, false, self.top.1.max(frozen.1), 3 * by.1 as i64).max(frozen.1));
            if top == self.top { return Outcome::Ignored; }
            (self.top, self.follow) = (top, false);
            return Outcome::Redraw;
        }
        if pressed && y + 1 == height { return Key::from_event(keys::event(KEY_F1 + fkey_at(width, x) - 1, 0, self.modifiers)).map_or(Outcome::Ignored, |key| self.key(key)); }
        if pressed && y + 2 == height {
            let Some(&(sheet, ..)) = self.laid.tabs.iter().find(|&&(_, from, to)| x >= from && x < to) else { return Outcome::Ignored };
            self.notice = None;
            match sheet { Some(sheet) => self.show_sheet(sheet), None if self.entry.is_none() => self.ask(Asked::NewSheet), None => {} }
            return Outcome::Redraw;
        }
        if pressed && y == 1 { if self.entry.is_none() { self.edit(); } return Outcome::Redraw; }
        self.on_sheet(x, y, pressed)
    }

    fn on_sheet(&mut self, x: usize, y: usize, pressed: bool) -> Outcome {
        let sheet = self.sheet();
        let laid = &self.laid;
        // Past the edge while dragging, the nearest cell; the sheet goes on under the mouse.
        let column = laid.columns.iter().rev().find(|&&(_, from, _)| x >= from).or(laid.columns.first()).map(|&(column, ..)| column);
        let row = laid.rows.iter().rev().find(|&&(_, at)| y >= at).or(laid.rows.first()).map(|&(row, _)| row);
        let (Some(column), Some(row)) = (column, row) else { return Outcome::Ignored };
        let at = At { sheet, column, row };
        if !pressed {
            let before = self.work.place;
            match self.drag {
                Drag::No => return Outcome::Ignored,
                Drag::Edge(column, from) => { let width = x.saturating_sub(from).clamp(1, 200) as u16; if self.look().width(column) == width { return Outcome::Ignored; } if let Some(sheet) = self.work.book.sheet_mut(sheet) { set_width(&mut sheet.look, column, width); } return Outcome::Redraw; }
                Drag::Point => { let Some(pointed) = self.entry.as_ref().and_then(|entry| entry.pointed) else { return Outcome::Ignored }; if pointed.to == at { return Outcome::Ignored; } self.point(pointed.from, at); return Outcome::Redraw; }
                Drag::Cells => self.go(at, true),
                Drag::Columns => self.work.place.cursor.column = column,
                Drag::Rows => self.work.place.cursor.row = row,
            }
            return if self.work.place == before { Outcome::Ignored } else { Outcome::Redraw };
        }
        self.notice = None;
        if y < 2 { return Outcome::Ignored; }
        let (on_top, on_side) = (y == 2, x < laid.side);
        // The line after a column's name: its width, and that of one hidden after it.
        if on_top && self.entry.is_none() {
            if let Some(&(column, from, _)) = laid.columns.iter().find(|&&(_, from, wide)| x == from + wide) {
                self.widened = Some((sheet, self.look()));
                self.drag = Drag::Edge(column, from);
                return Outcome::Ignored;
            }
        }
        if self.entry.is_some() {
            let comma = self.work.book.locale.comma;
            if self.entry.as_ref().is_some_and(|entry| entry.may_point(comma)) && !on_top && !on_side { self.drag = Drag::Point; self.point(at, at); return Outcome::Redraw; }
            if !self.commit(false) { return Outcome::Redraw; }
        }
        self.began = None;
        // The filter's sign at a column's name.
        if !on_top && !on_side && self.over.is_none() && self.look().filter.is_some_and(|filter| filter.rows.0 == row && (filter.columns.0..=filter.columns.1).contains(&column)) && self.laid.columns.iter().any(|&(at, from, wide)| at == column && x + 1 == from + wide) {
            self.go(at, false);
            return self.command(5, 4);
        }
        match (on_top, on_side) {
            (true, true) => return self.command(1, 8),
            (true, false) => { self.select(Area { sheet, columns: (column, column), rows: (0, ROWS - 1) }); self.follow = false; self.drag = Drag::Columns; }
            (false, true) => { self.select(Area { sheet, columns: (0, COLUMNS - 1), rows: (row, row) }); self.follow = false; self.drag = Drag::Rows; }
            _ if self.work.place == Place::at(at) => self.edit(),
            _ => { let select = self.modifiers & crate::abi::MOD_SHIFT != 0; self.go(at, select); self.drag = Drag::Cells; }
        }
        Outcome::Redraw
    }

    // The key a button of the dialog stands for, or the words at its foot (000-APP-0304).
    fn foot_key(&mut self, x: usize, y: usize) -> Option<Key> {
        let foot = self.foot;
        match self.dialog.as_mut()? {
            Dialog::Kept(_, selected) | Dialog::Changed(_, selected) | Dialog::Unsaved(selected) | Dialog::Over(_, selected) | Dialog::Loses(.., selected) | Dialog::Remove(selected) => foot.choose(x, y, selected),
            Dialog::Rules(_) => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_DELETE, 0), (KEY_UP, MOD_ALT), (KEY_DOWN, MOD_ALT)]),
            Dialog::Charts(_) => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_F1 + 1, 0), (KEY_DELETE, 0)]),
            Dialog::Chart(_) => foot.keyed(x, y, &[(KEY_F1 + 1, 0), (KEY_ESC, 0), (KEY_PAGE_DOWN, 0)]),
            Dialog::Names(_) => foot.keyed(x, y, &[(KEY_ENTER, 0), (KEY_DELETE, 0)]),
            _ => foot.answer(x, y),
        }
    }

    fn dialog_pointer(&mut self, x: usize, y: usize, pressed: bool, wheel: i32) -> Outcome {
        if let Some(key) = if pressed { self.foot_key(x, y) } else { None } { return self.dialog_key(key); }
        let (rows, names, rules, charts) = (self.list, self.work.book.names().count(), self.work.look().rules.len(), self.work.look().charts.len());
        let (list, len) = match &mut self.dialog {
            Some(Dialog::Form(_, form)) => return if pressed && form.press(x, y) { Outcome::Redraw } else { Outcome::Ignored },
            Some(Dialog::Sieve(sieve)) => return if sieve.pointer(x, y, pressed, wheel) { Outcome::Redraw } else { Outcome::Ignored },
            Some(Dialog::Text(form)) => return if pressed && form.press(x, y) { form.next().map_or(Outcome::Redraw, Outcome::First) } else { Outcome::Ignored },
            Some(Dialog::Help | Dialog::Left) if pressed => { self.dialog = None; return Outcome::Redraw; }
            Some(Dialog::Choose(chooser)) => {
                let Some(chosen) = chooser.pointer(x, y, pressed, wheel) else { return Outcome::Ignored };
                if chosen != Chosen::Nothing { self.dialog = None; }
                return self.chosen(chosen);
            }
            Some(Dialog::Formats(list, _)) => (list, FORMATS.len()),
            Some(Dialog::Names(list)) => (list, names),
            Some(Dialog::Rules(list)) => (list, rules + 1),
            Some(Dialog::Charts(list)) => (list, charts + 1),
            Some(Dialog::Chart(shown)) if wheel != 0 => { shown.scroll(wheel as i64, rows.h); return Outcome::Redraw; }
            Some(Dialog::Chart(_)) if pressed => { self.dialog = None; return Outcome::Redraw; }
            Some(Dialog::Conditions(list)) => (list, ruling::ALL.len()),
            Some(Dialog::NotSaved(offers, list)) => (list, offers.len()),
            _ => return Outcome::Ignored,
        };
        if wheel != 0 { let to = (list.selected as i64 + wheel as i64).clamp(0, len as i64 - 1) as usize; list.select(to, len, rows.h); return Outcome::Redraw; }
        let row = list.top + y.saturating_sub(rows.y);
        if !pressed || !rows.contains(x, y) || row >= len { return Outcome::Ignored; }
        // Where more can be done with a row than to take it, the first press goes to it.
        let taken = list.selected == row;
        list.selected = row;
        if !taken && matches!(self.dialog, Some(Dialog::Rules(_) | Dialog::Charts(_) | Dialog::Names(_))) { return Outcome::Redraw; }
        match self.dialog.take() {
            Some(Dialog::Formats(list, _)) => { let done = self.work.format(FORMATS[list.selected]); self.told(done); }
            other => { self.dialog = other; return self.dialog_key(Key(keys::event(crate::abi::KEY_ENTER, '\n' as u32, 0))); }
        }
        Outcome::Redraw
    }

    // --- Drawing ---

    #[cfg(test)]
    pub fn laid_rows(&self, count: usize) -> Vec<u32> { self.laid.rows.iter().take(count).map(|(row, _)| *row).collect() }
    // Which columns and rows are on the screen, and where.
    fn lay(&mut self, width: usize, height: usize) {
        let look = self.look();
        let room = height.saturating_sub(5);
        let follow = self.followed();
        // Rows: those that stay, then the others from the first one shown.
        let frozen = (look.frozen.0, look.frozen.1.min(room.saturating_sub(1) as u32));
        let staying: Vec<u32> = (0..frozen.1).filter(|&row| !look.hides(row)).collect();
        let left = room.saturating_sub(staying.len()).max(1);
        self.top.1 = self.top.1.clamp(frozen.1, ROWS - 1);
        if self.follow && follow.row >= frozen.1 {
            let first = self.stepped(&look, false, follow.row, 1 - left as i64).max(frozen.1);
            self.top.1 = self.top.1.clamp(first, follow.row);
        }
        let others = (self.top.1..ROWS).filter(|&row| !look.hides(row)).take(left);
        self.laid.rows = staying.into_iter().chain(others).zip(3..).take(room).collect();
        let last = self.laid.rows.last().map_or(0, |(row, _)| row + 1);
        self.laid.side = (last.checked_ilog10().unwrap_or(0) as usize + 1).max(3) + 1;
        // Columns: each with a line after it.
        let side = self.laid.side;
        let taken: usize = (0..frozen.0).map(|column| look.width(column)).filter(|&width| width > 0).map(|width| width as usize + 1).sum();
        let left = width.saturating_sub(side + taken);
        self.top.0 = self.top.0.clamp(frozen.0, COLUMNS - 1);
        if self.follow && follow.column >= frozen.0 {
            if follow.column < self.top.0 { self.top.0 = follow.column; } else {
                let (mut first, mut used) = (follow.column, look.width(follow.column) as usize);
                while first > self.top.0 && used + 1 + look.width(first - 1) as usize <= left { used += match look.width(first - 1) { 0 => 0, width => width as usize + 1 }; first -= 1; }
                self.top.0 = first;
            }
        }
        self.laid.columns.clear();
        let mut x = side;
        for column in (0..frozen.0).chain(self.top.0..COLUMNS) {
            if x >= width { break; }
            let wide = look.width(column) as usize;
            if wide > 0 { self.laid.columns.push((column, x, wide)); x += wide + 1; }
        }
    }

    fn total(&mut self) -> Totals {
        let area = self.work.place.area();
        if let Some((of, version, totals)) = self.totals { if of == area && version == self.work.version { return totals; } }
        let mut totals = Totals::default();
        if let Some(sheet) = self.work.book.sheet(area.sheet) {
            // Of what the filter leaves on the screen.
            let filtered = &sheet.look.filtered;
            for (_, held) in sheet.columns_in(area.columns) { for (_, cell) in held.range(area.rows.0..=area.rows.1).filter(|(row, _)| !filtered.has(**row)) { match cell.value { Value::Empty => {} Value::Number(number) => { totals.sum += number; totals.count += 1; totals.numbers += 1; } _ => totals.count += 1 } } }
        }
        self.totals = Some((area, self.work.version, totals));
        totals
    }

    /// Draws the screen; gives where the cursor is.
    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
        let (w, h) = (grid.cols, grid.rows);
        self.size = (w, h);
        self.lay(w, h);
        grid.clear(theme.panel);
        self.draw_top(grid, theme);
        self.draw_cells(grid, theme);
        let mut cursor = None;
        if let Some(mut entry) = self.entry.take() {
            // In the line above the sheet, and in the cell where it is on the screen.
            let from = self.line_start();
            let (text, at) = entry.seen(w.saturating_sub(from));
            grid.text_padded(from, 1, &text, w.saturating_sub(from), theme.input);
            cursor = Some((from + at, 1));
            let own = self.work.place.cursor;
            let place = (self.over.is_none()).then(|| (self.laid.columns.iter().find(|(column, ..)| *column == own.column), self.laid.rows.iter().find(|(row, _)| *row == own.row)));
            if let Some((Some(&(_, x, wide)), Some(&(_, y)))) = place {
                let room = w.saturating_sub(x);
                let (text, at) = entry.seen(room);
                grid.text_padded(x, y, &text, (text.chars().count() + 1).max(wide).min(room), theme.input);
                cursor = Some((x + at, y));
            }
            self.entry = Some(entry);
        }
        self.draw_tabs(grid, theme);
        fkey_bar(grid, h.saturating_sub(1), if self.entry.is_some() { &TYPING } else { KEYS.labels(self.modifiers) }, theme);
        if let Some((good, notice)) = self.notice.as_ref().filter(|_| self.modifiers == 0) { grid.text_padded(0, h.saturating_sub(1), notice, w, if *good { theme.ok } else { theme.error }); }
        if self.menu.open { self.menu.draw(grid, 0, theme); return None; }
        if self.dialog.is_some() { return self.draw_dialog(grid, theme); }
        cursor
    }

    // Where the text begins in the line above the sheet.
    fn line_start(&self) -> usize { self.selected_name().chars().count().max(9) + 4 }
    fn look_in_words(&self, face: &Face) -> String { [face.in_words(), cell_styles::lines_in_words(face, &self.work.book.usual)].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ") }
    fn selected_name(&self) -> String { area_name(self.work.place.area()) }

    // The status line, the line with what is in the cell, and the columns' names.
    fn draw_top(&mut self, grid: &mut Grid, theme: &Theme) {
        let w = grid.cols;
        let (place, locale) = (self.work.place, self.work.book.locale);
        grid.fill(Rect::new(0, 0, w, 1), ' ', theme.status);
        let mut state = String::new();
        if place.area().single().is_none() {
            let totals = self.total();
            if totals.numbers > 0 { state = format!("Sum {}  Average {}  ", general(totals.sum, 12, locale), general(totals.sum / totals.numbers as f64, 6, locale)); }
            state += &format!("Count {}", totals.count);
        } else {
            let dress = Dresser::new(&self.work.book, Area::cell(place.cursor), self.work.version, self.dresses.get_mut()).at(place.cursor);
            let style = self.work.book.style(place.cursor);
            let format = dress.paint.as_ref().and_then(|paint| paint.format.as_ref()).unwrap_or(&style.format);
            if !is_general(format) { state = String::from(&**format); }
            let own = self.look_in_words(&style.face);
            let look = worn(&style.face, &dress).in_words();
            // What a condition gives it is told from its own look.
            let look = match (dress.paint.is_some() || dress.ground.is_some(), look.is_empty()) { (true, true) => String::from("as usual by a condition"), (true, false) => format!("{} by a condition", look), _ => own };
            if !look.is_empty() { state = if state.is_empty() { look } else { format!("{}  {}", state, look) }; }
        }
        if let Some((shown, rows)) = self.work.filtered().filter(|(shown, rows)| shown < rows) { state = format!("{} of {} rows  {}", shown, rows, state); }
        let used = grid.text_max(1, 0, &format!("calc: {}{}{}", self.title(), if self.work.modified() { " *" } else { "" }, if self.file.read_only { " (read only)" } else { "" }), w.saturating_sub(2), theme.status);
        if state.chars().count() + used + 4 <= w { grid.text_right(w, 0, &format!("{} ", state), theme.status); }
        let from = self.line_start();
        grid.text(1, 1, &self.selected_name(), theme.header);
        grid.put(from - 2, 1, '│', theme.dim);
        grid.text_max(from, 1, &single(&self.work.book.typed_text(place.cursor)), w.saturating_sub(from), theme.directory);
        let area = place.area();
        grid.fill(Rect::new(0, 2, w, 1), ' ', theme.menu);
        for &(column, x, wide) in &self.laid.columns {
            let selected = self.over.is_none() && area.columns.0 <= column && column <= area.columns.1;
            let style = if selected { theme.menu_selected } else { theme.menu };
            let name = column_name(column);
            let room = wide.min(w - x);
            grid.fill(Rect::new(x, 2, room, 1), ' ', style);
            grid.text_max(x + room.saturating_sub(name.len()) / 2, 2, &name, room, style);
            grid.put(x + wide, 2, '│', theme.menu);
        }
        for &(row, y) in &self.laid.rows {
            let selected = self.over.is_none() && area.rows.0 <= row && row <= area.rows.1;
            grid.fill(Rect::new(0, y, self.laid.side - 1, 1), ' ', if selected { theme.menu_selected } else { theme.menu });
            grid.text_right(self.laid.side - 1, y, &format!("{}", row + 1), if selected { theme.menu_selected } else { theme.menu });
        }
    }

    fn draw_cells(&mut self, grid: &mut Grid, theme: &Theme) {
        let (sheet, w, area, cursor) = (self.sheet(), grid.cols, self.work.place.area(), self.work.place.cursor);
        let pointed = self.entry.as_ref().and_then(|entry| entry.pointed).map(|pointed| Place { cursor: pointed.from, anchor: Some(pointed.to), whole: Whole::No }.area());
        let frozen = self.look().frozen;
        let line = |edge: bool| if edge { theme.frame } else { theme.dim };
        let mut known = self.dresses.take();
        let window = { let ends = |all: Option<u32>, last: Option<u32>| (all.unwrap_or(0), last.unwrap_or(0)); let (columns, rows) = (&self.laid.columns, &self.laid.rows); Area { sheet, columns: ends(columns.first().map(|column| column.0), columns.last().map(|column| column.0)), rows: ends(rows.first().map(|row| row.0), rows.last().map(|row| row.0)) } };
        let mut dresser = Dresser::new(&self.work.book, window, self.work.version, &mut known);
        let mut rows = {
            let (book, columns) = (&self.work.book, &self.laid.columns);
            self.laid.rows.iter().map(move |&(row, y)| {
                let dresses: Vec<Dress> = if dresser.is_empty() { Vec::new() } else { columns.iter().map(|&(column, ..)| dresser.at(At { sheet, column, row })).collect() };
                let faces: Vec<Cow<Face>> = columns.iter().enumerate().map(|(index, &(column, ..))| { let own = &book.style(At { sheet, column, row }).face; match dresses.get(index) { Some(dress) => worn(own, dress), None => Cow::Borrowed(own) } }).collect();
                (row, y, dresses, faces)
            }).peekable()
        };
        // What is above the first row is seen under the columns' names.
        if let Some((_, y, _, faces)) = rows.peek() {
            for (&(_, x, wide), line) in self.laid.columns.iter().zip(faces.iter().map(|face| line_at(face, &self.work.book.usual, Edge::Above))) {
                let Some(line) = line else { continue };
                for at in x..(x + wide).min(w) { let cell = grid.get(at, y - 1); if cell.ch == ' ' { grid.put(at, y - 1, low(line), Style::new(line_ink(line, cell.style.bg, theme), cell.style.bg)); } }
            }
        }
        while let Some((row, y, dresses, faces)) = rows.next() {
            // First what is behind the cells, then their texts, which may go on over empty ones.
            let (book, columns) = (&self.work.book, &self.laid.columns);
            for (index, &(column, x, wide)) in columns.iter().enumerate() {
                let (at, own) = (At { sheet, column, row }, &*faces[index]);
                let style = if at == cursor { theme.selected } else if pointed.is_some_and(|pointed| pointed.has(at)) { theme.ok } else if area.has(at) { SELECTED } else { own.ground.map_or(theme.panel, |ground| Style::new(own.ink_on(ground, None), ground)) };
                grid.fill(Rect::new(x, y, wide.min(w - x), 1), ' ', style);
                if let Some(bar) = dresses.get(index).and_then(|dress| dress.bar).filter(|_| style.bg == own.ground.unwrap_or(theme.panel.bg)) { draw_bar(grid, (x, y, wide), bar, style); }
                // Between two cells of one colour the line is one of its shades; a border of the file is a bright one.
                let next = columns.get(index + 1).filter(|next| next.0 == column + 1).map(|_| &*faces[index + 1]);
                let ground = own.ground.filter(|&ground| next.is_none_or(|next| next.ground == Some(ground)));
                let border = stronger(line_at(own, &book.usual, Edge::Right), next.and_then(|next| line_at(next, &book.usual, Edge::Left)));
                let usual = line(column + 1 == frozen.0);
                let behind = ground.unwrap_or(theme.panel.bg);
                match border {
                    Some(border) => grid.put(x + wide, y, match border.kind { Drawn::Broken => '┊', Drawn::Thin => '│', Drawn::Thick => '┃', Drawn::Double => '║' }, Style::new(line_ink(border, behind, theme), behind)),
                    None => grid.put(x + wide, y, '│', match ground { Some(ground) => Style::new(if column + 1 == frozen.0 { readable(usual.fg, ground) } else { shade(ground) }, ground), None => usual }),
                }
            }
            for (index, &(column, x, wide)) in self.laid.columns.iter().enumerate() {
                let at = At { sheet, column, row };
                let book = &self.work.book;
                let value = book.value(at);
                let formula = self.formulas && book.cell(at).is_some_and(|cell| cell.formula.is_some());
                if *value == Value::Empty && !formula { continue; }
                let dress = dresses.get(index).filter(|_| !formula);
                // A sign stands before the number, in its place if that is not shown.
                let sign = dress.and_then(|dress| dress.sign);
                let kept = if sign.is_some() { wide.saturating_sub(2) } else { wide };
                let format = dress.and_then(|dress| dress.paint.as_ref()?.format.as_ref()).and_then(|format| Some((Format::new(format).ok()?, is_general(format))));
                let (text, colour) = if formula { (book.typed_text(at), None) } else if dress.is_some_and(|dress| dress.alone) { (String::new(), None) } else if let Some((format, plain)) = &format { book.shown_by(at, kept, format, *plain) } else { book.shown_in(at, kept) };
                let (text, length) = { let text = single(&text); let length = text.chars().count(); (text, length) };
                let face = &*faces[index];
                if let Some((sign, colour)) = sign {
                    let x = if text.is_empty() { x + wide.saturating_sub(1) } else { x };
                    if x < w { let under = grid.get(x, y).style; grid.put(x, y, sign, Style::new(readable(colour, under.bg), under.bg)); }
                }
                // A text with no room in its place begins at the left, and goes on.
                let text_like = formula || matches!(value, Value::Text(_));
                let left = text_like && (length > wide || matches!(face.side, Side::Usual | Side::Left));
                let mut room = wide;
                if left && length > wide {
                    for pair in self.laid.columns[index..].windows(2) {
                        if room >= length || pair[1].0 != pair[0].0 + 1 || self.filled(At { column: pair[1].0, ..at }) { break; }
                        room += pair[1].2 + 1;
                    }
                }
                let right = match face.side { Side::Usual => matches!(value, Value::Number(_)), side => side == Side::Right };
                let start = x + if left { 0 } else if face.side == Side::Left { wide - kept } else if right { wide.saturating_sub(length) } else { wide.saturating_sub(length) / 2 };
                for (at, c) in (start..w.min(x + room)).zip(text.chars()) {
                    let under = grid.get(at, y).style;
                    let chosen = [theme.selected, theme.ok, SELECTED].contains(&under);
                    let fg = if chosen { under.fg } else { colour.map_or_else(|| face.ink_on(under.bg, (under.bg == theme.panel.bg).then_some(usual_inks(theme))), |colour| readable(rgb(colour), under.bg)) };
                    grid.put(at, y, c, Style::new(fg, under.bg));
                }
                // A text cut off shows that it goes on.
                if left && length > room && x + room <= w { let style = grid.get(x + room - 1, y).style; grid.put(x + room - 1, y, '…', style); }
            }
            // A line under the row has no place of its own: it is seen where the row has no signs.
            let mut below = |index: usize| {
                let under = rows.peek().map_or_else(|| Cow::Borrowed(&book.style(At { sheet, column: columns[index].0, row: (row + 1).min(ROWS - 1) }).face), |(.., faces)| Cow::Borrowed(&*faces[index]));
                stronger(line_at(&faces[index], &book.usual, Edge::Below), line_at(&under, &book.usual, Edge::Above))
            };
            let mut before = None;
            for (index, &(column, x, wide)) in columns.iter().enumerate() {
                let own = before.take().unwrap_or_else(|| below(index));
                let next = columns.get(index + 1).filter(|next| next.0 == column + 1).map(|_| below(index + 1));
                if let Some(line) = own {
                    let sign = low(line);
                    // It goes on to the next cell's over the line between the two, unless that one is a border.
                    let bordered = stronger(line_at(&faces[index], &book.usual, Edge::Right), faces.get(index + 1).filter(|_| next.is_some()).and_then(|next| line_at(next, &book.usual, Edge::Left))).is_some();
                    let on = next.flatten().is_some() && !bordered && column + 1 != frozen.0;
                    for at in x..(x + wide + on as usize).min(w) { let cell = grid.get(at, y); if cell.ch == ' ' || at == x + wide && cell.ch == '│' { grid.put(at, y, sign, Style::new(line_ink(line, cell.style.bg, theme), cell.style.bg)); } }
                }
                before = next;
            }
        }
        drop(rows);
        self.dresses.replace(known);
        // A sign at the names of a filtered table: a press on it opens the column's dialog.
        let look = self.work.book.sheet(sheet).map(|sheet| &sheet.look);
        if let Some(filter) = look.and_then(|look| look.filter.as_ref()).filter(|_| self.entry.is_none()) {
            if let Some(&(row, y)) = self.laid.rows.iter().find(|(row, _)| *row == filter.rows.0) {
                for &(column, x, wide) in self.laid.columns.iter().filter(|(column, x, wide)| (filter.columns.0..=filter.columns.1).contains(column) && x + wide <= w) {
                    grid.put(x + wide - 1, y, SIGN, if filter.tests.contains_key(&column) { theme.ok } else if (At { sheet, column, row }) == cursor { theme.selected } else { theme.menu });
                }
            }
        }
        // A line under the rows that stay.
        if let Some(&(_, y)) = self.laid.rows.iter().rfind(|(row, _)| *row < frozen.1) { for &(_, x, wide) in &self.laid.columns { let style = grid.get(x + wide, y).style; grid.put(x + wide, y, '┼', Style::new(theme.frame.fg, style.bg)); } }
    }

    fn draw_tabs(&mut self, grid: &mut Grid, theme: &Theme) {
        let (w, y) = (grid.cols, grid.rows.saturating_sub(2));
        grid.fill(Rect::new(0, y, w, 1), ' ', theme.panel);
        self.laid.tabs.clear();
        let sheets = self.work.book.sheets();
        let name = |sheet: u32| self.work.book.sheet(sheet).map_or(String::new(), |sheet| format!(" {} ", sheet.name));
        let own = sheets.iter().position(|&sheet| sheet == self.sheet()).unwrap_or(0);
        // From the first sheet that lets the one shown be seen.
        let (mut first, mut room) = (own, w.saturating_sub(name(sheets[own]).chars().count() + 5));
        while first > 0 && name(sheets[first - 1]).chars().count() < room { first -= 1; room -= name(sheets[first]).chars().count() + 1; }
        let mut x = 0;
        for (index, &sheet) in sheets.iter().enumerate().skip(first) {
            if x >= w { break; }
            let used = grid.text(x, y, &name(sheet), if index == own { theme.selected } else { theme.menu });
            self.laid.tabs.push((Some(sheet), x, x + used));
            x += used + 1;
        }
        if x + 3 <= w { grid.text(x, y, " + ", theme.menu); self.laid.tabs.push((None, x, x + 3)); x += 5; }
        // The functions that begin as what is being typed.
        if let Some(entry) = &self.entry {
            let mut offered = entry.offered();
            if let Some(first) = offered.next() {
                x += grid.text_max(x, y, &format!("Tab: {}(  ", first), w.saturating_sub(x), theme.accent);
                for name in offered { if x + name.len() > w { break; } x += grid.text(x, y, name, theme.panel) + 1; }
            }
        }
    }

    fn draw_dialog(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
        let room = |of: usize, more: usize| of.clamp(1, grid.rows.saturating_sub(more).max(1));
        let name = self.work.book.sheet(self.sheet()).map_or(String::new(), |sheet| sheet.name.clone());
        let value = self.work.book.value(self.work.place.cursor).clone();
        let title = self.title().to_string();
        let kept = if matches!(self.dialog, Some(Dialog::Left)) { self.kept() } else { Vec::new() };
        if let Some(Dialog::Form(Asked::Look(was), form)) = &mut self.dialog {
            form.sample = Some((String::from("  Text and 123.45  "), face_style(&looked(was, form), theme)));
        }
        if let Some(Dialog::Form(Asked::Lines, form)) = &mut self.dialog {
            let sides = ["│▁▁▁▁▁▁│", "┃▂▂▂▂▂▂┃", "┃▂▂▂▂▂▂┃", "║‗‗‗‗‗‗║", "┊______┊", "┊______┊"];
            form.sample = sides.get(form.picked(1)).map(|sample| (String::from(*sample), Style::new(readable(COLOURS[form.picked(2)].1, theme.dialog.bg), theme.dialog.bg)));
        }
        if let Some(Dialog::Form(Asked::Rule(index, _, which), form)) = &self.dialog {
            let was = index.and_then(|index| self.work.look().rules.get(index).cloned());
            let sample = ruling::shows(*which).then(|| { let paint = ruling::painted(*which, form, was.as_deref(), &self.work.book, |field, was| picked_colour(form, field, was)); let face = paint.over(&Face::default()); (String::from("  Text and 123.45  "), face_style(&face, theme)) });
            if let Some(Dialog::Form(_, form)) = &mut self.dialog { form.sample = sample; }
        }
        self.foot = Buttons::default();
        match self.dialog.as_mut()? {
            Dialog::Rules(list) => {
                let (book, rules) = (&self.work.book, &self.work.look().rules);
                let (count, rows) = (rules.len() + 1, room(rules.len() + 1, 10));
                let inner = dialog(grid, "Formats by conditions", 76, rows + 4, theme);
                list.scroll(count, rows);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                for row in list.top..(list.top + rows).min(count) {
                    let (y, style) = (inner.y + row - list.top, if row == list.selected { theme.selected } else { theme.dialog });
                    grid.text_padded(inner.x, y, "", inner.w, style);
                    let Some(rule) = row.checked_sub(1).and_then(|index| rules.get(index)) else { grid.text_max(inner.x + 1, y, &format!("A new one for {}", area_name(self.work.place.area())), inner.w.saturating_sub(2), style); continue };
                    grid.text_max(inner.x + 1, y, &ruling::cells(rule, 18), 18, style);
                    grid.text_max(inner.x + 20, y, &ruling::in_words(rule, book), inner.w.saturating_sub(30), style);
                    grid.text(inner.right().saturating_sub(8), y, if ruling::shows(Which::of(&rule.kind)) { " Text " } else { "      " }, face_style(&ruling::sample(rule), theme));
                }
                grid.text_max(inner.x + 1, inner.y + rows + 1, "The first condition that is met gives a cell its look.", inner.w.saturating_sub(2), theme.dialog);
                self.foot = Buttons::words(grid, inner.x + 1, inner.y + rows + 2, inner.w.saturating_sub(2), &["Enter: change", "Del: remove", "Alt+Up: up", "Alt+Down: down", "Esc: close"], theme.dialog);
                None
            }
            Dialog::Charts(list) => {
                let (book, charts, sheet) = (&self.work.book, &self.work.look().charts, self.work.place.cursor.sheet);
                let (count, rows) = (charts.len() + 1, room(charts.len() + 1, 9));
                let inner = dialog(grid, "Charts on this sheet", 72, rows + 4, theme);
                list.scroll(count, rows);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                for row in list.top..(list.top + rows).min(count) {
                    let (y, style) = (inner.y + row - list.top, if row == list.selected { theme.selected } else { theme.dialog });
                    grid.text_padded(inner.x, y, "", inner.w, style);
                    let Some(chart) = row.checked_sub(1).and_then(|index| charts.get(index)) else { grid.text_max(inner.x + 1, y, "A new one", inner.w.saturating_sub(2), style); continue };
                    grid.text_max(inner.x + 1, y, &single(chart.called()), 30, style);
                    grid.text_max(inner.x + 32, y, charting::kind(chart), 16, style);
                    grid.text_max(inner.x + 49, y, &charting::cells(chart, sheet, book), inner.w.saturating_sub(50), style);
                }
                self.foot = Buttons::words(grid, inner.x + 1, inner.y + rows + 1, inner.w.saturating_sub(2), &["Enter: show it", "F2: change it", "Del: take it away", "Esc: close"], theme.dialog);
                None
            }
            Dialog::Chart(shown) => {
                let Some((_, chart)) = self.work.book.chart(shown.id) else { self.dialog = None; return None };
                let width = grid.cols.saturating_sub(8).clamp(20, 120);
                let most = grid.rows.saturating_sub(9).max(1);
                shown.lines(chart, &self.work, width, most);
                let rows = shown.count().min(most);
                let inner = dialog(grid, &single(&shown.title), width + 4, rows + 4, theme);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                for (y, line) in (inner.y..).zip(shown.lines(chart, &self.work, width, rows)) { grid.text_max(inner.x + 1, y, line, inner.w.saturating_sub(2), theme.dialog); }
                let words = ["F2: change it", "Esc: close", "Up, Down: the rest of it"];
                self.foot = Buttons::words(grid, inner.x + 1, inner.y + rows + 1, inner.w.saturating_sub(2), &words[..2 + shown.is_long(rows) as usize], theme.dialog);
                None
            }
            Dialog::Conditions(list) => {
                let rows = room(ruling::ALL.len(), 10).min(16);
                let inner = dialog(grid, "The cells look so if", 50, rows + 4, theme);
                self.foot = Buttons::words(grid, inner.x + 1, inner.y + rows + 1, inner.w.saturating_sub(2), &["Enter: take it", "Esc: back"], theme.dialog);
                list.scroll(ruling::ALL.len(), rows);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                for (row, (words, _)) in ruling::ALL.iter().enumerate().skip(list.top).take(rows) {
                    let (y, style) = (inner.y + row - list.top, if row == list.selected { theme.selected } else { theme.dialog });
                    grid.text_padded(inner.x, y, "", inner.w, style);
                    grid.text_max(inner.x + 1, y, words, inner.w.saturating_sub(2), style);
                }
                None
            }
            Dialog::Help => {
                let inner = dialog(grid, "calc", 80, HELP.len() + 2, theme);
                for (y, line) in (inner.y..inner.bottom()).zip(HELP) { grid.text_max(inner.x, y, line, inner.w, theme.dialog); }
                None
            }
            Dialog::Form(_, form) => { let (cursor, foot) = form.draw(grid, theme); self.foot = foot; cursor }
            Dialog::Formats(list, form) => {
                let (locale, rows) = (self.work.book.locale, room(FORMATS.len(), 11));
                let inner = dialog(grid, "Numbers and dates", 58, rows + 7, theme);
                self.foot = Buttons::foot(grid, inner, &["OK", "Cancel"], theme);
                list.scroll(FORMATS.len(), rows);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                // Each with what it makes of the cell, or of a number and a day where it is no number.
                let sample = |format: &Format| match &value { Value::Number(_) => value.clone(), _ => Value::Number(if format.is_date() { 46380.75 } else { 1234.5 }) };
                for (row, format) in FORMATS.iter().enumerate().skip(list.top).take(rows) {
                    let (y, style) = (inner.y + row - list.top, if row == list.selected { theme.selected } else { theme.dialog });
                    grid.text_padded(inner.x, y, "", inner.w, style);
                    grid.text_max(inner.x + 1, y, format, 20, style);
                    if let Ok(parsed) = Format::new(format) { grid.text_max(inner.x + 24, y, &parsed.show(&sample(&parsed), locale).0, inner.w.saturating_sub(25), style); }
                }
                form.draw_in(grid, Rect::new(inner.x, inner.y + rows + 1, inner.w, 2), true, theme)
            }
            Dialog::Names(list) => {
                let names: Vec<_> = self.work.book.names().collect();
                let rows = room(names.len(), 10);
                let inner = dialog(grid, "Names", 58, rows + 4, theme);
                self.foot = Buttons::words(grid, inner.x + 1, inner.y + rows + 1, inner.w.saturating_sub(2), &["Enter: go there", "Del: take it away", "Esc: close"], theme.dialog);
                list.scroll(names.len(), rows);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                for (row, (name, area)) in names.iter().enumerate().skip(list.top).take(rows) {
                    let (y, style) = (inner.y + row - list.top, if row == list.selected { theme.selected } else { theme.dialog });
                    grid.text_padded(inner.x, y, "", inner.w, style);
                    grid.text_max(inner.x + 1, y, name, 24, style);
                    let place = match area { Ok(area) => format!("{}{}", self.work.book.sheet(area.sheet).map_or(String::new(), |sheet| sheet_prefix(&sheet.name)), area_name(*area)), Err(error) => String::from(error.name()) };
                    grid.text_max(inner.x + 26, y, &place, inner.w.saturating_sub(27), style);
                }
                None
            }
            Dialog::Sieve(sieve) => { let (cursor, foot) = sieve.draw(grid, theme); self.foot = foot; cursor }
            Dialog::Text(form) => { let (cursor, foot) = form.draw(grid, theme); self.foot = foot; cursor }
            Dialog::Choose(chooser) => Some(chooser.draw(grid, room(16, 9), "No files here", theme)),
            Dialog::NotSaved(offers, list) => {
                let rows = room(offers.len(), 8);
                let inner = dialog(grid, "Not saved last time", 72, rows + 4, theme);
                self.foot = Buttons::foot(grid, inner, &["Open", "Cancel"], theme);
                list.scroll(offers.len(), rows);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                for (row, offer) in offers.iter().enumerate().skip(list.top).take(rows) { grid.text_padded(inner.x, inner.y + row - list.top, &format!(" {}  {}", when(offer.head.at), if offer.head.path.is_empty() { "(a new book)" } else { &offer.head.path }), inner.w, if row == list.selected { theme.selected } else { theme.dialog }); }
                None
            }
            Dialog::Kept(offer, selected) => {
                let what = format!("{} as it was at {}", if offer.head.path.is_empty() { "A new book" } else { &offer.head.path }, when(offer.head.at));
                self.foot = message(grid, "It was not saved last time", &[&what, if offer.changed { "The file has been changed since." } else { "Put it back?" }], &["Restore", "Later", "Throw away"], *selected, theme);
                None
            }
            Dialog::Changed(path, selected) => { self.foot = message(grid, "The file is another one now", &[&format!("Another program changed {} since it was read here.", files::name_of(path)), "Write over it?"], &["Write over it", "Another name", "Cancel"], *selected, theme); None }
            Dialog::Unsaved(selected) => { self.foot = message(grid, "calc", &[&format!("{} has changed.", title)], &["Save", "Do not save", "Cancel"], *selected, theme); None }
            Dialog::Over(path, selected) => { self.foot = message(grid, "calc", &[&format!("There is a file {} already.", files::name_of(path))], &["Write over it", "Another name", "Cancel"], *selected, theme); None }
            Dialog::Loses(path, lost, selected) => {
                let lines = few(&format!("{} will not have:", files::name_of(path)), lost, room(lost.len(), 8));
                self.foot = message(grid, "Save", &lines.iter().map(String::as_str).collect::<Vec<_>>(), &["Save", "Another name", "Cancel"], *selected, theme);
                None
            }
            Dialog::Left => {
                let left = self.file.left_in_words();
                let mut lines = if left.is_empty() { Vec::new() } else { few("The file has, and calc does not show:", &left, room(left.len(), 8 + if kept.is_empty() { 0 } else { kept.len() + 2 })) };
                if !kept.is_empty() {
                    if !lines.is_empty() { lines.push(String::new()); }
                    lines.push(String::from("Not shown, but kept in an .ods or .xlsx file:"));
                    lines.extend(few("", &kept, room(kept.len(), 9)).into_iter().skip(1));
                }
                message(grid, "calc", &lines.iter().map(String::as_str).collect::<Vec<_>>(), &["Close"], 0, theme);
                None
            }
            Dialog::Remove(selected) => { self.foot = message(grid, "calc", &[&format!("Remove the sheet {}?", name), "What refers to it becomes #REF!. Ctrl+U brings it back."], &["Remove", "Keep"], *selected, theme); None }
        }
    }
}

fn set_width(look: &mut Look, column: u32, width: u16) { if width == WIDTH { look.widths.remove(&column); } else { look.widths.insert(column, width); } }

// A heading and as many of the lines as there is room for.
fn few(heading: &str, lines: &[String], room: usize) -> Vec<String> {
    let shown = if lines.len() > room { room - 1 } else { lines.len() };
    let more = (shown < lines.len()).then(|| format!("and {} more", lines.len() - shown));
    core::iter::once(String::from(heading)).chain(lines[..shown].iter().cloned()).chain(more).collect()
}

// A cell's text on one line.
fn single(text: &str) -> String { text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect() }

// Of the lines two cells have at one place the stronger is seen.
fn stronger(own: Option<Line>, other: Option<Line>) -> Option<Line> { own.max(other) }
// The sign for a line at a cell's lower edge.
fn low(line: Line) -> char { match line.kind { Drawn::Broken => '_', Drawn::Thin => '▁', Drawn::Thick => '▂', Drawn::Double => '‗' } }
// Black for white paper is no colour of its own where the paper is dark.
fn line_ink(line: Line, ground: u32, theme: &Theme) -> u32 { readable(if line.colour == 0 && ground == theme.panel.bg { theme.directory.fg } else { line.colour }, ground) }

// The colours of a plain, a bold and a slanted cell's signs.
fn usual_inks(theme: &Theme) -> [u32; 3] { [theme.panel.fg, theme.directory.fg, SLANTED] }

// How a sign looks in a cell of that face.
fn face_style(face: &Face, theme: &Theme) -> Style {
    let ground = face.ground.unwrap_or(theme.panel.bg);
    Style::new(face.ink_on(ground, face.ground.is_none().then_some(usual_inks(theme))), ground)
}
// A cell's look with what the rules make of it.
fn worn<'a>(face: &'a Face, dress: &Dress) -> Cow<'a, Face> {
    if dress.paint.is_none() && dress.ground.is_none() { return Cow::Borrowed(face); }
    let mut face = dress.paint.as_ref().map_or_else(|| face.clone(), |paint: &Rc<Paint>| paint.over(face));
    if dress.ground.is_some() { face.ground = dress.ground; }
    Cow::Owned(face)
}
// A bar behind a cell's text, to an eighth of a character: a part of one is a block of the colour before or after it.
fn draw_bar(grid: &mut Grid, (x, y, wide): (usize, usize, usize), (from, to, ink): (f64, f64, u32), behind: Style) {
    let eighths = |part: f64| (part * (wide * 8) as f64 + 0.5) as usize;
    let (from, mut to) = (eighths(from), eighths(to));
    // What is there is seen, however little.
    if to == from { return; }
    to = to.max(from + 1);
    for at in from / 8..to.div_ceil(8) {
        if x + at >= grid.cols { break; }
        let (first, last) = (from.saturating_sub(at * 8), (to - at * 8).min(8));
        let block = |eighths: usize| char::from_u32(0x2590 - eighths as u32).unwrap_or(' ');
        // One that begins in the middle: the block is what is before it.
        let (sign, style) = if first == 0 && last == 8 { (' ', Style::new(ink, ink)) } else if first == 0 { (block(last), Style::new(ink, behind.bg)) } else { (block(first), Style::new(behind.bg, ink)) };
        grid.put(x + at, y, sign, style);
    }
}

// The choices for a colour: as usual, one of those offered, or the one it was.
fn colours(was: Option<u32>) -> Vec<Option<u32>> { core::iter::once(None).chain(COLOURS.iter().map(|(_, colour)| Some(*colour))).chain(Some(was).filter(|was| was.is_some_and(|was| COLOURS.iter().all(|(_, colour)| *colour != was)))).collect() }
fn colour_field(form: Form, label: &'static str, was: Option<u32>, usual: &str) -> Form {
    let colours = colours(was);
    form.pick(label, colours.iter().map(|colour| colour.map_or(String::from(usual), colour_name)).collect(), colours.iter().position(|colour| *colour == was).unwrap_or(0))
}
fn picked_colour(form: &Form, field: usize, was: Option<u32>) -> Option<u32> { colours(was).get(form.picked(field)).copied().flatten() }
const SIDES: [(&str, Side); 4] = [("as usual", Side::Usual), ("left", Side::Left), ("in the middle", Side::Middle), ("right", Side::Right)];
// The look a form has chosen, of a cell that looked as `was` does.
fn looked(was: &Face, form: &Form) -> Face {
    let colour = |field: usize, was: Option<u32>| picked_colour(form, field, was);
    Face { bold: form.ticked(0), slanted: form.ticked(1), side: SIDES[form.picked(2)].1, ink: colour(3, was.ink), ground: colour(4, was.ground), kept: was.kept.clone() }
}

fn rgb(colour: Colour) -> u32 {
    match colour { Colour::Black => 0x000000, Colour::Blue => 0x5599FF, Colour::Cyan => 0x55FFFF, Colour::Green => 0x55FF55, Colour::Magenta => 0xFF55FF, Colour::Red => 0xFF7777, Colour::White => 0xFFFFFF, Colour::Yellow => 0xFFFF55 }
}
