// msh, the shell's script language (issue 094; the language is mind::script): `msh file [args]`, `msh -c "…"`,
// `msh --check file`, a name ending in .msh, and statements typed at the prompt (`let`, `if`, `for`, …).
//
// A script runs with the authority of the shell session, but no more than its `requires:` line declares (the words
// of `mind::request!`): the shell's commands that change files, use the network, write the log or end programs are
// refused without it, and programs it starts get only what it declared. A script from outside the boot disk asks the
// user once. What the user types at the prompt (and `msh -c`) has the session's authority.
use crate::Shell;
use crate::waits::started;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write;
use mind::control;
use mind::process::Exit;
use mind::script::{parse, Host, Interpreter, Script, Value};

/// The functions the shell gives scripts (beside mind::script's).
pub const HOST_FUNCTIONS: [&str; 8] = ["capture", "ps", "services", "files", "glob", "log", "sleep", "now"];
// `firmware` and `camera` still ask the user each time; declaring them only lets a program ask (211-APP-0013).
const WORDS: [&str; 26] = ["console", "sysinfo", "file", "files", "lifecycle", "log", "network", "authority", "window", "window-manager", "display", "gpio", "camera", "blockstore", "firmware", "tls", "parse", "battery", "wifi", "ssh", "nn", "recover", "clipboard", "update-read", "bench", "microphone"];
const MAX_SCRIPT: usize = 64 * 1024;

// The shell's commands that need a declared word in a script.
fn needs(command: &str) -> Option<&'static str> {
    let is = |names: &[&str]| names.iter().any(|n| n.eq_ignore_ascii_case(command));
    if is(&["write", "mkdir", "rm", "mv", "sync", "screenshot"]) { Some("files") }
    else if is(&["ping", "nslookup", "fetch", "https", "net", "netrevoke", "ip", "tls", "netstat"]) { Some("network") }
    else if is(&["logger"]) { Some("log") }
    else if is(&["kill", "budget", "stop", "reboot", "poweroff", "shutdown", "update"]) { Some("lifecycle") }
    else { None }
}

/// A line typed at the prompt that is a statement of msh rather than a command.
pub fn is_statement(line: &[u8]) -> bool {
    let Ok(text) = core::str::from_utf8(line) else { return false };
    let text = text.trim_start();
    let word = text.split(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or("");
    if ["let", "if", "while", "for", "fn", "try"].contains(&word) && text[word.len()..].starts_with([' ', '{']) { return true; }
    let rest = &text[word.len()..];
    !word.is_empty() && (rest.starts_with('(') || { let r = rest.trim_start(); r.starts_with('=') && !r.starts_with("==") })
}

struct ShellHost<'a> { shell: &'a mut Shell, requires: Option<Vec<String>>, stop: bool }

impl ShellHost<'_> {
    fn allowed(&self, word: &str) -> bool { self.requires.as_ref().is_none_or(|r| r.iter().any(|w| w == word)) }

    // Runs a command line; its output, captured (returned) or shown; err when it printed an ERROR line.
    fn run(&mut self, line: &str, keep: bool) -> Result<String, String> {
        let word = line.split_whitespace().next().unwrap_or("");
        // `hostname <name>` writes data/machine/name (000-APP-0123); `hostname` alone only reads.
        let sets_name = (word.eq_ignore_ascii_case("hostname") || word.eq_ignore_ascii_case("volume") || word.eq_ignore_ascii_case("mic"))
            && line.split_whitespace().nth(1).is_some(); // and data/sound.conf (000-APP-0076, 000-APP-0077)
        // `nn load`, `unload`, `run` and `bench` use the model service on the shell's client (262-APP-0112); `nn` alone reads.
        let uses_nn = word.eq_ignore_ascii_case("nn") && matches!(line.split_whitespace().nth(1), Some("load" | "unload" | "run" | "bench"));
        if let Some(need) = needs(word).or(sets_name.then_some("files")).or(uses_nn.then_some("nn")) {
            if !self.allowed(need) { return Err(alloc::format!("{} needs `requires: {}` in the script", word, need)); }
        }
        // `>` and `>>` write a file (000-APP-0074).
        if matches!(crate::redirect::split(line), Ok(Some(_))) && !self.allowed("files") { return Err(String::from("> needs `requires: files` in the script")); }
        let shell = &mut *self.shell;
        let outer = shell.term.capture.replace(Vec::new());
        let within = shell.captured;
        shell.captured |= keep;
        let before = (shell.console, shell.focused);
        shell.command(line.as_bytes());
        // A program it started runs to its end (a console program) or until it leaves the foreground. The shell's loop
        // waits meanwhile, so this one puts a program's question about a flow to the user, as that loop does (000-APP-0125).
        // One that was there before the command, `wm` in front or a console program, is not its own (205-APP-0182).
        let program = started(before.0, shell.console).or(started(before.1, shell.focused));
        loop {
            crate::flowctl::tend(shell, mind::time::uptime_ms() as u64);
            if let Some(pid) = started(before.0, shell.console) {
                shell.pump_console(pid);
                if started(before.0, shell.console).is_none() { continue; }
                if interrupted(shell) { let _ = control::kill(pid); self.stop = true; }
                mind::time::sleep(10);
                continue;
            }
            if let Some(pid) = started(before.1, shell.focused) {
                // A question shown took the keys from the program in front: they answer it.
                if crate::flowctl::waits_on(shell, shell.active) { let _ = interrupted(shell); }
                shell.mirror(pid);
                shell.mirror_fronts();
                match control::notice() {
                    Some(control::Notice::Exited(p) | control::Notice::Background(p)) if p == pid => { shell.mirror(pid); shell.drop_fronts(shell.active); shell.focused = None; }
                    Some(control::Notice::Front(p)) => shell.add_front(p),
                    _ => { if !mind::process::alive(pid) { shell.focused = None; } }
                }
                if started(before.1, shell.focused).is_some() { mind::time::sleep(10); continue; }
            }
            break;
        }
        let bytes = core::mem::replace(&mut shell.term.capture, outer).unwrap_or_default();
        shell.captured = within;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if !keep { for &byte in &bytes { shell.term.print_char(byte); } shell.term.render(None); }
        if let Some(reason) = text.lines().find_map(|l| l.strip_prefix("ERROR: ")) { return Err(reason.to_string()); }
        // How the program ended (issue 166): a code other than 0, a kill or a fault is a failure.
        match program.filter(|&pid| !mind::process::alive(pid)).and_then(control::exit_status) {
            Some(Exit::Code(0)) | None => Ok(text),
            Some(Exit::Code(code)) => Err(alloc::format!("{} exited with {}", word, code)),
            Some(Exit::Killed) => Err(alloc::format!("{} was stopped", word)),
            Some(Exit::Fault(vector)) => Err(alloc::format!("{} ended with a fault (vector {})", word, vector)),
            Some(Exit::Memory) => Err(alloc::format!("{} touched memory past its quota", word)),
        }
    }
}

// Esc or Ctrl+C on either keyboard, Ctrl+Z on the serial line (the kernel keeps PS/2 Ctrl+Z for the focus): a
// script stops. What else was typed meanwhile is dropped. While a question about a flow shows on this console, its
// keys answer it instead, Esc and Enter as no, and none of them stops the script (000-APP-0125).
pub fn interrupted(shell: &mut Shell) -> bool {
    let mut stop = false;
    while let Some(byte) = shell.term.serial.as_ref().and_then(mind::dev::Uart::read) {
        if crate::flowctl::waits_on(shell, shell.active) && crate::flowctl::byte(shell, byte) { continue; }
        if matches!(byte, 0x1A | 0x03 | 0x1B) { stop = true; }
    }
    while let Some(key) = shell.next_key() {
        if crate::flowctl::waits_on(shell, shell.active) && crate::flowctl::key(shell, key) { continue; }
        if key.is_escape() || key.is_ctrl('c') || key.is_ctrl('z') { stop = true; }
    }
    stop
}


impl Host for ShellHost<'_> {
    fn command(&mut self, words: &[String]) -> Value {
        match self.run(&words.join(" "), false) { Ok(_) => Value::ok(Value::Nil), Err(reason) => Value::Err(alloc::boxed::Box::new(Value::Str(reason))) }
    }
    fn call(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let text = |i: usize| match args.get(i) { Some(Value::Str(s)) => Some(s.clone()), _ => None };
        Some(match name {
            "capture" => match text(0) {
                Some(line) => match self.run(&line, true) { Ok(out) => Value::ok(Value::Str(out)), Err(reason) => Value::err(&reason) },
                None => Value::err("capture needs a command line"),
            },
            "ps" => {
                let (list, count) = crate::tasks();
                Value::ok(Value::List(list[..count].iter().map(|t| Value::record(&[
                    ("pid", Value::Int(t.pid as i64)), ("name", Value::str(crate::label(&t.name))), ("state", Value::str(crate::label(&t.state))),
                    ("cpu", Value::Int(t.cpu as i64)), ("service", Value::Bool(t.service != 0)), ("focus", Value::Bool(t.focus != 0)),
                    ("console", self.shell.owner(t.pid).map_or(Value::Nil, |c| Value::Int(c as i64 + 1))),
                ])).collect()))
            }
            "services" => {
                let (list, count) = crate::tasks();
                Value::ok(Value::List(list[..count].iter().filter(|t| t.service != 0).map(|t| Value::str(crate::label(&t.name))).collect()))
            }
            "files" => {
                let dir = self.shell.path(&text(0).unwrap_or_default());
                let mut entries = Vec::new();
                match mind::fs::list(&dir, |e| entries.push(Value::record(&[("name", Value::str(e.name_str())), ("size", Value::Int(e.size as i64)), ("dir", Value::Bool(e.is_dir))]))) {
                    Ok(_) => Value::ok(Value::List(entries)),
                    Err(e) => Value::err(crate::files::text(e)),
                }
            }
            // glob("ram:*.txt"): the paths in a directory whose names match the mask (`*`, `?`, any case).
            "glob" => {
                let Some(pattern) = text(0) else { return Some(Value::err("glob needs a mask")) };
                let (dir, mask) = match pattern.rfind(['/', ':']) { Some(i) => (&pattern[..=i], &pattern[i + 1..]), None => ("", pattern.as_str()) };
                let mut paths = Vec::new();
                // The directory from the current one (000-APP-0066); the paths answered as the mask names them.
                match mind::fs::list(&self.shell.path(dir), |e| if mind::mask::glob(mask, e.name_str()) { paths.push(Value::Str(alloc::format!("{}{}", dir, e.name_str()))); }) {
                    Ok(_) => Value::ok(Value::List(paths)),
                    Err(e) => Value::err(crate::files::text(e)),
                }
            }
            "log" => {
                if !self.allowed("log") { return Some(Value::err("log needs `requires: log` in the script")); }
                let Some(line) = text(0) else { return Some(Value::err("log needs a text")) };
                match mind::log::write(mind::log::INFO, &line) { Ok(()) => Value::ok(Value::Nil), Err(_) => Value::err("no system log") }
            }
            "sleep" => {
                let Some(Value::Int(ms)) = args.first() else { return Some(Value::err("sleep needs milliseconds")) };
                let until = mind::time::uptime_ms() + (*ms).clamp(0, 3_600_000) as usize;
                while mind::time::uptime_ms() < until && !self.stop {
                    if interrupted(self.shell) { self.stop = true; }
                    mind::time::sleep((until - mind::time::uptime_ms()).min(20));
                }
                Value::ok(Value::Nil)
            }
            "now" => Value::Int(mind::time::uptime_ms() as i64),
            _ => return None,
        })
    }
    // Shown at once: the shell's screen is otherwise drawn only between commands, and a long script looked hung (176-KRN-0087).
    fn print(&mut self, text: &str) { let _ = writeln!(self.shell.term, "{}", text); self.shell.term.render(None); }
    fn interrupted(&mut self) -> bool { self.stop || { self.stop = interrupted(self.shell); self.stop } }
}

// Runs `script` in `interpreter` with the session's authority (None) or what the script declared.
// Runs `script`; its failure as the line shown (`STOPPED: …` or `FAILED: …`).
fn execute(shell: &mut Shell, interpreter: &mut Interpreter, script: &Script, requires: Option<Vec<String>>) -> Result<(), String> {
    let outer = shell.script.replace(requires.clone().unwrap_or_else(|| WORDS.iter().map(|w| String::from(*w)).collect()));
    let result = {
        let mut host = ShellHost { shell, requires, stop: false };
        interpreter.run(script, &mut host)
    };
    shell.script = outer;
    let Err(failure) = result else { return Ok(()) };
    if shell.term.position().col != 0 { shell.term.print_char(b'\n'); }
    let line = alloc::format!("{}: {} (LINE {})", if failure.stopped { "STOPPED" } else { "FAILED" }, failure.reason, failure.at.line);
    let _ = writeln!(shell.term, "SCRIPT {}", line);
    Err(line)
}

/// A statement typed at the prompt: run in the console's interpreter, whose variables stay.
pub fn statement(shell: &mut Shell, line: &[u8]) {
    let Ok(text) = core::str::from_utf8(line) else { return shell.report("NOT UTF-8") };
    match parse(text) {
        Ok(script) => {
            let mut interpreter = core::mem::take(&mut shell.msh);
            let _ = execute(shell, &mut interpreter, &script, None);
            shell.msh = interpreter;
        }
        Err(error) => { let _ = writeln!(shell.term, "MSH: {}", error); }
    }
}

// The script's text (at most 64 KiB).
fn read(path: &str) -> Result<String, &'static str> {
    let mut file = mind::fs::File::open(path).map_err(crate::files::text)?;
    if file.size() > MAX_SCRIPT { return Err("LONGER THAN 64 KIB"); }
    let mut bytes = alloc::vec![0u8; file.size()];
    let mut at = 0;
    while at < bytes.len() {
        match file.read(&mut bytes[at..]) { Ok(0) => break, Ok(n) => at += n, Err(e) => return Err(crate::files::text(e)) }
    }
    bytes.truncate(at);
    String::from_utf8(bytes).map_err(|_| "NOT UTF-8")
}

// Asks a yes/no question on the screen and the serial line; the answer is a key on either keyboard.
pub(super) fn ask(shell: &mut Shell, question: &str) -> bool {
    // A line of the link's console (800-APP-0108) is the console user's: its questions answered yes, each logged.
    if shell.console_link {
        let _ = writeln!(shell.term, "{} (Y/N) Y (THE LINK'S CONSOLE)", question);
        mind::println!("[SHELL] THE LINK'S CONSOLE ANSWERED YES: {}", question);
        return true;
    }
    // A line of the link or of an SSH session (800-APP-0102, 112-APP-0136) is never asked: no one there typed it.
    if shell.unasked {
        let _ = writeln!(shell.term, "{} (Y/N) N (NOT ASKED: NO ONE AT THE SCREEN TYPED THIS LINE)", question);
        mind::println!("[SHELL] A LINE TYPED ELSEWHERE WAS NOT ASKED: {}", question);
        return false;
    }
    let _ = write!(shell.term, "{} (Y/N) ", question);
    shell.term.render(None);
    let until = mind::time::uptime_ms() + 60_000;
    while mind::time::uptime_ms() < until {
        let byte = shell.term.serial.as_ref().and_then(mind::dev::Uart::read).map(|b| b as char)
            .or_else(|| shell.next_key().and_then(|k| if k.is_escape() { Some('n') } else { k.char() }));
        match byte.map(|c| c.to_ascii_lowercase()) {
            Some('y') => { let _ = writeln!(shell.term, "Y"); return true; }
            Some('n') => { let _ = writeln!(shell.term, "N"); return false; }
            _ => { shell.term.render(None); mind::time::sleep(20); } // its window may get another size
        }
    }
    let _ = writeln!(shell.term, "(NO ANSWER)");
    false
}

/// What became of a try at the start script: `Done(ran)`, or `Later` while the file service does not answer yet.
pub enum Autorun { Done(bool), Later }

/// The start script (000-APP-0079): `autorun.msh` at the boot volume's root, where no program can write, run once after the
/// shell's first frame as `msh /autorun.msh`; its hash and its end go to the system log. Without the file, nothing. The
/// file service gets `AUTORUN_MS` a try, so a busy one never holds the shell's keys; `last` gives up on it.
pub fn autorun(shell: &mut Shell, last: bool) -> Autorun {
    let source = match mind::idl::wire::with_timeout(AUTORUN_MS, || read(AUTORUN)) {
        Ok(source) => source,
        Err("NOT FOUND") => return Autorun::Done(false),
        Err("VFS NOT AVAILABLE") if !last => return Autorun::Later,
        Err(e) => { mind::println!("[SHELL] AUTORUN {} NOT RUN: {}", AUTORUN, e); return Autorun::Done(false); }
    };
    let mut hash = String::new();
    for byte in mind::sha256::digest(source.as_bytes()) { let _ = write!(hash, "{:02x}", byte); }
    mind::println!("[SHELL] AUTORUN {} SHA256 {}", AUTORUN, hash);
    if shell.term.position().col != 0 { shell.term.print_char(b'\n'); }
    let _ = writeln!(shell.term, "AUTORUN {} (ESC STOPS IT)", AUTORUN);
    let ended = match run(shell, AUTORUN, false) { Ok(()) => String::from("OK"), Err(line) => line };
    mind::println!("[SHELL] AUTORUN ENDED {}", ended);
    Autorun::Done(true)
}

const AUTORUN: &str = "/autorun.msh";
const AUTORUN_MS: u32 = 200;

/// `msh file [args]`, `msh -c "code"`, `msh --check file`; `name.msh [args]` is `msh name.msh [args]`.
pub fn command(shell: &mut Shell, args: &[u8]) {
    let Ok(args) = core::str::from_utf8(args) else { return shell.report("NOT UTF-8") };
    let args = args.trim();
    if let Some(code) = args.strip_prefix("-c") {
        let code = code.trim();
        let code = code.strip_prefix('"').and_then(|c| c.strip_suffix('"')).unwrap_or(code);
        return statement(shell, code.as_bytes());
    }
    let (check, rest) = match args.strip_prefix("--check") { Some(rest) => (true, rest.trim()), None => (false, args) };
    let _ = run(shell, rest, check);
}

// `msh [--check] file [args]`: whether the script ran to its end, else the line that says why.
fn run(shell: &mut Shell, rest: &str, check: bool) -> Result<(), String> {
    let mut words = rest.split_whitespace();
    let Some(typed) = words.next() else { shell.report("USAGE: MSH <FILE> [ARGS], MSH -C \"CODE\", MSH --CHECK <FILE>"); return Err(String::from("NO FILE")) };
    // From the current directory (000-APP-0066): `full.msh` in diag/ is diag/full.msh.
    let resolved = shell.path(typed);
    let path = resolved.as_str();
    let source = match read(path) { Ok(s) => s, Err(e) => { shell.report(&alloc::format!("MSH: {}: {}", path, e)); return Err(String::from(e)) } };
    let script = match parse(&source) { Ok(s) => s, Err(e) => { let _ = writeln!(shell.term, "MSH: {}: {}", path, e); return Err(alloc::format!("{}", e)) } };
    if let Some(word) = script.requires.iter().find(|w| !WORDS.contains(&w.as_str())) {
        let _ = writeln!(shell.term, "MSH: {}: requires: unknown word {} (the words of mind::request!: {})", path, word, WORDS.join(" "));
        return Err(alloc::format!("REQUIRES: UNKNOWN WORD {}", word));
    }
    if check {
        let unknown = Interpreter::unknown_calls(&script, &HOST_FUNCTIONS);
        for (name, at) in &unknown { let _ = writeln!(shell.term, "MSH: {}: line {}, column {}: no function {}", path, at.line, at.column, name); }
        if unknown.is_empty() { let _ = writeln!(shell.term, "MSH: {}: OK, REQUIRES: {}", path, if script.requires.is_empty() { String::from("NOTHING") } else { script.requires.join(" ") }); }
        return Ok(());
    }
    // A script from outside the boot disk (ram:, a USB disk) asks before it uses what it declares.
    let (volume, _) = mind::fs::split(path);
    let boot_disk = volume.is_empty() || volume.eq_ignore_ascii_case("a");
    if !script.requires.is_empty() && !boot_disk && !ask(shell, &alloc::format!("SCRIPT {} REQUIRES {}. ALLOW?", path, script.requires.join(" "))) {
        let _ = writeln!(shell.term, "MSH: {}: NOT RUN", path);
        return Err(String::from("NOT RUN"));
    }
    let mut interpreter = Interpreter::default();
    interpreter.set("args", Value::List(words.map(Value::str).collect()));
    let requires = script.requires.clone();
    // A script's `cd` lasts while it runs (000-APP-0066): the prompt's directory is as it was.
    let cwd = shell.cwd.clone();
    let ran = execute(shell, &mut interpreter, &script, Some(requires));
    shell.cwd = cwd;
    ran
}

/// Whether a command name is a script file to run.
pub fn is_script(name: &[u8]) -> bool { name.len() > 4 && name[name.len() - 4..].eq_ignore_ascii_case(b".msh") }
