//! wm at each boot (000-APP-0178): `desktop = on | off` in data/wm.conf, which wm's Settings write. The shell reads it
//! at its first start of a boot, once autorun.msh has ended and the boot's passphrase is answered, and starts wm at the
//! first console as if typed there. No system calls: tests/shell_host.rs.
use alloc::{format, string::String};

/// wm's configuration, among the user's files.
pub const FILE: &str = "data/wm.conf";
/// How long the first console may stay busy before wm is not started, in ms.
pub const WAIT_MS: u64 = 60_000;

/// `desktop` as wm reads it, in wm's syntax (`key = value` lines or parts between `;`, `#` a comment; the last one
/// counts): off without it; a value not understood is named, the one before kept.
pub fn read(text: &str) -> (bool, Option<String>) {
    let (mut on, mut problem) = (false, None);
    for (index, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("");
        for part in line.split(';') {
            let Some((key, value)) = part.split_once('=') else { continue };
            if key.trim() != "desktop" { continue; }
            match value.trim() {
                "on" => on = true,
                "off" => on = false,
                _ => problem = Some(format!("line {}: desktop is on or off", index + 1)),
            }
        }
    }
    (on, problem)
}

/// What the shell sees when it is time: whether this start is a safe one, whether it draws on a screen, the PID of a
/// `wm` running, whether its first console is shown at its prompt with nothing typed, and whether the wait is over.
pub struct Seen { pub safe: bool, pub screen: bool, pub running: Option<u64>, pub free: bool, pub last: bool }

#[derive(Debug, PartialEq, Eq)]
pub enum Step { Start, Later, Not(String) }

/// With `desktop = on`: start wm now, try again in a second, or not at all, and why (for the system log).
pub fn step(seen: &Seen) -> Step {
    if seen.safe { return Step::Not(String::from("A SAFE START: WM NOT STARTED AT BOOT, THOUGH data/wm.conf SAYS DESKTOP = ON (WM STARTS IT)")); }
    if !seen.screen { return Step::Not(String::from("NO SCREEN: WM NOT STARTED AT BOOT, THOUGH data/wm.conf SAYS DESKTOP = ON")); }
    if let Some(pid) = seen.running { return Step::Not(format!("WM (PID {}) RUNS ALREADY: NOT STARTED AT BOOT AGAIN", pid)); }
    if seen.free { return Step::Start; }
    if seen.last { return Step::Not(String::from("THE FIRST CONSOLE WAS BUSY FOR A MINUTE: WM NOT STARTED AT BOOT, THOUGH data/wm.conf SAYS DESKTOP = ON (WM STARTS IT)")); }
    Step::Later
}
