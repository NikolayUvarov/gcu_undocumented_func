//! Comments and changes on the screen (258-APP-0346, 0347): the menu Review, the dialog with all that is said in one, the list of them, and the
//! cards beside the text or its pages. No system calls: tested on the host by tests/write_screen_host.rs.
use crate::cards::{self, card, cut, did, head, line, stacked, whole, Row, Said};
use crate::changes::{stretches, Hands, Stretch};
use crate::comments::{standing, tidy, Extent};
use crate::doc::*;
use crate::editing::Place;
use crate::screen::{Asked, Dialog, Outcome, Screen};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::form::Form;
use mind::keys::{Code, Key};
use mind::tui::widgets::{buttons_key, dialog, Buttons, ListState};
use mind::tui::{Grid, Rect, Style, Theme};

/// The items of the menu.
pub const REVIEW: [&str; 18] = ["Comment  Alt+K", "Answer  Alt+A", "Change its words", "Settled / open again  Alt+D", "Take it out", "Next comment  Alt+J", "Comment before  Alt+Shift+J", "All comments  Shift+F5", "Take all out", "Beside the text: shown / not", "Next change  Alt+G", "Change before  Alt+Shift+G", "Accept the change  Alt+Y", "Take the change back  Alt+Z", "Accept all changes", "Take all changes back", "Changes: recorded / not  Alt+E", "Your name"];

/// What a dialog's words are for: a new comment, an answer to one, or other words for a remark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Saying { New, Answer(Id), Words(Id, usize) }

/// What was said on a document as it is now.
#[derive(Default)]
pub(crate) struct Talks {
    version: Option<u64>,
    all: Vec<(Id, Extent)>,
    // Who changed something and who says something, in the order they are met: each has a colour.
    who: Vec<String>,
    hands: Hands,
    // What was put in and taken out.
    changes: Vec<Stretch>,
    // The one that was gone to and where that is: others may begin there too.
    gone: Option<(Id, Place)>,
    // Where the cards were drawn.
    cards: Vec<(Rect, Id)>,
    // How many comments there were before what is done now, and how many steps.
    pub(crate) before: (usize, usize),
    /// The document that was opened records changes: whose they are is still to be asked, if nobody said it yet.
    pub(crate) unasked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does { Answer, Settled, Change, TakeOut, Next, Close }

/// All that is said in one comment: which remark is chosen, and the button.
#[derive(Default)]
pub(crate) struct Talk { id: Id, nth: usize, top: usize, button: usize, narrow: bool, rows: Vec<Row>, area: Rect }

impl Talk {
    fn buttons(narrow: bool, done: bool) -> Vec<(&'static str, Does)> {
        let settled = (if done { "Open again" } else { "Settled" }, Does::Settled);
        if narrow { return alloc::vec![("Answer", Does::Answer), settled, ("Next", Does::Next), ("Close", Does::Close)]; }
        alloc::vec![("Answer", Does::Answer), settled, ("Change", Does::Change), ("Take out", Does::TakeOut), ("Next", Does::Next), ("Close", Does::Close)]
    }
    // The rows of a remark: from the first one to before another.
    fn of(&self, nth: usize) -> (usize, usize) {
        let own = |row: &Row| row.0 == nth && row.1 != Said::More;
        let from = self.rows.iter().position(own).unwrap_or(0);
        (from, self.rows.iter().rposition(own).map_or(from + 1, |at| at + 1))
    }
    // The remark chosen is seen: all of it, or its beginning.
    fn shows(&mut self) {
        let ((from, to), high) = (self.of(self.nth), self.area.h.max(1));
        self.top = self.top.max((to.saturating_sub(high)).min(from)).min(from);
    }
    // A row on or back: through the remark chosen, then to the one beside it.
    fn moves(&mut self, down: bool) {
        let ((from, to), high, count) = (self.of(self.nth), self.area.h.max(1), self.rows.last().map_or(0, |row| row.0 + 1));
        if down {
            if to > self.top + high { self.top += 1; } else if self.nth + 1 < count { self.nth += 1; self.shows(); }
        } else if from < self.top { self.top -= 1; } else if self.nth > 0 {
            self.nth -= 1;
            let (from, to) = self.of(self.nth);
            // Its end first, where it is longer than what is seen.
            self.top = self.top.min(from.max(to.saturating_sub(high)));
        }
    }
    fn scrolls(&mut self, by: i64) { let most = self.rows.len().saturating_sub(self.area.h.max(1)); self.top = (self.top as i64 + by).clamp(0, most as i64) as usize; }
}

// What is said of comments that went with their words.
fn gone_too(count: usize) -> Option<String> { match count { 0 => None, 1 => Some(String::from("Its comment is taken out too. Ctrl+U brings it back")), _ => Some(format!("{count} comments are taken out too. Ctrl+U brings them back")) } }

// A name as it was typed.
fn named(typed: &str) -> String { typed.trim().chars().filter(|c| !c.is_control()).collect() }

/// The least width of a screen with cards beside the text, and that of the wider ones.
const NARROW: usize = 92;
const WIDE: usize = 132;

impl Screen {
    // What stands in the text is looked for once for each change.
    fn talks_now(&mut self) {
        if self.talks.version == Some(self.editor.version) { return; }
        let all = standing(&self.editor.document);
        self.talks.hands.follow(&self.editor.document);
        self.talks.changes = stretches(&self.editor.document);
        let mut who = self.talks.hands.who.clone();
        for (id, _) in &all { for remark in self.editor.document.comments.get(id).map_or(&[][..], |comment| &comment.said) { if !who.contains(&remark.who) && who.len() < 64 { who.push(remark.who.clone()); } } }
        (self.talks.version, self.talks.all, self.talks.who) = (Some(self.editor.version), all, who);
    }
    /// The comment at the cursor: the one that was gone to, else the shortest there.
    pub(crate) fn talking(&self) -> Option<Id> {
        let here = self.editor.comments_here();
        self.talks.gone.filter(|(id, at)| *at == self.editor.cursor() && here.contains(id)).map(|gone| gone.0).or_else(|| here.first().copied())
    }
    fn remarks(&self, id: Id) -> Option<&Comment> { self.editor.document.comments.get(&id) }
    fn ink(&self, who: &str) -> u32 { let hues = self.view.inks.hues; hues[self.talks.who.iter().position(|known| known == who).unwrap_or(0) % hues.len()] }

    /// What of it is going on, for the log: none of its words.
    pub(crate) fn talks_in_words(&mut self) -> String {
        self.talks_now();
        let all = &self.talks.all;
        let mut out = if all.is_empty() { String::new() } else { format!(" COMMENTS={}", all.len()) };
        if let Some((id, comment)) = self.talking().and_then(|id| Some((id, self.remarks(id)?))) {
            out += &format!(" COMMENT={} REMARKS={}{}", all.iter().position(|one| one.0 == id).map_or(0, |at| at + 1), comment.said.len(), if comment.done { " SETTLED" } else { "" });
        }
        if let Some(Dialog::Talk(talk)) = &self.dialog { out += &format!(" REMARK={}", talk.nth + 1); }
        if !self.talks.changes.is_empty() { out += &format!(" CHANGES={}", self.talks.changes.len()); }
        if let Some((here, change)) = self.changed_here() {
            out += &format!(" CHANGE={} {}", self.talks.changes.iter().position(|one| one.from == here.from).map_or(0, |at| at + 1), match (&change.came, &change.gone) { (Some(_), Some(_)) => "IN+OUT", (Some(_), None) => "IN", _ => "OUT" });
        }
        if self.editor.document.recording { out += " RECORDING"; }
        out
    }

    // --- Changes that are recorded ---

    /// What is done next is done by the user, now.
    pub(crate) fn by_hand(&mut self) {
        if !self.editor.document.recording { return; }
        self.editor.hand = Hand { who: self.settings.name.clone(), when: cards::stamp(self.now), moved: false };
        self.talks.before = (self.talks().len(), self.editor.steps().0);
    }
    /// What was done and is not recorded though it should be is said.
    pub(crate) fn unrecorded(&mut self) {
        const TOLD: &str = "Not recorded as a change";
        if self.editor.document.recording && self.notice.is_none() && self.editor.steps().0 > self.talks.before.1 {
            let count = self.talks.before.0.saturating_sub(self.talks().len());
            self.notice = gone_too(count).map(|said| (true, said));
        }
        if !self.editor.missed() { return; }
        match &mut self.notice { None => self.say(true, TOLD), Some((true, said)) if !said.contains(TOLD) => *said = format!("{TOLD}. {said}"), _ => {} }
    }
    fn records(&mut self) {
        let on = !self.editor.document.recording;
        let done = self.editor.record(on);
        self.told(done);
        if !on { return self.say(true, "Changes are no longer recorded. Those that were stay"); }
        self.say(true, "What you do from now on is recorded as changes");
        if self.settings.name.is_empty() { self.name_form(); }
    }
    /// Asks who makes the changes that the document just opened records, once the settings were read and nothing else is asked.
    /// True: it is to be drawn.
    pub fn asks_name(&mut self) -> bool {
        if !self.talks.unasked || self.busy() { return false; }
        self.talks.unasked = false;
        let asks = self.editor.document.recording && self.settings.name.is_empty();
        if asks { self.name_form(); }
        asks
    }
    fn name_form(&mut self) { self.dialog = Some(Dialog::Form(Asked::Name, Form::new("Your name").note("It stands beside the changes and comments you make".into()).text("Your name:", &self.settings.name))); }
    pub(crate) fn takes_name(&mut self, form: &Form) -> Outcome {
        let name = named(form.typed(0));
        self.say(true, if name.is_empty() { String::from("Your changes and comments have no name") } else { format!("Your changes and comments are {name}'s from now on") });
        if name != self.settings.name { self.setting(|settings| settings.name = name); }
        Outcome::Redraw
    }
    // What was done to the words at the cursor.
    fn changed_here(&self) -> Option<(Stretch, &Change)> { let here = self.editor.change_here()?; Some((here, self.editor.document.change(here.id)?)) }
    /// The same for a person.
    pub(crate) fn change_in_words(&self) -> Option<String> { self.changed_here().map(|(_, change)| did(change, self.now)) }
    /// The comment at the cursor in a few words, where no card says it.
    pub(crate) fn talk_here(&self) -> Option<String> {
        if !self.talks.cards.is_empty() { return None; }
        let comment = self.remarks(self.talking()?)?;
        let remark = comment.said.first()?;
        Some(format!("{}: {}", if remark.who.trim().is_empty() { "comment" } else { remark.who.trim() }, cut(&line(&remark.words), 60)))
    }

    // --- The menu ---

    pub(crate) fn review(&mut self, item: usize) -> Outcome {
        self.talks_now();
        match item {
            0 => { if self.editor.selection().is_none() { if let Some(id) = self.talking() { return self.opens(id, 0); } } return self.asks_words(Saying::New); }
            5 | 6 => return self.goes_beside(item == 6),
            7 => { self.lists_comments(); return Outcome::Redraw; }
            8 => {
                let count = self.editor.uncomment(None);
                self.follows(true);
                self.say(count > 0, match count { 0 => String::from("There are no comments"), 1 => String::from("The comment is taken out. Ctrl+U brings it back"), _ => format!("{count} comments are taken out. Ctrl+U brings them back") });
                return Outcome::Redraw;
            }
            9 => {
                self.setting(|settings| settings.comments = !settings.comments);
                self.say(true, if self.settings.comments { "Comments stand beside the text, if there is room" } else { "Comments are no longer shown beside the text" });
                return Outcome::Redraw;
            }
            10 | 11 => { self.steps_to(item == 11, ""); return Outcome::Redraw; }
            12 | 13 => { self.settles_change(item == 12); return Outcome::Redraw; }
            14 | 15 => {
                let done = self.editor.settle_all(item == 14);
                self.follows(true);
                match done { Ok(count) => self.say(true, format!("{} Ctrl+U brings {} back", match (count, item) { (1, 14) => String::from("The change is accepted."), (1, _) => String::from("The change is taken back."), (_, 14) => format!("{count} changes are accepted."), _ => format!("{count} changes are taken back.") }, if count == 1 { "it" } else { "them" })), Err(why) => self.say(false, why) }
                return Outcome::Redraw;
            }
            16 => { self.records(); return Outcome::Redraw; }
            17 => { self.name_form(); return Outcome::Redraw; }
            _ => {}
        }
        let Some((id, count)) = self.talking().and_then(|id| Some((id, self.remarks(id)?.said.len()))) else { self.say(false, "There is no comment here"); return Outcome::Redraw };
        match item {
            1 => self.does(id, 0, Does::Answer),
            // Which of them is asked if there are answers.
            2 if count > 1 => { let outcome = self.opens(id, count - 1); if let Some(Dialog::Talk(talk)) = &mut self.dialog { talk.button = 2; } outcome }
            2 => self.does(id, 0, Does::Change),
            3 => { self.settles(id); Outcome::Redraw }
            _ => self.does(id, 0, Does::TakeOut),
        }
    }

    // The next change is selected, or the one before; `before`: what is said first.
    fn steps_to(&mut self, back: bool, before: &str) {
        let Some((one, over)) = self.editor.change_beside(back) else { return self.say(before != "", if before.is_empty() { "There are no changes".into() } else { format!("{before} There are no more") }) };
        self.editor.select(one.from, self.editor.placed(one.to));
        self.follows(true);
        let what = self.editor.document.change(one.id).map_or(String::new(), |change| did(change, self.now));
        let over = match (over, back) { (false, _) => "", (true, true) => "From the end on: ", (true, false) => "From the beginning on: " };
        self.say(true, format!("{before}{}{over}{what}", if before.is_empty() { "" } else { " " }));
    }
    // What is at the cursor or selected is accepted or taken back, and the next one is shown.
    fn settles_change(&mut self, accept: bool) {
        let count = match self.editor.settle_change(accept) { Ok(count) => count, Err(why) => return self.say(false, why) };
        self.follows(true);
        let done = if accept { "accepted" } else { "taken back" };
        if count > 1 { return self.say(true, format!("{count} changes are {done}. Ctrl+U brings them back")); }
        self.steps_to(false, if accept { "Accepted." } else { "Taken back." });
    }

    fn settles(&mut self, id: Id) {
        let Some(done) = self.remarks(id).map(|comment| !comment.done) else { return };
        let told = self.editor.settle(id, done);
        self.told(told);
        self.say(true, if done { "Settled: its words are no longer marked" } else { "Open again" });
    }
    fn does(&mut self, id: Id, nth: usize, does: Does) -> Outcome {
        match does {
            Does::Answer => return self.asks_words(Saying::Answer(id)),
            Does::Change => return self.asks_words(Saying::Words(id, nth)),
            Does::Settled => { self.settles(id); self.opens(id, nth); }
            Does::TakeOut if nth > 0 => { let done = self.editor.reword(id, nth, "", ""); self.told(done); self.say(true, "The answer is taken out. Ctrl+U brings it back"); self.opens(id, nth - 1); }
            Does::TakeOut => { self.editor.uncomment(Some(id)); self.follows(true); self.say(true, "The comment is taken out. Ctrl+U brings it back"); }
            Does::Next => { let outcome = self.goes_beside(false); if let Some(id) = self.talking() { self.opens(id, 0); } return outcome; }
            Does::Close => {}
        }
        Outcome::Redraw
    }

    fn goes_to(&mut self, id: Id, at: Place) -> Outcome { self.talks.gone = Some((id, at)); self.go(at, false) }
    fn goes_beside(&mut self, back: bool) -> Outcome {
        let Some((id, extent, over)) = self.editor.comment_beside(self.talking(), back) else { self.say(false, "There are no comments"); return Outcome::Redraw };
        if over { self.say(true, if back { "From the end on" } else { "From the beginning on" }); }
        self.goes_to(id, extent.from)
    }
    pub(crate) fn opens(&mut self, id: Id, nth: usize) -> Outcome { self.dialog = Some(Dialog::Talk(Talk { id, nth, ..Talk::default() })); Outcome::Redraw }

    fn lists_comments(&mut self) {
        let here = self.talking();
        let list: Vec<(Id, Place, String)> = self.talks.all.iter().filter_map(|(id, extent)| {
            let comment = self.editor.document.comments.get(id)?;
            let first = comment.said.first()?;
            Some((*id, extent.from, format!("{}{}: {}{}", if comment.done { "✓ " } else { "" }, head(first, self.now, false), if comment.said.len() > 1 { format!("(+{}) ", comment.said.len() - 1) } else { String::new() }, line(&first.words))))
        }).collect();
        if list.is_empty() { return self.say(false, "There are no comments yet: Alt+K makes one on the word at the cursor"); }
        // The one at the cursor, or the next one.
        let cursor = self.editor.cursor();
        let selected = list.iter().position(|one| here == Some(one.0)).or_else(|| list.iter().position(|one| one.1 >= cursor)).unwrap_or(list.len() - 1);
        self.dialog = Some(Dialog::Comments(list, ListState { selected, top: 0 }));
    }
    pub(crate) fn chooses_comment(&mut self, (id, at, _): (Id, Place, String)) -> Outcome { self.goes_to(id, at) }

    // --- The words of one ---

    // What a comment is on, in a line.
    fn quoted(&self, extent: Option<Extent>) -> String {
        let Some(Extent { from, to }) = extent else { return String::from("On this place in the text") };
        let text = self.editor.document.paragraphs[from.paragraph].text();
        let words = &text[from.at..if from.paragraph == to.paragraph { to.at } else { text.len() }];
        let bare = line(&words.replace(OBJECT, "").replace([SOFT, HARD], " "));
        if bare.is_empty() { return String::from("On this place in the text"); }
        format!("On: {}{}", bare, if from.paragraph < to.paragraph { " …" } else { "" })
    }
    fn asks_words(&mut self, saying: Saying) -> Outcome {
        let (title, note, words) = match saying {
            Saying::New => match self.editor.to_comment() { Ok(extent) => ("Comment", self.quoted(extent), ""), Err(why) => { self.say(false, why); return Outcome::Redraw; } },
            Saying::Answer(id) => { let Some(first) = self.remarks(id).and_then(|comment| comment.said.first()) else { return Outcome::Redraw }; ("Answer", format!("{}: {}", first.who.trim(), line(&first.words)), "") }
            Saying::Words(id, nth) => { let Some(remark) = self.remarks(id).and_then(|comment| comment.said.get(nth)) else { return Outcome::Redraw }; ("Other words", head(remark, self.now, true), remark.words.as_str()) }
        };
        let mut form = Form::new(title).note(note).lines("The words, Shift+Enter begins a line:", words, 6);
        if !matches!(saying, Saying::Words(..)) { form = form.text("Your name:", &self.settings.name); }
        self.dialog = Some(Dialog::Form(Asked::Words(saying), form));
        Outcome::Redraw
    }
    // The form again, with what is wrong with it.
    fn asks_again(&mut self, saying: Saying, mut form: Form, why: &str) -> Outcome {
        form.wrong = Some(String::from(why));
        self.dialog = Some(Dialog::Form(Asked::Words(saying), form));
        Outcome::Redraw
    }
    pub(crate) fn takes_words(&mut self, saying: Saying, form: Form) -> Outcome {
        let words = tidy(form.typed(0).trim());
        if words.is_empty() { return self.asks_again(saying, form, "what is to be said?"); }
        let when = cards::stamp(self.now);
        if let Saying::Words(id, nth) = saying {
            let done = self.editor.reword(id, nth, &words, &when);
            return self.told(done);
        }
        let name = named(form.typed(1));
        let remark = Remark::new(&name, &when, &words);
        let said = match saying {
            Saying::Answer(id) => match self.editor.answer(id, remark) { Ok(()) => "Answered", Err(why) => return self.asks_again(saying, form, why) },
            _ => match self.editor.comment(remark) {
                // What is typed next does not go over its words.
                Ok(id) => { self.editor.go(self.editor.cursor(), false); self.talks.gone = Some((id, self.editor.cursor())); "Alt+K shows this comment, Alt+J goes to the next one" }
                Err(why) => return self.asks_again(saying, form, why),
            },
        };
        if name != self.settings.name { self.setting(|settings| settings.name = name); }
        self.follows(true);
        self.say(true, said);
        Outcome::Redraw
    }

    // --- All that is said in one ---

    pub(crate) fn talk_key(&mut self, mut talk: Talk, key: Key) -> Outcome {
        let Some(done) = self.remarks(talk.id).map(|comment| comment.done) else { return Outcome::Redraw };
        let buttons = Talk::buttons(talk.narrow, done);
        match key.code() {
            Code::Up | Code::Down => talk.moves(key.code() == Code::Down),
            Code::PageUp | Code::PageDown => { let by = talk.area.h.max(2) as i64 - 1; talk.scrolls(if key.code() == Code::PageUp { -by } else { by }); }
            Code::F(10) => return Outcome::Redraw,
            _ => match buttons_key(key, &mut talk.button, buttons.len()) {
                Some(Some(at)) => return self.does(talk.id, talk.nth, buttons[at].1),
                Some(None) => return Outcome::Redraw,
                None => {}
            },
        }
        self.dialog = Some(Dialog::Talk(talk));
        Outcome::Redraw
    }
    pub(crate) fn talk_pointer(&mut self, mut talk: Talk, foot: Buttons, x: usize, y: usize, pressed: bool, wheel: i32) -> Outcome {
        if pressed { if let Some(key) = foot.choose(x, y, &mut talk.button) { return self.talk_key(talk, key); } }
        if wheel != 0 { talk.scrolls(3 * wheel as i64); } else if pressed && talk.area.contains(x, y) {
            if let Some(row) = talk.rows.get(talk.top + y - talk.area.y) { talk.nth = row.0; }
        } else { self.dialog = Some(Dialog::Talk(talk)); return Outcome::Ignored; }
        self.dialog = Some(Dialog::Talk(talk));
        Outcome::Redraw
    }
    pub(crate) fn draw_talk(&mut self, grid: &mut Grid, theme: &Theme) -> Buttons {
        self.talks_now();
        let Some(Dialog::Talk(mut talk)) = self.dialog.take() else { return Buttons::default() };
        let Some(comment) = self.remarks(talk.id) else { return Buttons::default() };
        let wide = grid.cols.saturating_sub(2).min(76);
        talk.narrow = wide < 74;
        let buttons = Talk::buttons(talk.narrow, comment.done);
        talk.button = talk.button.min(buttons.len() - 1);
        talk.rows = whole(comment, wide.saturating_sub(4).max(1), self.now);
        let high = talk.rows.len().clamp(1, grid.rows.saturating_sub(10).max(1));
        let (at, extent) = self.talks.all.iter().enumerate().find(|(_, one)| one.0 == talk.id).map_or((0, None), |(at, one)| (at + 1, Some(one.1)));
        let inner = dialog(grid, &format!("Comment {at} of {}{}", self.talks.all.len(), if comment.done { ", settled" } else { "" }), wide, high + 6, theme);
        grid.text_max(inner.x + 1, inner.y, &self.quoted(extent), inner.w.saturating_sub(2), theme.dialog);
        let first = talk.area.h == 0;
        talk.area = Rect::new(inner.x, inner.y + 2, inner.w, high.min(inner.h.saturating_sub(4)));
        if first { talk.shows(); }
        talk.scrolls(0);
        for (y, (nth, said, text)) in (talk.area.y..talk.area.bottom()).zip(talk.rows.iter().skip(talk.top)) {
            let style = if *said == Said::Head && *nth == talk.nth { theme.selected } else { theme.dialog };
            grid.text_padded(inner.x, y, &format!(" {text}"), inner.w, style);
        }
        // There is more above or below.
        for (more, y, sign) in [(talk.top > 0, talk.area.y, '▲'), (talk.top + talk.area.h < talk.rows.len(), talk.area.bottom().saturating_sub(1), '▼')] { if more { grid.put(inner.right().saturating_sub(1), y, sign, theme.dialog); } }
        let names: Vec<&str> = buttons.iter().map(|button| button.0).collect();
        let y = inner.bottom().saturating_sub(1);
        let taken = names.iter().map(|name| name.chars().count() + 5).sum::<usize>() - 1;
        let foot = Buttons::draw(grid, inner.x + inner.w.saturating_sub(taken) / 2, y, &names, Some(talk.button), theme.dialog, theme.selected);
        self.dialog = Some(Dialog::Talk(talk));
        foot
    }

    // --- Beside the text ---

    /// How many cells the cards take of a screen so wide.
    pub(crate) fn strip(&mut self, width: usize) -> usize {
        if !self.settings.comments || width < NARROW { return 0; }
        self.talks_now();
        if self.talks.all.is_empty() { 0 } else if width >= WIDE { 38 } else { 30 }
    }
    /// The comments whose words have a ground of their own: whether it is the one at the cursor. Those that are settled have none.
    pub(crate) fn tints(&mut self) -> Vec<(Id, Extent, bool)> {
        self.talks_now();
        if !self.settings.comments { return Vec::new(); }
        let open = self.talking();
        self.talks.all.iter().filter(|(id, _)| open == Some(*id) || self.editor.document.comments.get(id).is_some_and(|comment| !comment.done)).map(|(id, extent)| (*id, *extent, open == Some(*id))).collect()
    }
    /// All of them, with their ends.
    pub(crate) fn talks(&mut self) -> &[(Id, Extent)] { self.talks_now(); &self.talks.all }

    /// The cards, each beside the row its words begin at; those of `seen` are of the text that is on the screen. Gives the row
    /// of the open one, if it stands beside its words, and its colour.
    pub(crate) fn draw_cards(&mut self, grid: &mut Grid, strip: Rect, seen: &[(Id, usize)], ground: Style) -> Option<(usize, u32)> {
        self.talks.cards.clear();
        if strip.w == 0 { return None; }
        grid.fill(strip, ' ', ground);
        let (inks, open) = (self.view.inks, self.talking());
        let width = strip.w.saturating_sub(5).max(1);
        let mut all: Vec<(Id, usize, Vec<Row>)> = seen.iter().filter_map(|(id, row)| { let rows = card(self.remarks(*id)?, width, if open == Some(*id) { strip.h } else { 6 }, open == Some(*id), self.now); (!rows.is_empty()).then_some((*id, *row, rows)) }).collect();
        // Those of one row stand as their words do.
        all.sort_by_key(|one| (one.1, self.talks.all.iter().position(|talk| talk.0 == one.0)));
        let wants: Vec<(i32, i32)> = all.iter().map(|(_, row, rows)| (*row as i32, rows.len() as i32)).collect();
        let at = all.iter().position(|one| open == Some(one.0));
        let (places, mut beside, mut hidden) = (stacked(&wants, at, 1, strip.h as i32), None, 0);
        for ((id, row, rows), top) in all.iter().zip(places) {
            if top + rows.len() as i32 <= 0 || top >= strip.h as i32 { hidden += usize::from(top > 0); continue; }
            let here = open == Some(*id);
            let remarks = &self.editor.document.comments[id].said;
            let hue = self.ink(&remarks[0].who);
            if here && top == *row as i32 { beside = Some((strip.y + row, hue)); }
            for (nth, (remark, said, text)) in rows.iter().enumerate() {
                let y = top + nth as i32;
                if !(0..strip.h as i32).contains(&y) { continue; }
                let y = strip.y + y as usize;
                let paper = if here { inks.paper } else { inks.card };
                let ink = match said { Said::Head => self.ink(&remarks[*remark].who), Said::Words => inks.text, Said::More => inks.signs };
                grid.put(strip.x + 1, y, if here { ' ' } else { '▏' }, Style::new(hue, if here { hue } else { paper }));
                grid.text_padded(strip.x + 2, y, &format!(" {text}"), strip.w - 3, Style::new(ink, paper));
            }
            let from = top.max(0) as usize;
            let card = Rect::new(strip.x + 1, strip.y + from, strip.w - 2, (top + rows.len() as i32).min(strip.h as i32) as usize - from);
            self.talks.cards.push((card, *id));
        }
        if hidden > 0 { grid.text_max(strip.x + 1, strip.bottom() - 1, &format!("▼ {hidden} more"), strip.w - 2, ground); }
        beside
    }
    /// A press on a card goes to its comment; one more opens all of it.
    pub(crate) fn press_card(&mut self, x: usize, y: usize) -> Option<Outcome> {
        let id = self.talks.cards.iter().find(|(card, _)| card.contains(x, y))?.1;
        if self.talking() == Some(id) { return Some(self.opens(id, 0)); }
        let at = self.talks.all.iter().find(|one| one.0 == id)?.1.from;
        self.notice = None;
        Some(self.goes_to(id, at))
    }

    /// What is said when a step takes out words with all of what a comment is on.
    pub(crate) fn takes_talks(&self, back: Option<bool>, word: bool) -> Option<String> {
        let (editor, cursor) = (&self.editor, self.editor.cursor());
        // Where changes are recorded they stay on the words that were taken out.
        if editor.document.comments.is_empty() || editor.document.recording { return None; }
        let (from, to) = editor.selection().or_else(|| back.map(|back| editor.beside(cursor, back, word)).filter(|to| to.paragraph == cursor.paragraph).map(|to| (cursor.min(to), cursor.max(to))))?;
        gone_too(self.talks.all.iter().filter(|(_, extent)| from <= extent.from && extent.to <= to).count())
    }
}

