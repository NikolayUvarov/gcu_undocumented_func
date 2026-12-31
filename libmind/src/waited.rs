//! A worker's answer waited for (259-APP-0335, 258-APP-0341): after half a second the user sees which file is read and for how
//! long, and can stop it.
use crate::apart::{Bytes, Lost, Reader};
use crate::input::{Input, Key};
use crate::sys::Error;
use crate::tui::{Grid, Terminal, CLASSIC};
use crate::waiting::{Waiting, LATE_MS};
use crate::BootInfo;
use alloc::format;
use alloc::string::String;

// How often the user is asked while a file is read.
const TURN_MS: u32 = 50;

/// Where it is seen that a file is read.
pub enum Seen<'a> {
    /// Nowhere: a script waits.
    No,
    /// In a terminal that is opened if it takes long: what is in the file is not there yet.
    Late(&'a mut Option<Terminal>, &'static BootInfo),
    /// Over what this draws; the last says that the window was closed meanwhile.
    Over(&'a mut Terminal, &'a mut dyn FnMut(&mut Grid), &'a mut bool),
}

/// The program that waits: its name for the user, and in the log.
pub struct Program { pub name: &'static str, pub log: &'static str }

impl Program {
    /// The answer about the file at `path`, or why there is none.
    pub fn answer(&self, mut reader: Reader, path: &str, mut seen: Seen) -> Result<Bytes, String> {
        let name = path.rsplit(['/', ':']).next().unwrap_or(path);
        let since = crate::time::uptime_ms();
        let (mut waiting, mut drawn) = (Waiting::default(), None);
        loop {
            if let Some(answer) = reader.wait(if let Seen::No = seen { 0 } else { TURN_MS }) { return answer.map_err(|lost| self.why(lost)); }
            let passed = crate::time::uptime_ms().saturating_sub(since);
            if passed < LATE_MS || matches!(seen, Seen::No) { continue; }
            // The terminal may be of another size since.
            let seconds = passed / 1000;
            if drawn != Some(seconds) || resizes(&seen) { self.show(&mut seen, &mut waiting, name, seconds, reader.pid()); drawn = Some(seconds); }
            if stopped(&waiting, &mut seen) { return Err(String::from("reading it was stopped")); }
        }
    }

    pub fn why(&self, lost: Lost) -> String {
        match lost {
            Lost::None(Error::Rights) => format!("{} reads files in a worker, and may start none here", self.name),
            Lost::None(error) => format!("no worker could be started to read it: {:?}", error),
            Lost::Memory => String::from("there is not enough memory to read it"),
            Lost::Broken(exit) => { crate::println!("[{}] READER ENDED: {:?}", self.log, exit); String::from("its reader broke off: it is damaged, or too large") }
        }
    }

    fn show(&self, seen: &mut Seen, waiting: &mut Waiting, name: &str, seconds: usize, pid: u64) {
        let term = match seen {
            Seen::No => return,
            Seen::Late(term, info) => {
                if term.is_none() {
                    **term = Terminal::open(info, self.name);
                    crate::input::pointer(true);
                    if let Some(term) = term { term.show_pointer(true); }
                }
                let Some(term) = term else { return };
                term.clear(CLASSIC.panel);
                term
            }
            Seen::Over(term, below, _) => { below(&mut term.grid()); &mut **term }
        };
        waiting.draw(&mut term.grid(), self.name, name, seconds, &CLASSIC);
        term.set_cursor(None);
        term.present();
        // A window of dots does not say itself that it changed.
        crate::windowed::flush();
        crate::println!("[{}] READING {} FOR {} S BY PID={}", self.log, name, seconds, pid);
    }
}

// The terminal, and where its first cell is if it is one in a window of dots (258-APP-0344).
fn dotted(seen: &Seen) -> Option<(usize, usize)> {
    let term = match seen { Seen::No => return None, Seen::Late(term, _) => term.as_ref()?, Seen::Over(term, ..) => term };
    term.screen().filter(|_| crate::windowed::active()).map(|(_, x, y)| (x, y))
}
// Whether the window is to be another size and its terminal takes it; one of dots waits for its program.
fn resizes(seen: &Seen) -> bool { crate::windowed::resize_pending() && dotted(seen).is_none() }

fn stopped(waiting: &Waiting, seen: &mut Seen) -> bool {
    let cell = |x: usize, y: usize| dotted(seen).map_or((x, y), |(x0, y0)| (x.saturating_sub(x0) / 8, y.saturating_sub(y0) / 16));
    while let Some(input) = crate::input::read_input() {
        if match input { Input::Key(event) => Key::from_event(event.to_word()).is_some_and(|key| waiting.key(key)), Input::Pointer(p) => p.buttons != 0 && { let (x, y) = cell(p.x, p.y); waiting.press(x, y) } } { return true; }
    }
    if let Seen::Over(_, _, closed) = seen { if crate::windowed::closing() { **closed = true; } return **closed; }
    false
}
