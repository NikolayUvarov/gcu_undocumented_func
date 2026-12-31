//! How the machine is turned off (100005-APP-0210): by the shell itself, or by init where it named the phone whose PMIC
//! has to be prepared first (`init.wit` 1.17 `power-off`), and the words for each answer of init's. After a refusal
//! nothing else is tried: a bare SYSTEM_OFF restarts this phone. No system calls: they are `power.rs`'; tested in
//! tests/shell_host.rs.

#[path = "../../common/frost_shell.rs"]
mod frost_shell;

/// Who stops the services and turns the machine off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route { Shell, Init }

/// The route by the arguments init gave this shell; a restart goes the shell's way everywhere.
pub fn route(args: &str, off: bool) -> Route {
    if off && args.split_ascii_whitespace().any(|word| word == frost_shell::SHELL_OFF) { Route::Init } else { Route::Shell }
}

/// How long init is waited for: longer than its own wait for the PMIC (6 s), so that its refusal arrives.
pub const WAIT_MS: u32 = 8000;

/// What init answered. Only after `Denied` and `Refused` is it known that the phone stays on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer { Going, Denied, Refused, Unknown }

/// Said before init is asked: the PMIC may take seconds.
pub const ASKED: &str = "ASKING INIT TO TURN THE PHONE OFF...";

pub fn said(answer: Answer, force: bool) -> &'static str {
    match (answer, force) {
        (Answer::Going, false) => "THE PMIC IS READY: THE SERVICES STOP AND THE PHONE TURNS OFF.",
        (Answer::Going, true) => "THE PMIC IS READY: THE PHONE TURNS OFF, THE SERVICES NOT STOPPED FIRST.",
        (Answer::Denied, _) => "NOT TURNED OFF: ONLY THE OPERATOR'S SHELL MAY TURN THE PHONE OFF.",
        (Answer::Refused, _) => "NOT TURNED OFF: THE PMIC DID NOT CONFIRM, OR NO SERVICE DRIVES IT. THE PHONE STAYS ON.",
        (Answer::Unknown, _) => "INIT DID NOT ANSWER IN TIME: WHETHER THE PHONE TURNS OFF IS NOT KNOWN. ITS SERVICES MAY BE STOPPING.",
    }
}
