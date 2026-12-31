//! What is typed and not saved (258-APP-0340): kept beside the work in the program's own directory, and offered when its file
//! is opened again; the settings, which are there too. No system calls: tested on the host by tests/write_screen_host.rs.
use crate::doc::Document;
use crate::packed::{pack, unpack};
use crate::rows::INKS;
use crate::screen::{Dialog, File, Outcome, Screen, Then};
use crate::settings::{Settings, NAME, READ};
use alloc::format;
use alloc::string::String;
use mind::chooser::same;
use mind::unsaved::{contents, saved, Answer, Kept, Keeper, Now, Offer, Own};

/// The screen's part in it: the records, and what is to be done when the program's directory is at hand.
pub struct Keeping {
    pub(crate) records: Keeper,
    /// A record of the document shown was looked for.
    asked: bool,
    listing: bool,
    answer: Option<(Offer, Answer)>,
    /// The record whose file is being opened.
    taking: Option<Offer>,
    // Whether the settings were read, are to be written, and could not be.
    read: bool,
    due: bool,
    failed: bool,
}

impl Default for Keeping { fn default() -> Self { Self { records: Keeper::new(crate::packed::FORM), asked: false, listing: false, answer: None, taking: None, read: false, due: false, failed: false } } }

impl Screen {
    /// Keeps what was typed and not saved, a part at a time: called whenever there is no key to answer.
    pub fn keep(&mut self, now: usize, own: &mut dyn Own) -> Kept {
        let mut kept = Kept::default();
        self.keep_settings(own, &mut kept);
        if let Some((offer, answer)) = self.keeping.answer.take() { let told = self.answered(offer, answer, own); kept.told.push(told); kept.shown = true; }
        if core::mem::take(&mut self.keeping.listing) { self.list_kept(own, &mut kept); kept.shown = true; }
        if self.asks_kept() { kept.shown |= self.look_kept(own, &mut kept); }
        kept.shown |= self.asks_name();
        let whole = || Some(pack(&self.editor.document, self.editor.cursor()));
        let version = (self.settings.texts && self.editor.modified()).then_some(self.editor.version);
        let document = Now { path: &self.file.path, stamp: self.file.stamp.flatten(), version, whole: &whole };
        if let Some(why) = self.keeping.records.keep(now, own, &document, &mut kept) { self.say(false, format!("What is typed is not kept for a crash: {why}")); }
        kept
    }
    /// Who writes the records: a number that another run of the program does not have.
    pub fn keeps_as(&mut self, writer: u64) { self.keeping.records.by(writer); }
    /// Whether a record of the document shown is still to be looked for: before a key is answered.
    pub fn asks_kept(&self) -> bool { !self.keeping.asked && !self.busy() }
    /// The program ends, the document saved or given up.
    pub fn leave(&mut self, own: &mut dyn Own) {
        self.keeping.records.leave(own);
        self.keep_settings(own, &mut Kept::default());
    }
    // Another document is shown. The record it was opened for is offered.
    pub(crate) fn begins_keeping(&mut self) {
        self.keeping.records.close();
        let taking = self.keeping.taking.take();
        self.keeping.asked = taking.is_some();
        if let Some(offer) = taking { self.dialog = Some(Dialog::Kept(offer, 0)); }
    }
    // A file could not be opened: what was not saved of it goes into a new document.
    pub(crate) fn takes_without_file(&mut self) { if self.keeping.taking.is_some() { self.opened(Document::default(), File::default(), String::new()); } }

    // Whether there is a record of this document; the newest one that is whole and has something else than the file is offered.
    fn look_kept(&mut self, own: &mut dyn Own, kept: &mut Kept) -> bool {
        self.keeping.asked = true;
        // Not over what is typed already.
        if self.editor.modified() { return false; }
        let offers = self.keeping.records.records(own, kept);
        let others = offers.iter().filter(|offer| !same(&offer.head.path, &self.file.path)).count();
        for offer in offers {
            if !same(&offer.head.path, &self.file.path) { continue; }
            // One that is not whole was cut off, unless another run of the program is at it.
            let Some((document, _)) = contents(own, &offer).and_then(|bytes| unpack(&bytes)) else { offer.cut(own); continue };
            if self.editor.document.same(&document) { offer.drop(own); continue; }
            self.dialog = Some(Dialog::Kept(offer, 0));
            return true;
        }
        if !self.file.path.is_empty() || others == 0 { return false; }
        self.say(true, format!("{} not saved last time: Menu, File, Not saved", if others == 1 { String::from("A document was") } else { format!("{others} documents were") }));
        true
    }
    fn list_kept(&mut self, own: &mut dyn Own, kept: &mut Kept) {
        let offers = self.keeping.records.records(own, kept);
        if offers.is_empty() { return self.say(true, "There is no document that was not saved"); }
        self.dialog = Some(Dialog::NotSaved(offers, Default::default()));
    }
    pub(crate) fn lists_kept(&mut self) { self.keeping.listing = true; }
    pub(crate) fn answers_kept(&mut self, offer: Offer, answer: Answer) { self.keeping.answer = Some((offer, answer)); }
    // One chosen among all: it is offered in its file, which is opened first.
    pub(crate) fn take_up(&mut self, offer: Offer) -> Outcome {
        let path = offer.head.path.clone();
        if same(&path, &self.file.path) && !self.editor.modified() { self.dialog = Some(Dialog::Kept(offer, 0)); return Outcome::Redraw; }
        self.keeping.taking = Some(offer);
        self.then(if path.is_empty() { Then::New } else { Then::Open(path) })
    }
    // What was chosen is not opened after all.
    pub(crate) fn takes_nothing(&mut self) { self.keeping.taking = None; }

    fn answered(&mut self, offer: Offer, answer: Answer, own: &mut dyn Own) -> String {
        let name = String::from(offer.name());
        match answer {
            Answer::Later => format!("LEFT {name}"),
            // There may be another one.
            Answer::Drop => { offer.drop(own); self.keeping.asked = false; format!("THROWN AWAY: {name}") }
            Answer::Restore => {
                let Some((document, cursor)) = contents(own, &offer).and_then(|bytes| unpack(&bytes)) else { self.say(false, "It can no longer be read"); return format!("NOT READ: {name}") };
                self.editor.restore(document, cursor);
                self.follows(true);
                // Its record goes on being this document's.
                self.keeping.records.taken(&offer, self.editor.version, own);
                self.say(true, if self.file.path.is_empty() { "What was not saved is back" } else { "What was not saved is back; Ctrl+U shows the file as it is" });
                format!("RESTORED FROM {name}")
            }
        }
    }

    // --- Settings ---

    // Reads the settings once, and writes them when they have changed.
    fn keep_settings(&mut self, own: &mut dyn Own, kept: &mut Kept) {
        if !core::mem::replace(&mut self.keeping.read, true) {
            let mut text = alloc::vec![0; READ];
            let got = saved(own, NAME, &mut text);
            let (settings, wrong) = Settings::read(&String::from_utf8_lossy(&text[..got]));
            if let Some(line) = wrong { kept.told.push(format!("SETTINGS: LINE {line} LEFT OUT")); }
            kept.shown |= settings != self.settings;
            self.settings = settings;
            self.spelling.own(&self.settings.words);
            self.view.recolour(&INKS[usize::from(self.settings.night)], self.settings.comments);
        }
        if !core::mem::take(&mut self.keeping.due) { return; }
        match own.put(NAME, self.settings.text().as_bytes()) {
            Ok(()) => { self.keeping.failed = false; kept.told.push(String::from("SETTINGS WRITTEN")); }
            Err(why) => {
                kept.told.push(format!("SETTINGS NOT WRITTEN: {why}"));
                if !core::mem::replace(&mut self.keeping.failed, true) { self.say(false, format!("This holds until write is left: {why}")); kept.shown = true; }
            }
        }
    }
    /// One of the settings changed: it holds from now on, and is written when the program's directory is at hand.
    pub(crate) fn setting(&mut self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings);
        self.keeping.due = true;
        self.view.recolour(&INKS[usize::from(self.settings.night)], self.settings.comments);
        self.follows(true);
    }
}
