//! What the editor searches for, and the dialogs that ask it (257-APP-0286).
use crate::keys::{event, Code, Key};
use crate::buffer::Buffer;
use crate::regex::{Error, Options, Regex, Replacement, Search, Stopped};
use crate::tui::widgets::{dialog, Buttons, Edit, InputLine};
use crate::tui::{Grid, Rect, Theme};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A text or an expression to find, and how.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query { pub text: String, pub case: bool, pub words: bool, pub regular: bool, /** Bytes in hexadecimal (257-APP-0310). */ pub bytes: bool }

impl Query {
    pub fn compile(&self) -> Result<Regex, Error> {
        if self.bytes { return Regex::bytes(&self.text); }
        let options = Options { ignore_case: !self.case, whole_words: self.words };
        if self.regular { Regex::new(&self.text, options) } else { Regex::literal(&self.text, options) }
    }
}

/// A replacement under way that asks at each place.
pub struct Asking { pub regex: Regex, pub with: Replacement, /** Bytes from where it ends to the text's end. */ pub rest: usize, pub count: usize, pub button: usize }

pub const ANSWERS: [&str; 4] = ["Yes", "No", "All", "Stop"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field { Find, With, Names, Within, Bytes, Case, Words, Regular, Selection, Ask }

/// What the dialog is for: a search or a replacement in the text, or a search across files (257-APP-0287).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose { Find, Replace, Across }

/// The dialog that asks what to find, and what to put there.
pub struct Finder {
    pub purpose: Purpose,
    find: InputLine,
    with: InputLine,
    names: InputLine,
    within: InputLine,
    query: Query,
    /// Only in the selection; none where nothing is selected.
    pub selection: Option<bool>,
    pub ask: bool,
    /// Bytes may be asked for: the file shows them.
    pub hex: bool,
    at: Field,
    // What is wrong with the expression, or with the replacement.
    wrong: Option<(Field, Error)>,
    // How many searches back the text is from (0: a new one, kept while the others are looked at), and where its fields
    // are on the screen.
    back: usize,
    new: Query,
    places: Vec<(usize, Field)>,
}

/// What a key did in the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told { Nothing, Cancel, Go }

fn line(text: &str) -> InputLine { let mut line = InputLine::new(); line.set(text); line }

impl Finder {
    /// Asks with the last search's text and options.
    pub fn new(purpose: Purpose, last: Option<&Query>, with: &str, selection: Option<bool>) -> Self {
        let query = last.cloned().unwrap_or_default();
        let new = Query { text: String::new(), ..query.clone() };
        Self { purpose, find: line(&query.text), with: line(with), names: InputLine::new(), within: InputLine::new(), query, selection, ask: false, hex: false, at: Field::Find, wrong: None, back: last.is_some() as usize, new, places: Vec::new() }
    }

    /// Asks for a search across the files under `within` whose names match `names`.
    pub fn across(last: Option<&Query>, names: &str, within: &str) -> Self { Self { names: line(names), within: line(within), ..Self::new(Purpose::Across, last, "", None) } }

    pub fn names(&self) -> &str { self.names.as_str().trim() }
    pub fn within(&self) -> &str { self.within.as_str().trim() }
    pub fn query(&self) -> Query { Query { text: String::from(self.find.as_str()), ..self.query.clone() } }
    pub fn with(&self) -> &str { self.with.as_str() }
    /// The replacement as it is written: in an expression's `$1` and `\n` mean something.
    pub fn replacement(&self, regex: &Regex, newline: &str) -> Result<Replacement, Error> { if self.query.bytes { Replacement::bytes(self.with()) } else if self.query.regular { Replacement::new(self.with(), regex, newline) } else { Ok(Replacement::literal(self.with())) } }

    /// What cannot be understood is said, with the cursor on it.
    pub fn wrong_in(&mut self, with: bool, error: Error) {
        self.at = if with { Field::With } else { Field::Find };
        self.wrong = Some((self.at, error));
        let line = if with { &mut self.with } else { &mut self.find };
        line.key(Key(event(crate::abi::KEY_HOME, 0, 0)));
        for _ in 0..error.at { line.key(Key(event(crate::abi::KEY_RIGHT, 0, 0))); }
    }

    fn fields(&self) -> Vec<Field> {
        let mut fields = alloc::vec![Field::Find];
        match self.purpose { Purpose::Find => {} Purpose::Replace => fields.push(Field::With), Purpose::Across => fields.extend([Field::Names, Field::Within]) }
        if (self.hex || self.query.bytes) && self.purpose != Purpose::Across { fields.push(Field::Bytes); }
        if !self.query.bytes { fields.extend([Field::Case, Field::Words, Field::Regular]); }
        if self.purpose == Purpose::Replace { if self.selection.is_some() { fields.push(Field::Selection); } fields.push(Field::Ask); }
        fields
    }
    fn set(&self, field: Field) -> bool {
        match field { Field::Bytes => self.query.bytes, Field::Case => self.query.case, Field::Words => self.query.words, Field::Regular => self.query.regular, Field::Selection => self.selection == Some(true), Field::Ask => self.ask, _ => false }
    }
    fn toggle(&mut self, field: Field) {
        let option = match field {
            Field::Bytes => &mut self.query.bytes, Field::Case => &mut self.query.case, Field::Words => &mut self.query.words, Field::Regular => &mut self.query.regular, Field::Ask => &mut self.ask,
            Field::Selection => match &mut self.selection { Some(only) => only, None => return },
            _ => return,
        };
        *option = !*option;
        self.wrong = None;
    }
    // The line a field is written in.
    fn written(&mut self, field: Field) -> Option<&mut InputLine> {
        Some(match field { Field::Find => &mut self.find, Field::With => &mut self.with, Field::Names => &mut self.names, Field::Within => &mut self.within, _ => return None })
    }
    fn step(&mut self, by: isize) { let fields = self.fields(); let at = fields.iter().position(|&f| f == self.at).unwrap_or(0) as isize; self.at = fields[(at + by).rem_euclid(fields.len() as isize) as usize]; }

    /// `earlier` are the searches made, the last one last.
    pub fn key(&mut self, key: Key, earlier: &[Query]) -> Told {
        match key.code() {
            Code::Esc | Code::F(10) => return Told::Cancel,
            // From what to find on to what to put there; from anywhere else it begins.
            Code::Enter if self.purpose == Purpose::Replace && self.at == Field::Find => self.at = Field::With,
            Code::Enter => return Told::Go,
            Code::Tab => self.step(if key.shift() { -1 } else { 1 }),
            Code::Up | Code::Down if self.at == Field::Find => {
                // Bytes are not looked for across files.
                let earlier: Vec<&Query> = earlier.iter().filter(|query| !query.bytes || self.purpose != Purpose::Across).collect();
                let back = if key.code() == Code::Up { (self.back + 1).min(earlier.len()) } else { self.back.saturating_sub(1) };
                if back != self.back {
                    if self.back == 0 { self.new = self.query(); }
                    let query = if back == 0 { self.new.clone() } else { (*earlier[earlier.len() - back]).clone() };
                    (self.find, self.query, self.wrong, self.back) = (line(&query.text), query, None, back);
                }
            }
            Code::Up => self.step(-1),
            Code::Down => self.step(1),
            _ => match self.written(self.at) {
                Some(line) => if line.key(key) == Edit::Changed { self.wrong = None; },
                None => if key.text() == Some(' ') { self.toggle(self.at); },
            },
        }
        Told::Nothing
    }

    /// A press at a cell: the field there takes the keys, an option is turned on or off.
    pub fn press(&mut self, y: usize) -> bool {
        let Some(&(_, field)) = self.places.iter().find(|place| place.0 == y) else { return false };
        self.at = field;
        self.toggle(field);
        true
    }

    /// Draws the dialog; returns where the cursor is, and the buttons.
    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> (Option<(usize, usize)>, Buttons) {
        let fields = self.fields();
        let (title, lines) = match self.purpose { Purpose::Find => ("Find", 1), Purpose::Replace => ("Replace", 2), Purpose::Across => ("Find in files", 3) };
        let mut inner: Rect = dialog(grid, title, 64, fields.len() + lines + 6, theme);
        let foot = Buttons::foot(grid, inner, &[if self.purpose == Purpose::Replace { "Replace" } else { "Find" }, "Cancel"], theme);
        inner.h = inner.h.saturating_sub(2);
        self.places.clear();
        let (mut y, mut cursor) = (inner.y, None);
        let width = inner.w.saturating_sub(2);
        for field in fields {
            let here = field == self.at;
            if y >= inner.bottom() { break; }
            let (regular, bytes) = (self.query.regular, self.query.bytes);
            if let Some(line) = self.written(field) {
                let title = match field { Field::Find if bytes => "Bytes in hex:", Field::With if bytes => "Replace with the bytes:", Field::Find if regular => "Expression:", Field::Find => "Text:", Field::Names => "In the files named (*.txt *.md; empty: all):", Field::Within => "In the directory, and those in it:", _ => "Replace with:" };
                grid.text_max(inner.x + 1, y, title, width, theme.dialog);
                y += 1;
                if y >= inner.bottom() { break; }
                let column = line.draw(grid, inner.x + 1, y, width, theme.input);
                if here { cursor = Some((column, y)); }
                // Its title is pressed as well.
                self.places.push((y - 1, field));
            } else {
                let name = match field { Field::Bytes => "Bytes in hex, not a text", Field::Case => "Capital and small letters differ", Field::Words => "Whole words only", Field::Regular => "Regular expression", Field::Selection => "Only in the selection", _ => "Ask at each place" };
                grid.text_padded(inner.x + 1, y, &format!("[{}] {}", if self.set(field) { 'x' } else { ' ' }, name), width, if here { theme.selected } else { theme.dialog });
            }
            self.places.push((y, field));
            y += 1;
        }
        // The last lines: what is wrong, or what may be written here.
        let last = inner.bottom().saturating_sub(2).max(y);
        if last < inner.bottom() {
            match self.wrong {
                Some((_, error)) => { grid.text_padded(inner.x + 1, last, error.why, width, theme.error); }
                None => {
                    let regular = self.query.regular;
                    let hints = match self.at {
                        Field::Find if self.query.bytes => ["Two digits a byte: 4D 5A 90; ?? is any byte", "Up, Down: earlier searches; Tab: the options"],
                        Field::With if self.query.bytes => ["Two digits a byte: 4D 5A 90; empty: what is found goes", "Tab: the options"],
                        Field::Find if regular => [". [a-z] \\d \\w \\s ^ $ \\b ( ) | * + ? {2,5} \\n", "Up, Down: earlier searches; Tab: the options"],
                        Field::With if regular => ["$1 to $9: the ( ) of the expression; $0: all found", "\\n: a new line; \\t: a tab; \\$ and \\\\: the signs"],
                        Field::Find => ["Up, Down: earlier searches; Tab: the options", ""],
                        Field::With | Field::Names | Field::Within => ["Tab: the options", ""],
                        _ => ["Space: on or off; Enter: begin", ""],
                    };
                    for (row, hint) in hints.iter().enumerate().filter(|&(row, _)| last + row < inner.bottom()) { grid.text_max(inner.x + 1, last + row, hint, width, theme.dialog); }
                }
            }
        }
        (cursor, foot)
    }
}

/// The match after `from`, or with `back` the last one before it; whether the search went round the text's end.
pub fn find(regex: &Regex, text: &Buffer, from: (usize, usize), back: bool, stop: &mut dyn FnMut() -> bool) -> Result<Option<((usize, usize), bool)>, Stopped> {
    let mut search = Search::new(regex);
    if !back {
        if let Some(found) = search.after_in(text, from.1, stop)? { return Ok(Some((found, false))); }
        return Ok(search.find_in(text, 0, stop)?.map(|found| (found, true)));
    }
    if let Some(found) = last(&mut search, text, from.0, from, stop)? { return Ok(Some((found, false))); }
    Ok(last(&mut search, text, text.len(), (usize::MAX, 0), stop)?.map(|found| (found, true)))
}

/// Bytes gone back at first: four times as many at every step.
const BACK: usize = 64 << 10;
// The last match that ends at `end` or before it and is not `own`. A match goes forward, so parts of the text are gone through
// from further and further back.
fn last(search: &mut Search, text: &Buffer, end: usize, own: (usize, usize), stop: &mut dyn FnMut() -> bool) -> Result<Option<(usize, usize)>, Stopped> {
    let mut step = BACK;
    loop {
        // From a line's start, as going through the whole text would come there, unless the line is a very long one.
        let near = end.saturating_sub(step);
        let start = text.line_start(text.line_of(near));
        let start = if near - start > step { text.next(text.previous(near)) } else { start };
        let (mut kept, mut next) = (None, search.find_in(text, start, stop)?);
        while let Some(found) = next.filter(|found| found.0 <= end) {
            if found.1 <= end && found != own { kept = Some(found); }
            next = search.after_in(text, found.1, stop)?;
        }
        if kept.is_some() || start == 0 { return Ok(kept); }
        step *= 4;
    }
}
