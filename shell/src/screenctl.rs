//! The shell's `screen` (213-APP-0158, for 213-KRN-0273; 177-APP-0094): the desk's screens (`display.wit` 1.7
//! `screens`), where each stands (`place`), the second screen as the compositor shows it (1.4 `mirror`) and its fit
//! (`mirror-fit`), through the shell's own client in SLOT_DISPLAY, which has no badge; the fit and the places kept in
//! data/displays.txt and set again at the shell's start. The first screen's modes as the loader listed them (handoff
//! 46), and the one it starts in, kept in the same file for the loader (000-APP-0111, 177-APP-0127).
use crate::clockzone::Load;
use crate::screens::{self, Align, Asked, Fit, Side};
use crate::Shell;
use core::fmt::Write;
use mind::abi::SLOT_DISPLAY;
use mind::idl::display as idl;
use mind::ipc::Endpoint;

const DISPLAY: Endpoint = Endpoint(SLOT_DISPLAY);

fn ours(fit: Fit) -> idl::Fit { match fit { Fit::Keep => idl::Fit::Keep, Fit::Stretch => idl::Fit::Stretch } }
fn theirs(fit: idl::Fit) -> Fit { match fit { idl::Fit::Keep => Fit::Keep, idl::Fit::Stretch => Fit::Stretch } }

// A place as display.wit 1.7 takes it.
fn put(place: &screens::Place) -> mind::sys::Result<Result<(), idl::DeskError>> {
    let side = match place.side { Side::RightOf => idl::Side::RightOf, Side::LeftOf => idl::Side::LeftOf, Side::Below => idl::Side::Below, Side::Above => idl::Side::Above };
    let align = match place.align { Align::Start => idl::Align::Start, Align::End => idl::Align::End };
    idl::place(DISPLAY, &place.name, side, &place.other, align)
}

// The desk's screens in words, or why the compositor gives none.
fn desk() -> alloc::vec::Vec<alloc::string::String> {
    match idl::screens(DISPLAY) {
        Ok(d) => {
            let shown: alloc::vec::Vec<screens::Shown> = d.screens.as_slice().iter()
                .map(|s| screens::Shown { name: s.name.as_str(), width: s.width, height: s.height, x: s.x, y: s.y, first: s.first }).collect();
            screens::desk(&shown, d.width, d.height, d.generation)
        }
        Err(mind::sys::Error::Invalid) => alloc::vec![alloc::string::String::from("SCREEN: THE COMPOSITOR DOES NOT KNOW SCREENS: IT IS OLDER THAN DISPLAY.WIT 1.7")],
        Err(_) => alloc::vec![alloc::string::String::from("SCREEN: THE COMPOSITOR DOES NOT ANSWER")],
    }
}

// The file changed by `change`, or made as `fresh` where it is missing; every line it does not set kept.
fn keep(change: impl Fn(&str) -> alloc::string::String, fresh: impl Fn() -> alloc::string::String) -> Result<(), &'static str> {
    match read() {
        Ok(old) => Ok(change(&old)),
        Err("NOT FOUND") => Ok(fresh()),
        Err(why) => Err(why),
    }.and_then(|text| mind::fs::File::create(screens::FILE).and_then(|mut f| f.write_at(0, text.as_bytes())).map(drop).map_err(crate::files::text))
}

// The second screen in words, or why the compositor gives none.
fn second() -> alloc::string::String {
    match idl::mirror(DISPLAY) {
        Ok(Ok(m)) => screens::second(Some((m.width, m.height, theirs(m.fit), m.picture_width, m.picture_height))),
        Ok(Err(idl::Error::NoScreen)) => screens::second(None),
        Ok(Err(error)) => alloc::format!("SCREEN: THE COMPOSITOR REFUSED MIRROR: {:?}", error),
        Err(mind::sys::Error::Invalid) => alloc::string::String::from("SCREEN: THE COMPOSITOR DOES NOT KNOW MIRROR: IT IS OLDER THAN DISPLAY.WIT 1.4"),
        Err(_) => alloc::string::String::from("SCREEN: THE COMPOSITOR DOES NOT ANSWER"),
    }
}

/// `screen [second [keep|stretch]]`, `screen place NAME SIDE OTHER [start|end]`, `screen modes`, `screen mode
/// WIDTHxHEIGHT|auto` (000-APP-0111, 177-APP-0127).
pub fn command(shell: &mut Shell, args: &[u8]) {
    let asked = match screens::parse(core::str::from_utf8(args).unwrap_or("")) { Ok(asked) => asked, Err(usage) => { let _ = writeln!(shell.term, "{}", usage); return } };
    let fit = match asked {
        Asked::Desk => {
            for line in desk() { let _ = writeln!(shell.term, "{}", line); }
            let _ = writeln!(shell.term, "{}", second());
            return;
        }
        Asked::Show => { let _ = writeln!(shell.term, "{}", second()); return }
        Asked::Place(place) => return place_command(shell, &place),
        Asked::Modes => {
            for line in screens::modes(&modes(), read().ok().and_then(|text| screens::file_mode(&text))) { let _ = writeln!(shell.term, "{}", line); }
            return;
        }
        Asked::Mode(mode) => return mode_command(shell, mode),
        Asked::Fit(fit) => fit,
    };
    match idl::mirror_fit(DISPLAY, ours(fit)) {
        Ok(Ok(())) => {
            // Its own line replaced, every other line of the file kept (the places, 213-DRV-0099's).
            let kept = keep(|old| screens::updated(old, fit), || screens::text(fit));
            let line = screens::chosen(fit, kept);
            let _ = writeln!(shell.term, "{}", line);
            mind::println!("[SHELL] {}", line);
            let _ = writeln!(shell.term, "{}", second());
        }
        Ok(Err(error)) => { let _ = writeln!(shell.term, "SCREEN: THE COMPOSITOR REFUSED THE FIT: {:?}", error); }
        Err(mind::sys::Error::Invalid) => { let _ = writeln!(shell.term, "SCREEN: THE COMPOSITOR DOES NOT KNOW MIRROR-FIT: IT IS OLDER THAN DISPLAY.WIT 1.4"); }
        Err(_) => { let _ = writeln!(shell.term, "SCREEN: THE COMPOSITOR DOES NOT ANSWER"); }
    }
}

// The first screen's modes as the loader handed them over (handoff 46, 100004-KRN-0324), from the info page.
fn modes() -> screens::Modes {
    let info = mind::sys::info_address() as *const mind::abi::BootInfo;
    // SAFETY: the kernel maps the handoff read-only at the info page of every task, whose ABI mind::entry checked.
    let info = unsafe { &*info };
    let count = (info.screen_mode_count as usize).min(info.screen_modes.len());
    let choice = match info.screen_choice { mind::abi::SCREEN_SET => screens::Choice::Set, mind::abi::SCREEN_NOT_LISTED => screens::Choice::NotListed, _ => screens::Choice::Auto };
    screens::Modes::from_words(&info.screen_modes[..count], (info.width, info.height), info.screen_asked, choice)
}

// `screen mode WIDTHxHEIGHT|auto`: a listed mode, or auto, kept in the file for the loader at the next start.
fn mode_command(shell: &mut Shell, mode: Option<(u16, u16)>) {
    if let Some(why) = screens::mode_refused(&modes(), mode) { let _ = writeln!(shell.term, "{}", why); return; }
    let kept = keep(|old| screens::with_mode(old, mode), || screens::with_mode("", mode));
    let line = screens::mode_chosen(mode, kept);
    let _ = writeln!(shell.term, "{}", line);
    mind::println!("[SHELL] {}", line);
}

// `screen place …`: given to the compositor, then kept in the file, its line replacing the screen's earlier one.
fn place_command(shell: &mut Shell, place: &screens::Place) {
    match put(place) {
        Ok(Ok(())) => {
            let kept = keep(|old| screens::with_place(old, place), || screens::with_place("", place));
            let line = screens::placed(place, kept);
            let _ = writeln!(shell.term, "{}", line);
            mind::println!("[SHELL] {}", line);
            for line in desk() { let _ = writeln!(shell.term, "{}", line); }
        }
        Ok(Err(error)) => { let _ = writeln!(shell.term, "{}", screens::refused(&alloc::format!("{:?}", error))); }
        Err(mind::sys::Error::Invalid) => { let _ = writeln!(shell.term, "SCREEN: THE COMPOSITOR DOES NOT KNOW PLACE: IT IS OLDER THAN DISPLAY.WIT 1.7"); }
        Err(_) => { let _ = writeln!(shell.term, "SCREEN: THE COMPOSITOR DOES NOT ANSWER"); }
    }
}

/// At start: the fit and the places data/displays.txt keeps given to the compositor. `Later` while the volume does not
/// answer, unless `last`.
pub fn load(last: bool) -> Load {
    let text = match mind::idl::wire::with_timeout(200, read) {
        Ok(text) => text,
        Err("NOT FOUND") => return Load::Done,
        Err("VFS NOT AVAILABLE") if !last => return Load::Later,
        Err(why) => { mind::println!("[SHELL] THE SCREENS NOT READ FROM {}: {}", screens::FILE, why); return Load::Done; }
    };
    if let Some(fit) = screens::read(&text) {
        match idl::mirror_fit(DISPLAY, ours(fit)) {
            Ok(Ok(())) => mind::println!("[SHELL] THE SECOND SCREEN'S FIT FROM {}: {}", screens::FILE, fit.name().to_ascii_uppercase()),
            other => mind::println!("[SHELL] THE SECOND SCREEN'S FIT FROM {} NOT SET: {:?}", screens::FILE, other),
        }
    }
    // In the file's order, so the compositor ends with the last line for each screen, as the file reads.
    let places = screens::places(&text);
    let set = places.iter().filter(|place| match put(place) {
        Ok(Ok(())) => true,
        other => { mind::println!("[SHELL] THE PLACE {} FROM {} NOT SET: {:?}", screens::place_line(place), screens::FILE, other); false }
    }).count();
    if !places.is_empty() { mind::println!("[SHELL] THE SCREENS' PLACES FROM {}: {} OF {} SET", screens::FILE, set, places.len()); }
    Load::Done
}

// The whole file, refused past MAX so that a rewrite never drops its end.
fn read() -> Result<alloc::string::String, &'static str> {
    let mut file = mind::fs::File::open(screens::FILE).map_err(crate::files::text)?;
    if file.size() > screens::MAX { return Err("LONGER THAN 8 KIB") }
    let mut bytes = alloc::vec![0u8; file.size()];
    let mut at = 0;
    while at < bytes.len() { match file.read(&mut bytes[at..]) { Ok(0) => break, Ok(n) => at += n, Err(e) => return Err(crate::files::text(e)) } }
    bytes.truncate(at);
    alloc::string::String::from_utf8(bytes).map_err(|_| "NOT UTF-8")
}
