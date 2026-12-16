//! The system calls around `desktop` (000-APP-0178): data/wm.conf read at the shell's first start of a boot, and wm
//! started at the first console as if typed there, with what the shell gives a `wm` typed at its prompt.

use crate::clockzone::Load;
use crate::desktop::{self, Seen, Step};
use crate::Shell;
use alloc::string::String;
use core::fmt::Write;

/// Once autorun.msh has ended: wm started when data/wm.conf says `desktop = on`. `Later` while the file service does
/// not answer or the first console is busy, unless `last`.
pub fn load(shell: &mut Shell, last: bool, presentation: bool) -> Load {
    // The private demo requests one desktop without changing the owner's choice on disk.
    if !presentation {
        match configured(last) {
            None => return Load::Later,
            Some(false) => return Load::Done,
            Some(true) => {}
        }
    }
    start(shell, last, presentation)
}

fn configured(last: bool) -> Option<bool> {
    let text = match mind::idl::wire::with_timeout(200, read) {
        Ok(text) => text,
        Err("NOT FOUND") => return Some(false),
        Err("VFS NOT AVAILABLE") if !last => return None,
        Err(why) => { mind::println!("[SHELL] {} NOT READ: {}; WM NOT STARTED AT BOOT", desktop::FILE, why); return Some(false); }
    };
    let (on, problem) = desktop::read(&text);
    if let Some(problem) = problem { mind::println!("[SHELL] {}: {}", desktop::FILE, problem); }
    Some(on)
}

fn start(shell: &mut Shell, last: bool, presentation: bool) -> Load {
    shell.activate(0);
    let (list, count) = crate::tasks();
    let running = list[..count].iter().find(|t| t.service == 0 && crate::label(&t.name) == "wm").map(|t| t.pid);
    let free = shell.shown == 0 && shell.focused.is_none() && shell.console.is_none() && shell.line.is_empty();
    match desktop::step(&Seen { safe: shell.safe.started, screen: shell.term.has_screen(), running, free, last }) {
        Step::Later => Load::Later,
        Step::Not(why) => { mind::println!("[SHELL] {}", why); Load::Done }
        Step::Start => {
            if presentation { mind::println!("[SHELL] POCO PRESENTATION: WM STARTS AT THE FIRST CONSOLE"); }
            else { mind::println!("[SHELL] {} SAYS DESKTOP = ON: WM STARTS AT THE FIRST CONSOLE, AS TYPED THERE", desktop::FILE); }
            let _ = writeln!(shell.term, "wm");
            shell.command(b"wm");
            match shell.focused {
                Some(pid) => mind::println!("[SHELL] WM (PID {}) STARTED AT BOOT", pid),
                None => mind::println!("[SHELL] WM DID NOT START AT BOOT: THE FIRST CONSOLE SAYS WHY"),
            }
            // As after a line typed: the prompt again when nothing took the console.
            if shell.focused.is_none() && shell.console.is_none() { shell.prompt(); }
            Load::Done
        }
    }
}

fn read() -> Result<String, &'static str> {
    let mut file = mind::fs::File::open(desktop::FILE).map_err(crate::files::text)?;
    let mut bytes = alloc::vec![0u8; file.size().min(16 << 10)];
    let mut at = 0;
    while at < bytes.len() { match file.read(&mut bytes[at..]) { Ok(0) => break, Ok(n) => at += n, Err(e) => return Err(crate::files::text(e)) } }
    bytes.truncate(at);
    String::from_utf8(bytes).map_err(|_| "NOT UTF-8")
}
