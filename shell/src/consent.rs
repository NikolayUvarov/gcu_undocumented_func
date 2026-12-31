//! The user's two yeses to an update (351-APP-0201, `update.wit` 2.2): what a release would fetch is shown, "download?"
//! asks before a byte of it is, and "install?" before the machine restarts into it. Each yes is for the version shown and
//! no other: when the channel or the other slot holds another one by then, the updater refuses with `changed`, and the
//! new one is shown and asked about anew. No answer is a no, and a no leaves things as they are. No system calls: the
//! updater's are `updatectl.rs`'; tested in tests/shell_host.rs.
use crate::updates::{self, Grouped, View, CHANGED, DENIED, OLDER};
use alloc::format;
use alloc::string::String;

/// What a version would stage, as `plan` answers it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Release { pub version: u64, pub minimum: u64, pub expires: String, pub files: u32, pub bytes: u64, pub changes_store: bool }

/// Why a call gave nothing: an `update.wit` error by its code, or no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal { Error(usize), Silent }

/// The updater's calls that the steps make, and the person they ask.
pub trait Desk {
    /// The version the channel offers above the running one.
    fn offered(&mut self) -> Result<u64, Refusal>;
    fn plan(&mut self, version: u64) -> Result<Release, Refusal>;
    fn fetch(&mut self, version: u64) -> Result<u64, Refusal>;
    fn apply(&mut self, version: u64, tries: u8) -> Result<(), Refusal>;
    fn say(&mut self, line: &str);
    fn ask(&mut self, question: &str) -> bool;
}

/// How often a channel that moves while its release is being read is read again before the user is told to come back.
const AGAIN: usize = 3;

fn refused(desk: &mut impl Desk, refusal: Refusal) {
    desk.say(match refusal { Refusal::Error(code) => updates::error(code), Refusal::Silent => "THE UPDATER DOES NOT ANSWER" });
}

/// What the channel offers and what it would fetch, shown; None: nothing newer, or why not is said.
pub fn show(desk: &mut impl Desk, running: u64) -> Option<Release> {
    for _ in 0..AGAIN {
        let release = match desk.offered().and_then(|version| desk.plan(version)) {
            Ok(release) => release,
            Err(Refusal::Error(CHANGED)) => continue,
            Err(refusal) => { refused(desk, refusal); return None; }
        };
        desk.say(&format!("VERSION {} (RUNNING {}), MINIMUM {}, EXPIRES {}", release.version, updates::Version(running), updates::Version(release.minimum), release.expires));
        desk.say(&format!("{} FILES, {} BYTES AT THE MOST: WHAT THE DISK HOLDS OF THEM ALREADY IS NOT FETCHED", release.files, Grouped(release.bytes)));
        if release.changes_store { desk.say("ITS PROGRAMS READ ANOTHER LAYOUT OF THE BLOCK STORE: WHAT THE STORE KEEPS WOULD BE LOST"); }
        return Some(release);
    }
    desk.say("THE CHANNEL CHANGES WHILE IT IS READ: ASK AGAIN LATER");
    None
}

/// The first yes: the release shown and fetched once the user agrees; None when nothing was staged.
pub fn download(desk: &mut impl Desk, view: &View) -> Option<Release> {
    loop {
        let release = show(desk, view.running)?;
        if view.staged == release.version { desk.say(&format!("VERSION {} IS STAGED IN SLOT {} ALREADY", release.version, updates::other(view.slot))); return Some(release); }
        if !desk.ask(&format!("DOWNLOAD VERSION {} INTO SLOT {}? NOTHING IS INSTALLED YET.", release.version, updates::other(view.slot))) {
            desk.say("NOT DOWNLOADED");
            return None;
        }
        match desk.fetch(release.version) {
            Ok(version) => { desk.say(&format!("VERSION {} STAGED IN THE OTHER SLOT", version)); return Some(release); }
            // Another one is published by now: nothing of it is fetched on a yes to the one before.
            Err(Refusal::Error(CHANGED)) => desk.say("THE CHANNEL NAMES ANOTHER VERSION NOW: NOTHING FETCHED"),
            Err(refusal) => { refused(desk, refusal); return None; }
        }
    }
}

/// The second yes: version `version`, staged in the other slot, booted on trial once the user agrees. A release whose
/// programs read another layout of the store is refused to the first yes by the updater (310-UPD-0066), so that is asked too.
pub fn install(desk: &mut impl Desk, view: &View, version: u64, tries: u8, changes_store: bool) {
    let mut question = String::new();
    updates::apply_question(&mut question, &View { staged: version, ..*view }, tries);
    if !desk.ask(&question) { desk.say(&format!("NOT APPLIED: VERSION {} STAYS STAGED IN SLOT {}", version, updates::other(view.slot))); return; }
    let mut done = desk.apply(version, tries);
    if done == Err(Refusal::Error(DENIED)) && changes_store {
        if !desk.ask(&format!("VERSION {} WRITES THE BLOCK STORE ANEW AND WHAT IT KEEPS IS LOST. APPLY IT ALL THE SAME?", version)) {
            desk.say(&format!("NOT APPLIED: VERSION {} STAYS STAGED IN SLOT {}", version, updates::other(view.slot)));
            return;
        }
        done = desk.apply(version, tries);
    }
    match done { Ok(()) => desk.say(&format!("THE MACHINE RESTARTS INTO SLOT {} ON TRIAL", updates::other(view.slot))), Err(refusal) => refused(desk, refusal) }
}

/// `update install`: both steps, or the second alone where the channel offers nothing above what is staged.
pub fn both(desk: &mut impl Desk, view: &View, tries: u8) {
    if view.staged > view.running {
        // The channel may name a newer one than the slot holds; one that does not answer keeps nobody from what is staged.
        match desk.offered() {
            Ok(version) if version > view.staged => {}
            Err(Refusal::Silent) => return refused(desk, Refusal::Silent),
            other => {
                if let Err(refusal) = other { if refusal != Refusal::Error(OLDER) { refused(desk, refusal); } }
                return install(desk, view, view.staged, tries, false);
            }
        }
    }
    if let Some(release) = download(desk, view) { install(desk, view, release.version, tries, release.changes_store); }
}
