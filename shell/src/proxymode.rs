//! The proxy-only mode (104000-NET-0121) as the shell's `netpolicy` says it and `wm`'s Settings show it (104000-APP-0183):
//! the shell finds the mode by the broker's own rule (netpolicy/src/mode.rs) and says it in one line, which `wm` reads
//! back. Pure, shared with `wm` through `#[path]`: tests/shell_host.rs.
use alloc::format;
use alloc::string::String;

/// The line's start, which `wm` looks for in what `netpolicy` prints.
pub const PREFIX: &str = "PROXY-ONLY MODE: ";
/// The program whose lines stay as written in the mode, as the broker names it.
const EXCEPTION: &str = "effector";

/// `netpolicy`'s line on the mode: on, through which program and port, or off.
pub fn summary(mode: Option<(&str, u16)>) -> String {
    match mode {
        Some((proxy, port)) => format!("{PREFIX}ON, THROUGH {proxy} ON 127.0.0.1:{port}; ONLY {proxy} AND {EXCEPTION} REACH PAST LOOPBACK"),
        None => format!("{PREFIX}OFF"),
    }
}

/// The line for `proxy-only` lines the broker leaves out (`more`, after the first it takes); none when there are none.
pub fn left_out(more: usize) -> Option<String> {
    (more > 0).then(|| format!("{PREFIX}{more} OTHER PROXY-ONLY LINE(S) LEFT OUT: THE BROKER TAKES THE FIRST WELL-FORMED ONE"))
}

/// The mode as `summary` said it: Some(Some((proxy, port))) on, Some(None) off, None for any other line.
pub fn parse(line: &str) -> Option<Option<(String, u16)>> {
    let rest = line.trim().strip_prefix(PREFIX)?;
    if rest == "OFF" { return Some(None); }
    let (proxy, port) = rest.strip_prefix("ON, THROUGH ")?.split_once(';')?.0.split_once(" ON 127.0.0.1:")?;
    Some(Some((String::from(proxy), port.parse().ok().filter(|&p: &u16| p != 0)?)))
}

/// The network page's line in `wm`'s Settings, from the shell's line (None: the shell said none).
pub fn page_line(said: Option<&str>) -> String {
    match said.and_then(parse) {
        Some(Some((proxy, port))) => format!("Proxy-only mode: on, through {proxy} on 127.0.0.1:{port}"),
        Some(None) => String::from("Proxy-only mode: off"),
        None => String::from("Proxy-only mode: not read (the shell's netpolicy shows it)"),
    }
}

/// What a change does to the mode, said before the owner is asked: `adding` or removing `line`, which `proxy_only` reads
/// as the broker does (None: malformed); `mode`: the mode in force and the line it is on by. None: `line` is not the
/// mode's (`names_the_mode` false).
pub fn change_note(adding: bool, line: &str, names_the_mode: bool, proxy_only: Option<(&str, u16)>, mode: Option<((&str, u16), &str)>) -> Option<String> {
    if !names_the_mode { return None; }
    // The broker removes a line by its words, comments left out, letter case kept.
    fn words(l: &str) -> impl Iterator<Item = &str> { l.split('#').next().unwrap_or("").split_whitespace() }
    Some(match (adding, proxy_only, mode) {
        (true, None, _) => String::from("NOT A PROXY-ONLY LINE THE BROKER TAKES: PROXY-ONLY PROGRAM TCP PORT (PORT 1 TO 65535)"),
        (true, Some(_), Some(((proxy, port), _))) => format!("THE PROXY-ONLY MODE IS ON THROUGH {proxy} ON 127.0.0.1:{port} ALREADY: THE BROKER REFUSES A SECOND LINE"),
        (true, Some((proxy, port)), None) => format!("THIS TURNS THE PROXY-ONLY MODE ON: EVERY PROGRAM BUT {proxy} AND {EXCEPTION} LOSES ITS LINES PAST LOOPBACK FOR ONE RULE TO 127.0.0.1:{port}, AND THE GRANTS THAT REACH PAST LOOPBACK END NOW"),
        (false, _, Some((_, on))) if words(line).eq(words(on)) => String::from("THIS TURNS THE PROXY-ONLY MODE OFF: A PROGRAM'S NEXT GRANT TAKES ITS LINES AS WRITTEN"),
        (false, _, _) => String::from("NOT THE LINE THE PROXY-ONLY MODE IS ON BY: THE MODE STAYS AS IT IS"),
    })
}
