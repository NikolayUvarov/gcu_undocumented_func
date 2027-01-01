//! `update`'s calls (351-APP-0029): the updater through the shell's client in `SLOT_UPDATE` (ABI 12, 351-KRN-0116), which
//! no program gets; the command line and the text are `updates.rs`', the user's two yeses `consent.rs`' (351-APP-0201).
//! What the updater finds by itself is said above the prompt and kept for `wm`'s mark (`found.rs`).
use crate::consent::{self, Desk, Refusal, Release};
use crate::found::{self, Found};
use crate::updates::{self, Asked, View};
use core::fmt::Write;
use mind::idl::update::{self, State};
use mind::ipc::Endpoint;

const UPDATER: Endpoint = Endpoint(mind::abi::SLOT_UPDATE);

/// How long the updater is waited for when it is asked what it found: it answers at once unless it checks or fetches.
const LOOK_MS: u32 = 250;
/// How soon a line that found the console busy is tried again.
const WAIT_MS: u64 = 500;

/// What the updater had found when last asked, whether that is still to be said and from when, when it is asked next, and how
/// many looks gave nothing since.
pub struct Seen { found: Option<Found>, unsaid: bool, say: u64, due: u64, missed: u32 }

impl Seen { pub const fn new() -> Seen { Seen { found: None, unsaid: false, say: 0, due: 0, missed: 0 } } }

/// Whether this shell holds a client of the updater.
pub fn holds() -> bool { mind::dev::cap_info(mind::abi::SLOT_UPDATE).0 == mind::abi::CAP_KIND_ENDPOINT }

// What there is to look at now; None while the updater is busy or gone, and while the running slot is on trial.
fn look() -> Option<Found> {
    if !holds() { return None; }
    mind::idl::wire::with_timeout(LOOK_MS, || {
        let (state, held) = (update::status(UPDATER).ok()?, update::metadata(UPDATER).ok()?);
        // The slot before reads the same file if the trial is refused, so nothing is written until it is confirmed (801-UPD-0041, S3).
        if updates::on_trial(&view(&state)) { return None; }
        Some(Found::new(state.slot, state.running, held.version, held.checked && !held.expired, state.staged))
    })
}

/// Each `updates::next`: what the updater found kept for `wm`'s mark when it changed, whatever runs; and said once on the
/// console shown, above its prompt, once nothing is in the way.
pub fn tend(shell: &mut crate::Shell, now: u64) {
    if now >= shell.update.due {
        let seen = look();
        shell.update.missed = if seen.is_some() { 0 } else { shell.update.missed.saturating_add(1) };
        shell.update.due = if holds() { now + updates::next(shell.update.missed) } else { u64::MAX };
        if let Some(found) = seen.filter(|found| shell.update.found != Some(*found)) { keep(shell, found); }
    }
    if !shell.update.unsaid || now < shell.update.say { return; }
    let back = shell.active;
    shell.activate(shell.shown);
    if shell.occupied() {
        shell.update.say = now + WAIT_MS;
    } else if let Some(line) = shell.update.found.as_ref().and_then(found::notice) {
        shell.update.unsaid = false;
        mind::println!("[SHELL] {}", line);
        crate::flowctl::say(shell, |term| { if term.position().col != 0 { term.print_char(b'\n'); } let _ = writeln!(term, "{}", line); });
        shell.prompt();
        shell.term.render(None);
    }
    shell.activate(back);
}

// What was found, in its file. The one of a boot before this may name what runs by now, so it is written over then too.
fn keep(shell: &mut crate::Shell, found: Found) {
    if found.any() || mind::fs::File::open(found::FILE).is_ok() {
        let _ = mind::fs::mkdir(found::DIR);
        let text = found::text(&found);
        let written = mind::fs::File::create(found::FILE).is_ok_and(|mut file| file.write_at(0, text.as_bytes()) == Ok(text.len()));
        mind::println!("[SHELL] UPDATE: OFFERED {}, STAGED {}: {}{}", found.offered, found.staged, found::FILE, if written { "" } else { " NOT WRITTEN" });
    }
    shell.update.unsaid = found.any();
    shell.update.found = Some(found);
}

// An answer of the updater's, or why there is none.
fn answer<T>(reply: mind::sys::Result<Result<T, update::Error>>) -> Result<T, Refusal> {
    match reply { Ok(Ok(value)) => Ok(value), Ok(Err(error)) => Err(Refusal::Error(error as usize)), Err(_) => Err(Refusal::Silent) }
}

// The updater and the person at this console.
struct Console<'a>(&'a mut crate::Shell);

impl Console<'_> {
    fn waits(&mut self, line: &str) { self.say(line); self.0.term.render(None); }
}

impl Desk for Console<'_> {
    fn offered(&mut self) -> Result<u64, Refusal> { answer(update::check(UPDATER)).map(|offer| offer.version) }
    fn plan(&mut self, version: u64) -> Result<Release, Refusal> {
        answer(update::plan(UPDATER, version)).map(|plan| Release { version: plan.version, minimum: plan.minimum, expires: plan.expires.as_str().into(), files: plan.files, bytes: plan.bytes, changes_store: plan.changes_store })
    }
    fn fetch(&mut self, version: u64) -> Result<u64, Refusal> {
        mind::println!("[SHELL] UPDATE FETCH: THE OPERATOR AGREED TO FETCH VERSION {}", version);
        // The updater answers when every file is staged: the shell waits for it.
        self.waits("FETCHING INTO THE OTHER SLOT; THE SHELL WAITS FOR THE UPDATER");
        answer(update::fetch_version(UPDATER, version))
    }
    fn apply(&mut self, version: u64, tries: u8) -> Result<(), Refusal> {
        mind::println!("[SHELL] UPDATE APPLY: THE OPERATOR AGREED TO BOOT VERSION {} ON TRIAL", version);
        let done = answer(update::apply_version(UPDATER, &update::StagedTrial { version, tries }));
        // Why it was refused is in the updater's words: another layout of the store, say (310-UPD-0066).
        if done == Err(Refusal::Error(updates::DENIED)) {
            if let Some(why) = update::status(UPDATER).ok().filter(|state| !state.failure.as_str().is_empty()) { self.say(why.failure.as_str()); }
        }
        done
    }
    fn say(&mut self, line: &str) { let _ = writeln!(self.0.term, "UPDATE: {}", line); }
    fn ask(&mut self, question: &str) -> bool { crate::msh::ask(self.0, question) }
}

fn view(state: &State) -> View<'_> {
    View { slot: state.slot, trial: state.trial, running: state.running, recorded: state.recorded, confirmed: state.confirmed, staged: state.staged, failure: state.failure.as_str() }
}

fn failed(shell: &mut crate::Shell, error: update::Error) { let _ = writeln!(shell.term, "UPDATE: {}", updates::error(error as usize)); }

fn silent(shell: &mut crate::Shell) { let _ = writeln!(shell.term, "UPDATE: THE UPDATER DOES NOT ANSWER"); }

// `update [status|kept|check|plan|fetch [version]|apply [tries]|install|rollback]`: a release is fetched and applied for
// the version the operator agreed to at this console, or named; apply, install and rollback restart the machine.
pub fn command(shell: &mut crate::Shell, args: &[u8]) {
    let asked = match updates::parse(core::str::from_utf8(args).unwrap_or("")) { Ok(asked) => asked, Err(usage) => { let _ = writeln!(shell.term, "{}", usage); return } };
    if !holds() {
        let _ = writeln!(shell.term, "UPDATE: THIS SHELL HOLDS NO CLIENT OF THE UPDATER (SLOT_UPDATE): THIS BUILD HAS NO UPDATER");
        return;
    }
    let updater = UPDATER;
    // What is found is another by the end of these: it is asked again soon.
    (shell.update.due, shell.update.missed) = (0, 0);
    match asked {
        Asked::Status => {
            match update::status(updater) { Ok(state) => updates::state(&mut shell.term, &view(&state)), Err(_) => return silent(shell) }
            match update::metadata(updater) {
                Ok(held) => updates::channel(&mut shell.term, held.channel.as_str(), held.version, held.minimum, held.expires.as_str(), held.expired, held.checked),
                Err(_) => silent(shell),
            }
        }
        // The releases the block store keeps for the updater (update.wit 1.5, 351-APP-0132).
        Asked::Kept => match update::kept(updater) {
            Ok(list) => {
                let roots: alloc::vec::Vec<alloc::string::String> = list.as_slice().iter().map(|r| match mind::cid::Cid::from_bytes(r.root.as_slice()) {
                    Ok(cid) => alloc::format!("{}", cid),
                    Err(_) => alloc::string::String::from("NOT A CID"),
                }).collect();
                let releases: alloc::vec::Vec<updates::Kept> = list.as_slice().iter().zip(&roots)
                    .map(|(r, root)| updates::Kept { version: r.version, pin: r.pin, root: root.as_str(), bytes: r.bytes }).collect();
                updates::kept(&mut shell.term, &releases);
            }
            Err(_) => silent(shell),
        },
        Asked::Check => match update::check(updater) {
            Ok(Ok(offer)) => updates::offer(&mut shell.term, offer.channel.as_str(), offer.version, offer.minimum, offer.expires.as_str(), offer.running),
            Ok(Err(error)) => failed(shell, error),
            Err(_) => silent(shell),
        },
        Asked::Plan | Asked::Fetch(_) | Asked::Install => {
            let Ok(state) = update::status(updater) else { return silent(shell) };
            let (shown, unasked) = (view(&state), shell.unasked && !shell.console_link);
            if let Some(code) = updates::refused(&shown).filter(|_| asked != Asked::Plan) { let _ = writeln!(shell.term, "UPDATE: {}", updates::error(code)); return; }
            let mut desk = Console(shell);
            match asked {
                Asked::Plan => { consent::show(&mut desk, shown.running); }
                Asked::Install => consent::both(&mut desk, &shown, updates::TRIES),
                // The version typed is the word given: no question, so that a script or a line from elsewhere can fetch.
                Asked::Fetch(Some(version)) => match desk.fetch(version) {
                    Ok(version) => desk.say(&alloc::format!("VERSION {} STAGED IN THE OTHER SLOT; UPDATE APPLY BOOTS IT ON TRIAL", version)),
                    Err(Refusal::Error(code)) => desk.say(updates::error(code)),
                    Err(Refusal::Silent) => silent(desk.0),
                },
                _ => match consent::download(&mut desk, &shown) {
                    Some(_) => desk.say("UPDATE APPLY BOOTS IT ON TRIAL"),
                    None if unasked => desk.say("UPDATE FETCH <VERSION> FETCHES THE VERSION NAMED WITHOUT A QUESTION"),
                    None => {}
                },
            }
        }
        Asked::Apply(_) | Asked::Rollback => {
            let Ok(state) = update::status(updater) else { return silent(shell) };
            let (shown, apply) = (view(&state), matches!(asked, Asked::Apply(_)));
            if let Some(code) = updates::refused(&shown) { let _ = writeln!(shell.term, "UPDATE: {}", updates::error(code)); return; }
            // The version staged is the one the question names. After a restart it is not known, and the updater takes what
            // the other slot holds.
            if let (Asked::Apply(tries), version @ 1..) = (asked, shown.staged) { return consent::install(&mut Console(shell), &shown, version, tries, false); }
            let mut question = alloc::string::String::new();
            match asked { Asked::Apply(tries) => updates::apply_question(&mut question, &shown, tries), _ => updates::rollback_question(&mut question, &shown) }
            let into = updates::other(shown.slot);
            if !crate::msh::ask(shell, &question) { let _ = writeln!(shell.term, "UPDATE: NOT {}", if apply { "APPLIED" } else { "ROLLED BACK" }); return; }
            mind::println!("[SHELL] UPDATE {}: THE OPERATOR AGREED TO BOOT SLOT {} ON TRIAL", if apply { "APPLY" } else { "ROLLBACK" }, into);
            let done = match asked { Asked::Apply(tries) => update::apply(updater, tries), _ => update::rollback(updater) };
            match done {
                Ok(Ok(())) => { let _ = writeln!(shell.term, "UPDATE: THE MACHINE RESTARTS INTO SLOT {} ON TRIAL", into); }
                Ok(Err(error)) => failed(shell, error),
                Err(_) => silent(shell),
            }
        }
    }
}
