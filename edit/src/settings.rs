//! The user's settings (257-APP-0316): a text in the program's own directory, a line for each. The dialog changes most of
//! them, `Keys` the keys; the whole text can be opened, changed and taken over to another machine or to `fm`'s editor.
use crate::commands::{self, Chord, Command, Does, Keys};
use crate::document::Document;
use crate::editor::{Editor, Outcome, Then};
use crate::kept::{saved, Kept, Own};
use crate::keys::{Code, Key};
use crate::macros::{self, Named};
use crate::spelling::small;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// The file they are in, and the most bytes read of it.
pub const NAME: &str = "settings";
const READ: usize = 64 << 10;
/// What the text is called while it is open.
const CALLED: &str = "the settings of this editor";

/// What a new text is indented with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Indent { /** Spaces in a language that is indented, else a tab. */ #[default] Language, Tab, Spaces(usize) }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub tab: usize,
    pub indent: Indent,
    pub colours: bool,
    pub dark: bool,
    /// Lines longer than the screen are shown in several rows (257-APP-0318).
    pub wrap: bool,
    /// Words that are not in the dictionaries are marked, but for these (257-APP-0321).
    pub spelling: bool,
    pub words: Vec<String>,
    /// Done to a text when it is saved: blanks at the lines' ends dropped, the last line ended.
    pub trim: bool,
    pub end: bool,
    /// What is kept in the program's own directory: texts not saved, earlier versions, the files' places.
    pub texts: bool,
    pub versions: bool,
    pub places: bool,
    pub keys: Keys,
    pub macros: Vec<Named>,
}

impl Default for Settings {
    fn default() -> Self { Self { tab: 4, indent: Indent::Language, colours: true, dark: false, wrap: false, spelling: false, words: Vec::new(), trim: false, end: false, texts: true, versions: true, places: true, keys: Keys::default(), macros: Vec::new() } }
}

const TABS: [usize; 4] = [2, 3, 4, 8];
const INDENTS: [Indent; 7] = [Indent::Language, Indent::Tab, Indent::Spaces(2), Indent::Spaces(3), Indent::Spaces(4), Indent::Spaces(6), Indent::Spaces(8)];

/// The dialog's rows: the name in the text, what the dialog says, and what the text says of it.
pub const ROWS: [(&str, &str, &str); 11] = [
    ("tab", "Width of a tab", "2, 3, 4 or 8"),
    ("indent", "Indentation of a new text", "by-language, tab, or a number of spaces: 2, 3, 4, 6, 8"),
    ("colours", "Colours of the languages", "on or off"),
    ("screen", "Colours of the screen", "blue or dark"),
    ("long-lines", "Lines longer than the screen", "cut or wrapped"),
    ("trim", "Blanks at the ends of lines, at a save", "dropped or kept"),
    ("last-line", "A last line without its end, at a save", "ended or kept"),
    ("texts", "Texts not saved, for a crash", "kept or not-kept"),
    ("versions", "Earlier versions of files saved", "kept or not-kept"),
    ("places", "Files of last time and their places", "kept or not-kept"),
    ("spelling", "Words that are not in the dictionaries", "marked or not-marked"),
];

impl Settings {
    /// What the setting `row` is, as the text has it.
    pub fn value(&self, row: usize) -> String {
        let one = |on: bool, yes: &str, no: &str| String::from(if on { yes } else { no });
        match row {
            0 => format!("{}", self.tab),
            1 => match self.indent { Indent::Language => String::from("by-language"), Indent::Tab => String::from("tab"), Indent::Spaces(n) => format!("{}", n) },
            2 => one(self.colours, "on", "off"),
            3 => one(self.dark, "dark", "blue"),
            4 => one(self.wrap, "wrapped", "cut"),
            5 => one(self.trim, "dropped", "kept"),
            6 => one(self.end, "ended", "kept"),
            7 => one(self.texts, "kept", "not-kept"),
            8 => one(self.versions, "kept", "not-kept"),
            9 => one(self.places, "kept", "not-kept"),
            _ => one(self.spelling, "marked", "not-marked"),
        }
    }
    /// The same as the dialog says it.
    pub fn shown(&self, row: usize) -> String {
        match (row, self.indent) {
            (1, Indent::Language) => String::from("by the language"),
            (1, Indent::Spaces(n)) => format!("{} spaces", n),
            _ => self.value(row).replace('-', " "),
        }
    }
    fn set(&mut self, row: usize, value: &str) -> Option<()> {
        let one = |yes: &str, no: &str| if value == yes { Some(true) } else if value == no { Some(false) } else { None };
        match row {
            0 => self.tab = value.parse().ok().filter(|tab| TABS.contains(tab))?,
            1 => self.indent = match value { "by-language" => Indent::Language, "tab" => Indent::Tab, number => number.parse().ok().map(Indent::Spaces).filter(|one| INDENTS.contains(one))? },
            2 => self.colours = one("on", "off")?,
            3 => self.dark = one("dark", "blue")?,
            4 => self.wrap = one("wrapped", "cut")?,
            5 => self.trim = one("dropped", "kept")?,
            6 => self.end = one("ended", "kept")?,
            7 => self.texts = one("kept", "not-kept")?,
            8 => self.versions = one("kept", "not-kept")?,
            9 => self.places = one("kept", "not-kept")?,
            _ => self.spelling = one("marked", "not-marked")?,
        }
        Some(())
    }
    /// The next value of a setting, or the one before.
    pub fn turn(&mut self, row: usize, back: bool) {
        let next = |at: usize, of: usize| if back { (at + of - 1) % of } else { (at + 1) % of };
        match row {
            0 => self.tab = TABS[next(TABS.iter().position(|&tab| tab == self.tab).unwrap_or(0), TABS.len())],
            1 => self.indent = INDENTS[next(INDENTS.iter().position(|&one| one == self.indent).unwrap_or(0), INDENTS.len())],
            2 => self.colours = !self.colours,
            3 => self.dark = !self.dark,
            4 => self.wrap = !self.wrap,
            5 => self.trim = !self.trim,
            6 => self.end = !self.end,
            7 => self.texts = !self.texts,
            8 => self.versions = !self.versions,
            9 => self.places = !self.places,
            _ => self.spelling = !self.spelling,
        }
    }

    pub fn text(&self) -> String {
        let mut text = String::from("# The settings of the text editor. A line that begins with # says nothing.\n\n");
        for (row, (name, _, values)) in ROWS.iter().enumerate() { text += &format!("{:<28}# {}\n", format!("{} = {}", name, self.value(row)), values); }
        text += "\n# Keys of your own: `key Ctrl+S = save`; `key F8 = nothing` for one that is to do nothing.\n# What there is: ";
        let mut column = 16;
        for name in commands::all().map(commands::name) {
            if column + name.len() > 118 { text += "\n#   "; column = 4; }
            text += name; text += " "; column += name.len() + 1;
        }
        text.pop();
        text += "\n";
        for (chord, does) in self.keys.iter() {
            text += &match does {
                Does::Nothing => format!("key {} = nothing\n", chord.text()),
                Does::Command(command) => format!("key {} = {}\n", chord.text(), commands::name(*command)),
                Does::Macro(name) => format!("key {} = macro {}\n", chord.text(), name),
            };
        }
        text += "\n# Words that are right though no dictionary has them: `words = effector poco`.\n";
        let mut column = usize::MAX;
        for word in &self.words {
            let count = word.chars().count() + 1;
            if column.saturating_add(count) > 118 { text += if column == usize::MAX { "words =" } else { "\nwords =" }; column = 7; }
            text += " "; text += word; column += count;
        }
        if !self.words.is_empty() { text += "\n"; }
        text += "\n# Macros: `macro semicolon = End \";\" Down`; `key Ctrl+G = macro semicolon` gives one a key.\n";
        for one in &self.macros { text += &format!("macro {} = {}\n", one.name, macros::written(&one.keys)); }
        text
    }
    /// Whether their text can be read again.
    pub fn fit(&self) -> bool { self.text().len() <= READ }

    /// The settings a text has; those it does not name are as they are at first. Lines that are not understood are left out,
    /// and the first of them told: its number, counted from 0, and why.
    pub fn read(text: &str) -> (Self, Option<(usize, String)>) {
        let (mut settings, mut wrong) = (Self::default(), None);
        for (number, line) in text.lines().enumerate() {
            if let Err(why) = settings.line(line) { if wrong.is_none() { wrong = Some((number, why)); } }
        }
        (settings, wrong)
    }
    fn line(&mut self, line: &str) -> Result<(), String> {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { return Ok(()); }
        if let Some(key) = line.strip_prefix("key ") {
            // The key may be `=` itself.
            let (key, name) = key.split_once(" =").or_else(|| key.rsplit_once('=')).ok_or("a key is given as `key Ctrl+S = save`")?;
            let chord = Chord::read(key).map_err(|why| if why.starts_with("is ") { format!("{} {}", key.trim(), why) } else { String::from(why) })?;
            let name = name.split('#').next().unwrap_or("").trim();
            let does = if name == "nothing" { Does::Nothing } else if let Some(name) = name.strip_prefix("macro ") { Does::Macro(String::from(name.trim())) }
                       else { Does::Command(commands::named(name).ok_or_else(|| format!("no command is called {}", name))?) };
            self.keys.put(chord, does);
            return Ok(());
        }
        if let Some(line) = line.strip_prefix("macro ") {
            let (name, keys) = line.split_once('=').ok_or("a macro is given as `macro name = End \";\" Down`")?;
            let name = name.trim();
            if !macros::good(name) { return Err(String::from("a macro's name has letters, digits, - and _")); }
            let keys = macros::read(keys)?;
            match self.macros.iter_mut().find(|one| one.name == name) { Some(one) => one.keys = keys, None => self.macros.push(Named { name: String::from(name), keys }) }
            return Ok(());
        }
        let line = line.split('#').next().unwrap_or("");
        let (name, value) = line.split_once('=').ok_or("a setting is given as `tab = 4`")?;
        if name.trim() == "words" {
            for word in value.split_whitespace().map(small) { if !self.words.contains(&word) { self.words.push(word); } }
            return Ok(());
        }
        let row = ROWS.iter().position(|row| row.0 == name.trim()).ok_or_else(|| format!("no setting is called {}", name.trim()))?;
        self.set(row, value.trim()).ok_or_else(|| format!("{} is {}", ROWS[row].0, ROWS[row].2))
    }
}

/// The editor's part: whether they were read and are to be written, and what the menus say of commands with other keys.
#[derive(Default)]
pub struct Setter { read: bool, due: bool, failed: bool, says: Vec<(Command, String)> }

impl Setter { pub(crate) fn says(&self, menu: usize, item: usize) -> Option<&str> { self.says.iter().find(|one| one.0 == (menu, item)).map(|one| one.1.as_str()) } }

impl Editor {
    /// Reads the settings once, and writes them when they have changed.
    pub(crate) fn keep_settings(&mut self, own: &mut dyn Own, kept: &mut Kept) {
        if !core::mem::replace(&mut self.setter.read, true) {
            let mut text = vec![0; READ];
            let got = saved(own, NAME, &mut text);
            text.truncate(got);
            if got > 0 {
                let (settings, wrong) = Settings::read(&String::from_utf8_lossy(&text));
                kept.shown |= settings != self.settings;
                self.settings = settings;
                self.new_settings();
                if let Some((line, why)) = wrong {
                    kept.told.push(format!("SETTINGS: LINE {} LEFT OUT: {}", line + 1, why));
                    self.say(false, format!("The settings' line {} is left out: {}", line + 1, why));
                    kept.shown = true;
                }
            }
        }
        if !core::mem::take(&mut self.setter.due) { return; }
        match own.put(NAME, self.settings.text().as_bytes()) {
            Ok(()) => { self.setter.failed = false; kept.told.push(String::from("SETTINGS WRITTEN")); }
            Err(why) => {
                kept.told.push(format!("SETTINGS NOT WRITTEN: {}", why));
                if !core::mem::replace(&mut self.setter.failed, true) { self.say(false, format!("The settings hold until the editor is left: {}", why)); kept.shown = true; }
            }
        }
    }
    /// A setting changed: it holds from now on, and is written when the program's directory is at hand.
    pub(crate) fn set_changed(&mut self) { self.setter.due = true; self.new_settings(); }

    // The files have the settings, and the menus show the keys as they are now.
    fn new_settings(&mut self) {
        let indent = self.settings.indent;
        for file in self.files_mut() { file.indent = indent; }
        self.checker.own(&self.settings.words);
        self.setter.says.clear();
        for (menu, item) in commands::all() {
            let (label, own) = commands::parts(self.menu.items[menu][item]);
            let (key, other) = self.settings.keys.of(&Does::Command((menu, item)), own);
            if other { self.setter.says.push(((menu, item), if key.is_empty() { String::from(label) } else { format!("{}  {}", label, key) })); }
        }
    }

    pub(crate) fn settings_key(&mut self, key: Key, row: &mut usize) -> bool {
        let count = ROWS.len();
        match key.code() {
            Code::Esc | Code::F(10) => return false,
            Code::Up => *row = (*row + count - 1) % count,
            Code::Down | Code::Tab => *row = (*row + 1) % count,
            Code::Left | Code::Right | Code::Enter => { self.settings.turn(*row, key.code() == Code::Left); self.set_changed(); }
            Code::Char if key.char() == Some(' ') => { self.settings.turn(*row, false); self.set_changed(); }
            _ => {}
        }
        true
    }

    /// What can be given a key: the menus' commands, then the macros that have a name.
    pub(crate) fn key_rows(&self) -> Vec<Does> { commands::all().map(Does::Command).chain(self.settings.macros.iter().map(|one| Does::Macro(one.name.clone()))).collect() }
    /// What the list of keys says of one: the menu it is in, what it is, its key, and whether that is the user's.
    pub(crate) fn key_row<'a>(&self, does: &'a Does) -> (&'static str, &'a str, String, bool) {
        let (menu, label, own) = match does {
            Does::Command((menu, item)) => { let (label, own) = commands::parts(self.menu.items[*menu][*item]); (self.menu.titles[*menu], label, own) }
            Does::Macro(name) => ("Macro", name.as_str(), ""),
            Does::Nothing => ("", "", ""),
        };
        let (key, other) = self.settings.keys.of(does, own);
        (menu, label, key, other)
    }
    // The key pressed for the row `at` of the list.
    pub(crate) fn give_key(&mut self, at: usize, key: Key) {
        let rows = self.key_rows();
        let Some(does) = rows.get(at) else { return };
        let chord = match Chord::of(key) { Ok(chord) => chord, Err(why) => return self.say(false, String::from(why)) };
        // Whose key it was until now.
        let before = rows.iter().filter(|&one| one != does).find(|&one| Chord::read(&self.key_row(one).2) == Ok(chord));
        self.settings.keys.drop(does);
        self.settings.keys.put(chord, does.clone());
        // Its own key needs no line, unless another command has it.
        let own = match does { Does::Command((menu, item)) => commands::parts(self.menu.items[*menu][*item]).1, _ => "" };
        if Chord::read(own) == Ok(chord) { self.settings.keys.drop(does); }
        self.set_changed();
        let was = before.map_or(String::new(), |before| format!("; {} has none now", self.key_row(before).1));
        self.say(true, format!("{}: {}{}", self.key_row(does).1, chord.text(), was));
    }
    pub(crate) fn own_key_again(&mut self, at: usize) {
        if let Some(does) = self.key_rows().get(at) { if self.settings.keys.drop(does) { self.set_changed(); } }
    }

    /// The settings as a text of their own, which `F2` takes over.
    pub(crate) fn open_settings(&mut self) {
        if let Some(index) = self.files().iter().position(|file| file.settings) { return self.show(index); }
        let mut file = Document::new(self.settings.text().into_bytes(), "", false);
        file.settings = true;
        file.version_of("settings.conf", String::from(CALLED));
        self.add(file);
        self.say(true, String::from("F2 takes them as they are here; F8 closes this text"));
    }
    // F2 in that text.
    pub(crate) fn take_settings(&mut self, then: Then) -> Outcome {
        let text = String::from_utf8_lossy(&self.file().buffer.text()).into_owned();
        let (settings, wrong) = Settings::read(&text);
        if let Some((line, why)) = wrong {
            let file = self.file_mut();
            let at = file.buffer.line_start(line);
            file.go(at);
            self.stay();
            self.say(false, format!("Not taken, line {}: {}", line + 1, why));
            return Outcome::Redraw;
        }
        if !settings.fit() { self.stay(); self.say(false, format!("Not taken: over {} KiB", READ >> 10)); return Outcome::Redraw; }
        self.settings = settings;
        self.file_mut().buffer.mark_saved();
        self.set_changed();
        self.say(true, String::from("The settings are taken"));
        self.follow(then)
    }
}
