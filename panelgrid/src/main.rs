#![no_std]
#![no_main]
// panelgrid (100005-APP-0213, for MOB's 100005-MOB-0078): one known pattern on one screen's whole native raster,
// changed on command while a camera looks at the panel.
// - The console: a text window of its own. Typed lines, the program's arguments and its text input's lines are commands
//   (commands.rs), each answered in one line there and in the log.
// - The picture: `start` opens a pixel window with room for that screen's raster and asks the window manager for the
//   screen whole (window.wit 2.1). wm grants it only after the user's yes, and ends it by its way out, a new layout of
//   the screens, or the window's end; the session ends with it.
// - The acknowledgement: a frame is SUBMITTED once wm says it handed that very frame on to the compositor (window.wit
//   2.1: the count of changes of the frame last handed on). No count of frames scanned out exists, so nothing says
//   SHOWN. Only frames drawn under the grant at its raster are acknowledged, and a new one waits for the last one's,
//   at most ACK_WAIT_MS.
// - Effector's bench lines (effector.wit 2.4): through the copy of the shell's bench client it asks for (more::BENCH), a
//   line the gateway hands on under the owner's `bench on` runs as the console's, and its one-line answer goes back.
extern crate alloc;
mod commands;
mod pattern;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use commands::{Bench, Command, Pattern, LINE_MAX};
use mind::abi::{event_key, pointer_absolute_fields, BootInfo, CAP_KIND_ENDPOINT, KEY_POINTER, POINTER_LEFT, SLOT_BENCH, SLOT_WINDOW};
use mind::ipc::Endpoint;
use mind::keys::{Code, Key};
use mind::tui::{Style, Terminal};
use mind::window::{pixels_fit, Grant, Kind, SCREENS};
use mind::windowed::Window;

mind::request!(REQUEST_WINDOW, more: more::BENCH);

const BROKER: Endpoint = Endpoint(SLOT_WINDOW);
// The shell's bench client of effector_gw, lent for more::BENCH (100005-KRN-0416).
const GATEWAY: Endpoint = Endpoint(SLOT_BENCH);
// How often the gateway is asked for a line, and how often again while it does not answer (a line waits 30 s there).
const BENCH_POLL_MS: u64 = 100;
const BENCH_RETRY_MS: u64 = 2_000;
// An answer's bound on the wire (effector.wit 2.4's bench-answer).
const BENCH_ANSWER_MAX: usize = 256;
// The pattern window's surface arrives in this free slot (as `mind::windowed`'s does), free again once mapped.
const RECEIVE: usize = 21;
// The loop's wait: a key or a click in the pattern window is seen this late at most.
const SLICE_MS: usize = 20;
// How long the manager may take to name its screens, and the user to answer the ask.
const SCREENS_WAIT_MS: u64 = 2_000;
const GRANT_WAIT_MS: u64 = 60_000;
// How long a frame waits for the manager's count before the next one is drawn anyway.
const ACK_WAIT_MS: u64 = 2_000;
// A session with no command this long ends, and the screen goes back to the desk.
const IDLE_MS: u64 = 600_000;
// The console keeps this many lines.
const KEPT: usize = 200;

const TITLE: Style = Style::new(0x081522, 0x41E1FF);
const TEXT: Style = Style::new(0xD8E2EA, 0x081522);
const REFUSED: Style = Style::new(0xFFC063, 0x081522);

fn now_ms() -> u64 { mind::time::monotonic_ns() / 1_000_000 }

// The console: its window, the lines said, and the line being typed.
struct Console { term: Terminal, lines: Vec<String>, typed: String, dirty: bool }

impl Console {
    fn say(&mut self, line: &str) {
        mind::println!("[PANELGRID] {}", line);
        if self.lines.len() == KEPT { self.lines.remove(0); }
        self.lines.push(String::from(line));
        self.dirty = true;
    }

    fn draw(&mut self) {
        if !self.dirty { return; }
        self.dirty = false;
        let (cols, rows) = (self.term.cols(), self.term.rows());
        let typed = format!("> {}", self.typed);
        {
            let mut grid = self.term.grid();
            grid.clear(TEXT);
            grid.fill(mind::tui::Rect::new(0, 0, cols, 1), ' ', TITLE);
            grid.text_max(1, 0, "panelgrid: list, start --screen NAME, show, next, prev, play, hold, status, stop; Esc ends", cols.saturating_sub(2), TITLE);
            let room = rows.saturating_sub(2);
            let first = self.lines.len().saturating_sub(room);
            for (row, line) in self.lines[first..].iter().enumerate() {
                grid.text_max(0, row + 1, line, cols, if line.starts_with("REFUSED") || line.starts_with("ENDED") { REFUSED } else { TEXT });
            }
            grid.text_max(0, rows.saturating_sub(1), &typed, cols, TEXT);
        }
        self.term.set_cursor(Some((typed.chars().count().min(cols.saturating_sub(1)), rows.saturating_sub(1))));
        self.term.present();
    }

    // A key typed at the console: a line when Enter ends it; Esc on an empty line ends the program.
    fn key(&mut self, key: Key) -> Option<Typed> {
        match key.code() {
            Code::Enter => { self.dirty = true; return Some(Typed::Line(core::mem::take(&mut self.typed))); }
            Code::Esc if self.typed.is_empty() => return Some(Typed::Quit),
            Code::Esc => self.typed.clear(),
            Code::Backspace => { self.typed.pop(); }
            _ => match key.char() {
                Some(c) if (' '..='~').contains(&c) && self.typed.len() < LINE_MAX => self.typed.push(c),
                _ => return None,
            },
        }
        self.dirty = true;
        None
    }
}

enum Typed { Line(String), Quit }

// The last frame drawn: its count of changes, its size, and whether the manager handed it on.
#[derive(Clone, Copy)]
struct Drawn { frame: u32, pattern: Pattern, change: u32, size: (usize, usize), at: u64, acked: bool }

// The pattern window of a session: the screen asked for, its raster, the grant seen, and the frames.
struct View { window: Window, screen: usize, raster: (usize, usize), asked_at: u64, grant: Option<Grant>, drawn: Option<Drawn>, due: bool, buttons: u8 }

impl View {
    // A pixel window with room for the screen's raster, at that size, asking for the screen whole.
    fn open(screen: usize, raster: (usize, usize), name: &str) -> Option<View> {
        let window = Window::open(BROKER, RECEIVE, Kind::Pixels, raster, raster, &format!("panelgrid {}", name))?;
        window.surface().ask_whole(Some(screen));
        Some(View { window, screen, raster, asked_at: now_ms(), grant: None, drawn: None, due: true, buttons: 0 })
    }

    // Draws what the bench shows at the window's size now, with its label.
    fn draw(&mut self, bench: &Bench, name: &str, generation: u32) {
        let surface = self.window.surface();
        let (w, h) = surface.size();
        if w == 0 || h == 0 || !pixels_fit(w, h) { return; }
        let pixels = unsafe { core::slice::from_raw_parts_mut(surface.content() as *mut u32, w * h) };
        for (y, row) in pixels.chunks_exact_mut(w).enumerate() { pattern::fill_row(bench.pattern, w, h, y, row); }
        let lines = [format!("{} {}x{} GENERATION {}", name, w, h, generation), bench.pattern.name(), format!("SESSION {} FRAME {}", bench.session, bench.frame)];
        let refs: [&str; 3] = [&lines[0], &lines[1], &lines[2]];
        let screen = unsafe { mind::gfx::Screen::at(pixels.as_mut_ptr(), w, h, w) };
        for ((x, y), text) in pattern::label_at(w, h, &refs).zip(refs) { screen.text16(x, y, text, pattern::WHITE, Some(pattern::DARK)); }
        // Published: the count of changes that names this frame when the manager hands it on.
        surface.changed(None);
        self.drawn = Some(Drawn { frame: bench.frame, pattern: bench.pattern, change: surface.changes(), size: (w, h), at: now_ms(), acked: false });
        self.due = false;
    }
}

// What the program holds: the bench, the console, the session's window, the screens' names and generation, and the
// time of the last command.
struct Panel { bench: Bench, console: Console, view: Option<View>, generation: u32, names: Vec<String>, turns: Vec<u8>, last_command: u64, play_at: u64 }

impl Panel {
    // The manager's screens, read from the console window's header (window.wit 2.1).
    fn read_screens(&mut self) -> bool {
        let Some(surface) = mind::windowed::surface() else { return false };
        let mut list = [mind::window::Screen::default(); SCREENS];
        let (count, generation) = surface.screens(&mut list);
        if count == 0 || (generation == self.generation && !self.bench.screens.is_empty()) { return count > 0; }
        self.generation = generation;
        self.names = list[..count].iter().map(|s| String::from(s.name())).collect();
        self.turns = list[..count].iter().map(|s| s.turns).collect();
        self.bench.screens = list[..count].iter().map(|s| commands::Screen { name: String::from(s.name()), width: s.width, height: s.height, fits: pixels_fit(s.width as usize, s.height as usize) }).collect();
        true
    }

    // One command line, from wherever it came: its answer said, and the window opened or closed for it.
    fn run(&mut self, line: &str) -> String {
        let line = line.trim();
        if line.is_empty() { return String::new(); }
        self.last_command = now_ms();
        self.read_screens();
        let was = self.bench.session;
        let answer = self.bench.answer(line);
        self.console.say(&format!("{}  <- {}", answer, line));
        if !answer.starts_with("OK") { return answer; }
        let parsed = commands::parse(line).map(|l| l.command);
        if self.bench.session != was {
            self.view = None; // the old session's window goes, and its screen back to the desk
            if let (Some(index), true) = (self.bench.screen, self.bench.session != 0) { self.begin(index); }
            return answer;
        }
        if let Some(view) = self.view.as_mut() { view.due = true; }
        if matches!(parsed, Ok(Command::Play { .. })) { self.play_at = now_ms(); }
        answer
    }

    // Effector's bench: the line the gateway holds, if one waits, run as the console's and answered; when it is next asked.
    fn serve(&mut self, gateway: &mut Gateway) {
        if now_ms() < gateway.next { return; }
        let taken = mind::idl::effector::bench_take(GATEWAY);
        let state = match &taken {
            Ok(Ok(_)) | Ok(Err(mind::idl::effector::Error::NotFound)) => String::from("ANSWERS"),
            Ok(Err(error)) => format!("REFUSES BENCH-TAKE ({:?})", error),
            Err(error) => format!("DOES NOT ANSWER ({:?}): NOT RUNNING, OR NO MODE RUNS IT", error),
        };
        gateway.next = now_ms() + if state == "ANSWERS" { BENCH_POLL_MS } else { BENCH_RETRY_MS };
        if gateway.state != state { self.console.say(&format!("BENCH: THE EFFECTOR GATEWAY {}", state)); gateway.state = state; }
        let Ok(Ok(line)) = taken else { return };
        let text = String::from(line.line.as_str());
        self.console.say(&format!("BENCH: LINE {} FROM EFFECTOR: {}", line.id, text));
        let answer = self.run(&text);
        let answer = bench_text(if answer.is_empty() { "REFUSED: an empty line" } else { &answer });
        match mind::idl::effector::bench_answer(GATEWAY, line.id, &answer) {
            Ok(Ok(())) => self.console.say(&format!("BENCH: LINE {} ANSWERED", line.id)),
            Ok(Err(error)) => self.console.say(&format!("BENCH: LINE {} NOT ANSWERED: THE GATEWAY REFUSED ({:?})", line.id, error)),
            Err(error) => self.console.say(&format!("BENCH: LINE {} NOT ANSWERED: THE GATEWAY DID NOT ANSWER ({:?})", line.id, error)),
        }
    }

    // The session's window on screen `index`, asked for whole; the session ends when the broker gives none.
    fn begin(&mut self, index: usize) {
        let s = &self.bench.screens[index];
        let (raster, name) = ((s.width as usize, s.height as usize), s.name.clone());
        match View::open(index, raster, &name) {
            Some(view) => {
                self.console.say(&format!("ASKED FOR {} WHOLE ({}x{}): WAITING FOR THE USER'S YES ON IT", name, raster.0, raster.1));
                self.view = Some(view);
            }
            None => { let line = self.bench.end("the window broker gave no window"); self.console.say(&line); }
        }
    }

    // The session ends without a command: its window goes, and the screen back to the desk.
    fn end(&mut self, why: &str) {
        self.view = None;
        let line = self.bench.end(why);
        self.console.say(&line);
    }

    // The pattern window's state, keys and clicks; a frame drawn when one is due and acknowledged once counted.
    fn follow(&mut self) {
        let Some(view) = self.view.as_mut() else { return };
        let surface = view.window.surface();
        if view.window.closed() { return self.end("the window was closed"); }
        let grant = surface.grant();
        match (view.grant, grant) {
            (None, Some(g)) => {
                let line = format!("GRANTED {} WHOLE: {}x{} IN GENERATION {}", self.names.get(g.screen).map_or("?", String::as_str), g.width, g.height, g.generation);
                view.grant = Some(g);
                // A frame drawn for the desk before is not this screen's: the first is drawn now, at the raster.
                (view.drawn, view.due) = (None, true);
                self.console.say(&line);
            }
            (Some(_), None) => return self.end("the window manager ended the grant (its way out, a new layout of the screens, or sleep)"),
            (None, None) if now_ms() - view.asked_at > GRANT_WAIT_MS => return self.end("not granted in 60 s: refused, or not answered"),
            _ => {}
        }
        // The manager's size: the raster once granted, a frame on the desk before.
        if let Some((w, h)) = surface.wanted() {
            let size = (w.clamp(1, view.raster.0), h.clamp(1, view.raster.1));
            if size != surface.size() && surface.set_size(size.0, size.1) { view.due = true; }
        }
        let mut asked: Vec<&str> = Vec::new();
        while let Some(word) = view.window.event() {
            if event_key(word) == KEY_POINTER {
                let Some((buttons, ..)) = pointer_absolute_fields(word) else { continue };
                let released = view.buttons & POINTER_LEFT != 0 && buttons & POINTER_LEFT == 0;
                view.buttons = buttons;
                if released { asked.push("next"); } // a tap: press and release
                continue;
            }
            let Some(key) = Key::from_event(word) else { continue };
            match key.code() {
                Code::Right | Code::Enter => asked.push("next"),
                Code::Left => asked.push("prev"),
                Code::Esc => asked.push("stop"),
                _ => match key.latin() {
                    Some(' ') => asked.push("next"),
                    Some('h' | 'H') => asked.push("hold"),
                    Some('q' | 'Q') => asked.push("stop"),
                    _ => {}
                },
            }
        }
        // The frame handed on (its count of changes or a later one's): acknowledged once, with what it shows.
        if let (Some(d), Some(g)) = (view.drawn.as_mut(), view.grant) {
            if !d.acked && surface.handed().wrapping_sub(d.change) as i32 >= 0 {
                d.acked = true;
                let (w, h) = d.size;
                let turns = self.turns.get(view.screen).copied().unwrap_or(0);
                let line = format!("SUBMITTED SESSION {} FRAME {} GENERATION {} RASTER {}x{} TURNS {} PATTERN {} AT {} MS", self.bench.session, d.frame, g.generation, w, h, turns,
                                   d.pattern.name(), now_ms());
                self.console.say(&line);
            }
        }
        for line in asked { self.run(line); }
        let Some(view) = self.view.as_mut() else { return };
        // A step of a play when its dwell is over.
        if let Some(play) = self.bench.playing {
            if now_ms() - self.play_at >= play.interval_ms as u64 {
                self.play_at = now_ms();
                match self.bench.step() {
                    Some(state) => { self.console.say(&format!("PLAY {}", state)); view.due = true; }
                    None => { let line = format!("PLAY DONE, HOLDING: {}", self.bench.state()); self.console.say(&line); }
                }
            }
        }
        // A frame is drawn when due, once the last one was handed on or waited for long enough; granted, at the raster.
        let waiting = view.grant.is_some() && view.drawn.is_some_and(|d| !d.acked && now_ms() - d.at < ACK_WAIT_MS);
        let sized = view.grant.is_none_or(|g| surface.size() == (g.width, g.height));
        if view.due && !waiting && sized {
            if let Some(d) = view.drawn.filter(|d| !d.acked && view.grant.is_some()) {
                self.console.say(&format!("FRAME {} NOT COUNTED HANDED ON IN {} MS: DRAWING FRAME {}", d.frame, ACK_WAIT_MS, self.bench.frame));
            }
            let name = self.names.get(view.screen).cloned().unwrap_or_default();
            view.draw(&self.bench, &name, view.grant.map_or(self.generation, |g| g.generation));
        }
    }
}

// The bench client's state: when the gateway is next asked for a line, and what it did last.
struct Gateway { next: u64, state: String }

// An answer as the gateway takes it: printable ASCII, at most BENCH_ANSWER_MAX bytes.
fn bench_text(answer: &str) -> String {
    answer.chars().map(|c| if c == ' ' || c.is_ascii_graphic() { c } else { '?' }).take(BENCH_ANSWER_MAX).collect()
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("panelgrid — one known pattern on one screen's whole raster for a camera, changed on command (100005-APP-0213).\nUsage: panelgrid [command]   Start it from wm (the launcher's Tests, or the shell's window there).\nCommands: list; start --screen NAME; show frames|light|grid --step S [--offset O]|checks --pitch P [--phase A|B];\nphase A|B; next; prev; hold; play --interval-ms I [--passes N]; status; stop. --session N and --seq N on any.\nIn the pattern: a tap, Right, Enter or Space shows the next, Left the one before, h holds, Esc or q stops.\nwm's way out (the menu key, or an Alt key) gives the screen back at any time. Esc at an empty console line ends panelgrid.");
    if mind::dev::cap_info(SLOT_WINDOW).0 != CAP_KIND_ENDPOINT { mind::println!("panelgrid: it shows itself in windows: start it from wm or from the shell's window there"); mind::process::exit_with(1) }
    let Some(term) = Terminal::open(info, "panelgrid") else { mind::println!("panelgrid: the window broker gave no window"); mind::process::exit_with(1) };
    let console = Console { term, lines: Vec::new(), typed: String::new(), dirty: true };
    let mut panel = Panel { bench: Bench::new(Vec::new()), console, view: None, generation: 0, names: Vec::new(), turns: Vec::new(), last_command: now_ms(), play_at: 0 };
    // The manager writes its screens into the window's header on its next pass.
    let since = now_ms();
    while !panel.read_screens() && now_ms() - since < SCREENS_WAIT_MS { mind::windowed::wait(SLICE_MS); }
    if panel.bench.screens.is_empty() { panel.console.say("REFUSED: the window manager names no screens (window.wit 2.1): start panelgrid from wm"); }
    else { let line = panel.bench.answer("list"); panel.console.say(&format!("SCREENS: {}", line.trim_start_matches("OK "))); }
    // Effector's bench lines come only through the shell's copy (more::BENCH); started otherwise, from this console alone.
    let mut gateway = (mind::dev::cap_info(SLOT_BENCH).0 == CAP_KIND_ENDPOINT).then(|| Gateway { next: 0, state: String::new() });
    panel.console.say(if gateway.is_some() { "BENCH: THE SHELL'S BENCH CLIENT HELD IN SLOT 48: EFFECTOR'S LINES RUN AS THIS CONSOLE'S" }
                      else { "BENCH: NO BENCH CLIENT (NOT STARTED BY THE SHELL): COMMANDS FROM THIS CONSOLE ALONE" });
    let args = mind::process::args_str().trim();
    if !args.is_empty() { panel.run(args); }
    // A text input's lines (a script through the shell's `<` or `|`), read as they come.
    let (mut input, mut pending) = (mind::io::has_input(), Vec::<u8>::new());
    loop {
        while let Some(key) = mind::input::read_key() {
            match panel.console.key(key) {
                Some(Typed::Line(line)) => { panel.run(&line); }
                Some(Typed::Quit) => { panel.view = None; mind::println!("[PANELGRID] ENDED BY ESC"); return; }
                None => {}
            }
        }
        while input {
            let mut chunk = [0u8; 256];
            match mind::io::read_ready(&mut chunk) {
                Ok(Some(0)) | Err(_) => { input = false; if !pending.is_empty() { let line = String::from_utf8_lossy(&core::mem::take(&mut pending)).into_owned(); panel.run(&line); } }
                Ok(Some(n)) => pending.extend_from_slice(&chunk[..n]),
                Ok(None) => break,
            }
            while let Some(at) = pending.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = pending.drain(..=at).collect();
                panel.run(&String::from_utf8_lossy(&line));
            }
            if pending.len() > LINE_MAX { let line = String::from_utf8_lossy(&core::mem::take(&mut pending)).into_owned(); panel.run(&line); }
        }
        if panel.read_screens() && panel.view.as_ref().is_some_and(|v| v.grant.is_some_and(|g| g.generation != panel.generation)) {
            panel.end("the screens changed (a new generation)");
        }
        panel.follow();
        if let Some(gateway) = gateway.as_mut() { panel.serve(gateway); }
        if panel.bench.session != 0 && now_ms() - panel.last_command > IDLE_MS { panel.end("no command in 600 s"); }
        panel.console.draw();
        mind::windowed::wait(SLICE_MS);
    }
}
