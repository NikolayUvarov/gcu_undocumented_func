#![no_std]
#![no_main]
// console (issue u004): a terminal for programs, in a window of wm or on its own screen. A line typed starts a program;
// a console program (uptime, df, grep, …) is lent an endpoint of console's in SLOT_CONSOLE (issue 162) and what it
// prints shows here, as the shell shows it; a program with a screen opens a window of its own (in wm) or a screen in
// the background. Of what a program asks for, it gets what console holds: the user's files and system information.
// The shell's commands go to the shell through its commands (idl/shell.wit, 211-APP-0044) when console holds them.
extern crate alloc;

mod builtins;
mod screen;
pub use mind::{keys, process, tui};

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::*;
use mind::idl::{loader, shell as commands};
use mind::input::{Input, Key};
use mind::ipc::{self, Endpoint};
use mind::tui::Terminal;
use screen::{parse, Command, Kind, Screen};

// The network only for its own `ping`: a flow grant the policy names for console, when the shell starts it. The camera
// to pass on to camera (158-APP-0043). The shell's commands, to send it its own (211-APP-0044).
mind::request!(REQUEST_FILES | REQUEST_SYSINFO | REQUEST_NETWORK | REQUEST_GPIO | REQUEST_CAMERA | REQUEST_SHELL | REQUEST_CLIPBOARD, more: more::MICROPHONE);

const SCOPE: usize = 13; // a file client confined to one directory, for a program that asks for one file
const HELP: &str = "Type a program and its arguments: uptime, df, find ram: -name *.txt, grep -i word docs/notes.txt, fm, …\n\
A console program prints here; one with a screen opens a window of its own. run <program> starts a program even where a\n\
command has its name (run ping: the IPC demo).\n\
Commands: ps, ls [dir], cat <file>, date, time, ping <host>, mkdir, rm, mv, write <file> <text>; list: the programs;\n\
cd [dir], pwd: the current directory, where paths that name no volume start (cd ..: up; cd: the boot disk's root);\n\
clear (Ctrl+L): clear; exit: close. ↑ ↓: earlier lines; PgUp PgDn or the wheel: scroll back; Tab: complete a command,\n\
a program or a path (again: the choices).\n\
help <command or program>, or the name and -h, /? or --help: what it does (a program prints its own text).\n\
kill, logs, ip, nslookup, fetch and the shell's other commands need what only the shell holds: console sends them to the\n\
shell, which runs them on its authority; for process control, the network, logs and the like it asks first in its own\n\
window (titled shell). Without the shell's commands, type them in the shell's window or on its screen.";

struct Job { pid: u64, name: String, console: bool, printed: bool, front: bool }

fn holds(slot: usize) -> bool { mind::dev::cap_info(slot).0 == CAP_KIND_ENDPOINT }

// A program's arguments from the current directory (000-APP-0066), as the shell takes them: a word that names a file or
// directory there, and the first word of a program that asks for its file, go as full paths.
fn program_args(cwd: &str, args: &str, file_first: bool) -> String {
    if cwd.is_empty() { return String::from(args); }
    args.split(' ').enumerate().map(|(i, word)| {
        if !mind::path::relative(word) { return String::from(word); }
        let full = mind::path::resolve(cwd, word);
        if (i == 0 && file_first) || mind::fs::metadata(&full).is_ok() { full } else { String::from(word) }
    }).collect::<Vec<_>>().join(" ")
}

// A builtin's paths from the current directory: `ls` alone lists it; `write`'s first word; every word of the others.
fn builtin_args(cwd: &str, name: &str, args: &str) -> String {
    match name {
        "ls" => mind::path::resolve(cwd, args),
        "write" => { let (path, body) = args.split_once(char::is_whitespace).unwrap_or((args, "")); format!("{} {}", mind::path::resolve(cwd, path), body).trim_end().into() }
        "cat" | "mkdir" | "rm" | "mv" => args.split_whitespace().map(|w| mind::path::resolve(cwd, w)).collect::<Vec<_>>().join(" "),
        _ => String::from(args),
    }
}

// Tab (000-APP-0066): the first word from console's commands, the shell's and the programs; a word holding `/` or `:`,
// or a later word, from the directory it names. One match is completed, several to what they share, else listed.
fn complete(screen: &mut Screen) {
    let text = String::from(screen.line.as_str());
    if screen.line.cursor_chars() != text.chars().count() { return; }
    let start = text.rfind(' ').map_or(0, |i| i + 1);
    let (before, word) = (&text[..start], &text[start..]);
    let first = before.trim().is_empty();
    let after_run = before.split_whitespace().count() == 1 && before.trim() == "run";
    let mut found: Vec<(String, bool)> = Vec::new();
    let typed = if word.contains('/') || word.contains(':') || !(first || after_run) {
        let (dir, name) = mind::path::split_word(word);
        let _ = mind::fs::list(&mind::path::resolve(&screen.cwd, dir), |e| found.push((String::from(e.name_str()), e.is_dir)));
        name
    } else {
        if first {
            let own = screen::LINES.iter().flat_map(|(names, _)| names.iter()).chain(screen::SHELL_ONLY.iter());
            found.extend(own.map(|n| (String::from(*n), false)));
        }
        let _ = mind::process::each_program(Endpoint::LOADER, |p| if !p.service { found.push((String::from(p.name.as_str()), false)); });
        word
    };
    let names: Vec<(&str, bool)> = found.iter().map(|(n, d)| (n.as_str(), *d)).collect();
    match mind::path::complete(typed, &names) {
        mind::path::Completion::None => {}
        mind::path::Completion::Add(add) => for ch in add.chars() { screen.line.insert(ch); },
        mind::path::Completion::List(names) => screen.say(&names.join("  "), Kind::Note),
    }
}

// Starts `name` with `args`, lending what it asks for of what console holds, and `output` (a send copy of console's
// endpoint) to a console program.
fn run(name: &str, args: &str, output: usize, cwd: &str) -> Result<Job, String> {
    let failed = |error: loader::Error| match error { loader::Error::NotFound => format!("{}: no such program", name), other => format!("{}: {:?}", name, other) };
    let lost = |_| format!("{}: the loader does not answer", name);
    let needs = loader::inspect(Endpoint::LOADER, name).map_err(lost)?.map_err(failed)?;
    let resolved = program_args(cwd, args, needs.file && !needs.files);
    let args = resolved.as_str();
    let requests = loader::inspect_requests(Endpoint::LOADER, name).map_err(lost)?.map_err(failed)?;
    let more = loader::inspect_more_requests(Endpoint::LOADER, name).map_err(lost)?.map_err(failed)?;
    if requests & mind::process::REQUEST_WINDOW_MANAGER != 0 { return Err(format!("{}: a window manager; start it from the shell", name)); }
    // `clock --line` too (issue u016); a help key too, so a program with a screen prints its text here (000-APP-0054).
    let console = mind::process::console_run(requests, args) || mind::process::asks_help(args);
    let session = loader::begin(Endpoint::LOADER, name, args).map_err(lost)?.map_err(failed)?;
    let grant = |slot: usize, cap: usize| matches!(loader::grant(Endpoint::LOADER, session, slot as u8, cap), Ok(Ok(())));
    if console { grant(SLOT_CONSOLE, output); } else if mind::windowed::active() { grant(SLOT_WINDOW, SLOT_WINDOW); }
    if needs.files { if holds(SLOT_FILE) { grant(SLOT_FILE, SLOT_FILE); } }
    else if needs.file && holds(SLOT_FILE) {
        // One file: a client confined to its directory, as the shell and wm make it.
        let path = args.split_whitespace().next().unwrap_or("");
        let (volume, rest) = if path.is_empty() { ("ram", "") } else { mind::fs::split(path) };
        let parent = rest.rfind('/').map_or("", |i| &rest[..i]);
        if mind::fs::Dir::root(volume).and_then(|root| root.dir(parent, false)).and_then(|dir| dir.scope(true, SCOPE)).is_ok() {
            grant(SLOT_FILE, SCOPE);
            let _ = ipc::drop_cap(SCOPE);
        }
    }
    if needs.sysinfo && requests & mind::process::REQUEST_AUTHORITY == 0 && holds(SLOT_SYSINFO) { grant(SLOT_SYSINFO, SLOT_SYSINFO); }
    // The pin controller's client where the board has one: pins and pinmap (issue u017).
    if requests & mind::process::REQUEST_GPIO != 0 && holds(SLOT_GPIO) { grant(SLOT_GPIO, SLOT_GPIO); }
    // The video gateway's client: camera (158-APP-0043).
    if requests & mind::process::REQUEST_CAMERA != 0 && holds(SLOT_CAMERA) { grant(SLOT_CAMERA, SLOT_CAMERA); }
    // The client that captures sound: listen, hear, rec (205-KRN-0429).
    if mind::process::more::MICROPHONE.in_word(more) && holds(SLOT_MICROPHONE) { grant(SLOT_MICROPHONE, SLOT_MICROPHONE); }
    // The window wm lent console to see, for the recorder console was started with (issue u014): passed on once.
    if requests & mind::process::REQUEST_DISPLAY != 0 && mind::dev::cap_info(SLOT_DISPLAY).0 == CAP_KIND_MEMORY {
        let _ = loader::grant_memory(Endpoint::LOADER, session, SLOT_DISPLAY as u8, SLOT_DISPLAY);
        let _ = ipc::drop_cap(SLOT_DISPLAY);
    }
    // On a screen of its own: in front, as console is (issue 160); in the background when console is not in front.
    let front = !console && !mind::windowed::active();
    let started = if front { loader::commit_in_front(Endpoint::LOADER, session).map_err(lost)? } else { Err(loader::Error::Rights) };
    let (pid, front) = match started {
        Ok(pid) => (pid, true),
        Err(loader::Error::Rights) => (loader::commit(Endpoint::LOADER, session).map_err(lost)?.map_err(failed)?, false),
        Err(error) => return Err(failed(error)),
    };
    Ok(Job { pid, name: String::from(name), console, printed: false, front })
}

// The shell runs `line` on its authority (idl/shell.wit `run`), and what it printed shows here.
fn shell_line(screen: &mut Screen, line: &str) {
    let mut out = alloc::vec![0u8; 7000];
    let word = line.split_whitespace().next().unwrap_or("");
    match commands::run(Endpoint(SLOT_SHELL), line, &mut out) {
        Ok(Ok(len)) => {
            mind::println!("[CONSOLE] SHELL RAN {} ({} BYTES)", word, len);
            screen.output(&out[..len]);
            if len > 0 && out[len - 1] != b'\n' { screen.output(b"\n"); }
            if len == 0 { screen.say(&format!("({} printed nothing)", word), Kind::Note); }
        }
        Ok(Err(error)) => {
            mind::println!("[CONSOLE] SHELL {:?} {}", error, word);
            let text = match error {
                commands::Error::Refused => format!("{}: the shell does not take it from console; type it in the shell's window or on its screen", word),
                commands::Error::Declined => format!("{}: not run: the answer in the shell's window was no, or none came", word),
                commands::Error::Busy => format!("{}: the shell's window is running a program; try again when it ends", word),
                commands::Error::Unavailable | commands::Error::NoMemory => format!("{}: the shell could not open its window to ask", word),
                commands::Error::Invalid => format!("{}: the shell does not take it as written", word),
            };
            screen.say(&text, Kind::Error);
        }
        Err(_) => screen.say(&format!("{}: the shell does not answer", word), Kind::Error),
    }
}

fn list(screen: &mut Screen) {
    let mut names: Vec<String> = Vec::new();
    if mind::process::each_program(Endpoint::LOADER, |p| if !p.service { names.push(String::from(p.name.as_str())); }).is_err() {
        screen.say("list: the loader does not answer", Kind::Error);
        return;
    }
    names.sort_unstable();
    let mut line = String::new();
    for name in &names {
        if line.len() + 14 > 78 { screen.say(&line, Kind::Note); line.clear(); }
        line.push_str(&format!("{:<14}", name));
    }
    if !line.is_empty() { screen.say(&line, Kind::Note); }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("console — a terminal for programs: type a program and its arguments; what a console program prints shows here,\none with a screen opens a window of its own (in wm).\nUsage: console [program [arguments]]\nlist: the programs; clear or Ctrl+L: clear; exit: close; ↑ ↓: earlier lines; PgUp PgDn or the wheel: scroll back.");
    let Some(mut term) = Terminal::open(info, "console") else { return };
    // Where the programs' output arrives, and the copy each console program gets.
    let Ok(inbox) = Endpoint::create() else { mind::println!("[CONSOLE] NO ENDPOINT"); return };
    let Ok(output) = ipc::mint(inbox.0, CAP_WRITE, 0, 0) else { mind::println!("[CONSOLE] NO ENDPOINT"); return };
    if holds(SLOT_FILE) { mind::fs::use_endpoint(Endpoint(SLOT_FILE)); }
    let mut screen = Screen::new();
    let mut jobs: Vec<Job> = Vec::new();
    screen.say("console: type a program and its arguments, or help", Kind::Note);
    // A line to run, and whether it still has to be shown after the prompt (the one console was started with).
    let mut pending = Some((String::from(mind::process::args_str().trim()), true)).filter(|(c, _)| !c.is_empty());
    mind::input::pointer(true);
    mind::println!("[CONSOLE] READY");
    let mut dirty = true;
    let mut checked = 0usize;
    let mut to_shell: Option<String> = None; // a line for the shell, sent once it is drawn
    loop {
        if let Some((line, echo)) = pending.take() {
            if echo { let prompt = screen.prompt(); screen.say(&format!("{}{}", prompt, line), Kind::Command); }
            match parse(&line) {
                Command::Nothing => {}
                Command::Help => screen.say(HELP, Kind::Note),
                Command::Clear => screen.clear(),
                Command::Exit => break,
                Command::List => list(&mut screen),
                Command::Builtin { name, args } => { let args = builtin_args(&screen.cwd, name, args); builtins::run(&mut screen, name, &args) }
                Command::Pwd => { let shown = mind::path::shown(&screen.cwd); screen.say(&shown, Kind::Output) }
                Command::Cd(args) if args.split_whitespace().count() > 1 => screen.say("cd [directory]: one directory (cd: the boot disk's root; cd ..: up)", Kind::Error),
                Command::Cd(args) => {
                    let target = if args.is_empty() { String::new() } else { mind::path::resolve(&screen.cwd, args) };
                    let (volume, dir) = mind::fs::split(&target);
                    let found = if dir.is_empty() { mind::fs::Dir::root(volume).map(|_| ()) } else {
                        mind::fs::metadata(&target).and_then(|m| if m.is_dir { Ok(()) } else { Err(mind::fs::Error::NotDirectory) })
                    };
                    match found {
                        Ok(()) => screen.cwd = target,
                        Err(error) => screen.say(&format!("cd {}: {:?}", mind::path::shown(&target), error), Kind::Error),
                    }
                }
                Command::About(name) => match screen::line_of(name) {
                    Some(line) => screen.say(line, Kind::Output),
                    // A command of the shell: its lines of `help`, from the shell (help is taken at once).
                    None if holds(SLOT_SHELL) => to_shell = Some(format!("help {}", name)),
                    None => screen.say(&format!("{}: a command of the shell; help {} there says what it does", name, name), Kind::Note),
                },
                Command::Shell(name) if holds(SLOT_SHELL) => {
                    // To the shell, once the line and a note are drawn: the shell may ask in its window first.
                    if screen::ASKED.contains(&name) || name == "date" { screen.say(&format!("{}: the shell asks you first in its own window, titled shell (Y or N there)", name), Kind::Note); }
                    to_shell = Some(line.clone());
                }
                Command::Shell(name) => screen.say(&format!("{}: a command of the shell (it needs what only the shell holds); type it in the shell's {}", name, if name == "fg" { "screen (Ctrl+Alt+F1…F4)" } else { "window" }), Kind::Error),
                Command::Run { name: "", .. } => screen.say("run <program> [arguments]", Kind::Error),
                Command::Run { name, args } => match run(name, args, output, &screen.cwd) {
                    Ok(job) => {
                        mind::println!("[CONSOLE] RUN {} PID {}{}", job.name, job.pid, if job.console { "" } else if job.front { " ITS OWN SCREEN IN FRONT" } else { " ITS OWN SCREEN" });
                        if !job.console {
                            let place = if mind::windowed::active() { "in a window of its own" } else if job.front { "on a screen of its own, in front: console comes back when it ends" } else { "on a screen of its own, in the background (FG in the shell)" };
                            screen.say(&format!("{} (PID {}) {}", job.name, job.pid, place), Kind::Note);
                        } else { jobs.push(job); }
                    }
                    Err(error) => { mind::println!("[CONSOLE] {}", error); screen.say(&error, Kind::Error); }
                },
            }
            dirty = true;
        }
        if dirty {
            let busy = jobs.iter().map(|j| j.name.as_str()).collect::<Vec<_>>().join(", ");
            let cursor = { let mut grid = term.grid(); screen.draw(&mut grid, &busy) };
            term.set_cursor(cursor);
            term.set_title(&if busy.is_empty() { String::from("console") } else { format!("console — {}", busy) });
            term.present();
            dirty = false;
        }
        if let Some(line) = to_shell.take() {
            shell_line(&mut screen, &line);
            dirty = true;
            continue;
        }
        // What the programs print; then the keys; ended programs.
        let mut wait = 20;
        while let Ok(message) = inbox.recv_timeout(0, wait) {
            if let Some(job) = jobs.iter_mut().find(|j| j.pid == message.sender) { job.printed = true; }
            let mut bytes = [0u8; mind::output::CHUNK];
            let len = mind::output::unpack(message.data, &mut bytes);
            screen.output(&bytes[..len]);
            dirty = true;
            wait = 1;
        }
        let page = term.rows().saturating_sub(2);
        while let Some(input) = mind::input::read_input() {
            match input {
                Input::Key(event) => {
                    let Some(key) = Key::from_event(event.to_word()) else { continue };
                    if key.code() == mind::keys::Code::Tab { complete(&mut screen); dirty = true; continue; }
                    // The system clipboard's first line into the line (000-APP-0032): Ctrl+V or Shift+Insert.
                    if key.is_ctrl('v') || (key.code() == mind::keys::Code::Insert && key.shift()) {
                        match mind::clipboard::paste() {
                            Ok(text) => screen.paste(&text),
                            Err(mind::clipboard::Error::NoClient) => {}
                            Err(error) => mind::println!("[CONSOLE] NOT PASTED: {}", error.text()),
                        }
                        dirty = true;
                        continue;
                    }
                    dirty = true;
                    // One line at a time (000-APP-0113): the keys after its Enter wait in the queue until it has run.
                    if let Some(line) = screen.key(key, page) { pending = Some((line, false)); break; }
                }
                Input::Pointer(p) if p.wheel != 0 => { screen.wheel(p.wheel); dirty = true; }
                Input::Pointer(_) => {}
            }
        }
        if mind::windowed::resize_pending() { dirty = true; }
        let now = mind::time::uptime_ms();
        if now - checked >= 200 {
            checked = now;
            jobs.retain(|job| {
                if mind::process::alive(job.pid) { return true; }
                mind::println!("[CONSOLE] ENDED {} PID {}", job.name, job.pid);
                // A program that ends at once still shows that it ran (issue u011).
                screen.say(&format!("({} ended{})", job.name, if job.printed { "" } else { " without printing anything" }), Kind::Note);
                dirty = true;
                false
            });
        }
    }
    mind::println!("[CONSOLE] DONE");
}
