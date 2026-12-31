//! What is in the book and not saved (000-APP-0390): kept beside the work in the program's own directory, and offered when
//! its file is opened again. No system calls: tested on the host by tests/calc_screen_host.rs.
use crate::chooser::same;
use crate::screen::{Dialog, Outcome, Screen};
use crate::unsaved::{contents, Answer, Kept, Keeper, Now, Offer, Own, MOST};
use crate::wire::{pack, unpack, FORM};
use alloc::format;
use alloc::string::String;

/// The screen's part in it: the records, and what is to be done when the program's directory is at hand.
pub struct Keeping {
    records: Keeper,
    /// A record of the book shown was looked for.
    asked: bool,
    listing: bool,
    answer: Option<(Offer, Answer)>,
    /// The record whose file is being opened.
    taking: Option<Offer>,
}

impl Default for Keeping { fn default() -> Self { Self { records: Keeper::new(FORM), asked: false, listing: false, answer: None, taking: None } } }

impl Screen {
    /// Keeps what was changed and not saved, a part at a time: called whenever there is no key to answer.
    pub fn keep(&mut self, now: usize, own: &mut dyn Own) -> Kept {
        let mut kept = Kept::default();
        if let Some((offer, answer)) = self.keeping.answer.take() { let told = self.answered(offer, answer, own); kept.told.push(told); kept.shown = true; }
        if core::mem::take(&mut self.keeping.listing) { self.list_kept(own, &mut kept); kept.shown = true; }
        if self.asks_kept() { kept.shown |= self.look_kept(own, &mut kept); }
        let work = &self.work;
        let whole = || pack(&work.book, work.place.cursor, MOST);
        let book = Now { path: &self.file.path, stamp: self.file.stamp.flatten(), version: work.modified().then(|| work.now()), whole: &whole };
        if let Some(why) = self.keeping.records.keep(now, own, &book, &mut kept) { self.say(false, format!("What is not saved is not kept for a crash: {why}")); }
        kept
    }
    /// Who writes the records: a number that another run of the program does not have.
    pub fn keeps_as(&mut self, writer: u64) { self.keeping.records.by(writer); }
    /// Whether a record of the book shown is still to be looked for: before a key is answered.
    pub fn asks_kept(&self) -> bool { !self.keeping.asked && !self.waits() && !self.menu.open }
    /// The program ends, the book saved or given up.
    pub fn leave(&mut self, own: &mut dyn Own) { self.keeping.records.leave(own); }
    // Another book is shown. The record it was opened for is offered.
    pub(crate) fn begins_keeping(&mut self) {
        self.keeping.records.close();
        let taking = self.keeping.taking.take();
        self.keeping.asked = taking.is_some();
        if let Some(offer) = taking { self.dialog = Some(Dialog::Kept(offer, 0)); }
    }

    // Whether there is a record of this book: the newest one that is whole is offered.
    fn look_kept(&mut self, own: &mut dyn Own, kept: &mut Kept) -> bool {
        self.keeping.asked = true;
        // Not over what is changed already.
        if self.work.modified() || self.entry.is_some() { return false; }
        let offers = self.keeping.records.records(own, kept);
        let others = offers.iter().filter(|offer| !same(&offer.head.path, &self.file.path)).count();
        for offer in offers {
            if !same(&offer.head.path, &self.file.path) { continue; }
            // One that is not whole was cut off, unless another run of the program is at it.
            if contents(own, &offer).is_none() { offer.cut(own); continue; }
            self.dialog = Some(Dialog::Kept(offer, 0));
            return true;
        }
        if !self.file.path.is_empty() || others == 0 { return false; }
        self.say(true, format!("{} not saved last time: F9, File, Not saved last time", if others == 1 { String::from("A book was") } else { format!("{others} books were") }));
        true
    }
    fn list_kept(&mut self, own: &mut dyn Own, kept: &mut Kept) {
        let offers = self.keeping.records.records(own, kept);
        if offers.is_empty() { return self.say(true, "There is no book that was not saved"); }
        self.dialog = Some(Dialog::NotSaved(offers, Default::default()));
    }
    pub(crate) fn lists_kept(&mut self) { self.keeping.listing = true; }
    pub(crate) fn answers_kept(&mut self, offer: Offer, answer: Answer) { self.keeping.answer = Some((offer, answer)); }
    // One chosen among all, the book before it saved or given up: it is offered in its file, which is opened first.
    pub(crate) fn takes(&mut self, offer: Offer) -> Option<Outcome> {
        let path = offer.head.path.clone();
        self.keeping.taking = Some(offer);
        (!path.is_empty()).then_some(Outcome::Open(path))
    }
    // Its file could not be opened: what was not saved of it goes into a new book.
    pub(crate) fn takes_without_file(&mut self) -> bool { self.keeping.taking.is_some() }

    fn answered(&mut self, offer: Offer, answer: Answer, own: &mut dyn Own) -> String {
        let name = String::from(offer.name());
        match answer {
            Answer::Later => format!("LEFT {name}"),
            // There may be another one.
            Answer::Drop => { offer.drop(own); self.keeping.asked = false; format!("THROWN AWAY: {name}") }
            Answer::Restore => {
                let Some((book, at)) = contents(own, &offer).and_then(|bytes| unpack(&bytes)) else { self.say(false, "It can no longer be read"); return format!("NOT READ: {name}") };
                self.work.restore(book, at);
                self.shows_another();
                // Its record goes on being this book's.
                self.keeping.records.taken(&offer, self.work.now(), own);
                self.say(true, if self.file.path.is_empty() { "What was not saved is back" } else { "What was not saved is back; Ctrl+U shows the file as it is" });
                format!("RESTORED FROM {name}")
            }
        }
    }
}
