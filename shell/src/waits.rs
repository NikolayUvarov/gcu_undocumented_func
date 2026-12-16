//! What a script's command waits for (205-APP-0182): only a program the command itself put in front, never one that was
//! there before it (`wm`, or a console program already running). Host-tested in tests/shell_host.rs.

/// The program the command started, from what held a place before the command and what holds it after: a console
/// program, or the program in front.
pub fn started(before: Option<u64>, now: Option<u64>) -> Option<u64> { now.filter(|&pid| Some(pid) != before) }
