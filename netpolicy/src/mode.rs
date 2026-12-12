//! The proxy-only mode (104000-NET-0121): with a `proxy-only PROGRAM tcp PORT` line, no program but the proxy and the
//! Effector agent reaches past loopback. Which of a program's policy lines stay, which are left out, and which a rule to
//! the proxy replaces. Pure, so the host tests check the rule itself.

/// The program whose lines stay as written in the mode (104000-EFF-0041), by the name the loader reports.
pub const EXCEPTION: &str = "effector";
/// Where the proxy listens: 127.0.0.1.
pub const LOOPBACK: u32 = 0x7f00_0001;
/// The network a peer of the proxy's listening socket must be in: 127.0.0.0/8.
pub const LOOPBACK_NETWORK: (u32, u8) = (0x7f00_0000, 8);

/// The mode: the proxy's program name and the TCP port it listens on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode<'a> { pub proxy: &'a str, pub port: u16 }

/// A program's policy line, as the mode sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    /// A rule to a dotted address.
    Address(u32),
    /// A rule to a host name, looked up when the grant is made.
    Named,
    /// A `browse` line: any public address.
    Browse,
    /// `program dns`: UDP to the stack's DNS server.
    Dns,
    /// A `listen` line on a TCP port.
    Listen(u16),
}

/// What becomes of a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// The line stays as written.
    Keep,
    /// Left out; one rule to the proxy stands in for all such lines, with the shortest term and smallest volume among them.
    Replace,
    /// Left out with nothing in its place: another program's listening line on the proxy's port.
    LeaveOut,
}

pub fn loopback(address: u32) -> bool { address >> 24 == 127 }

/// `proxy-only PROGRAM tcp PORT`: the proxy's name (at most 16 bytes) and its port (1 to 65535).
pub fn proxy_only_line(line: &str) -> Option<(&str, u16)> {
    let words: [&str; 4] = {
        let mut words = line.split_whitespace();
        let four = [words.next()?, words.next()?, words.next()?, words.next()?];
        if words.next().is_some() { return None; }
        four
    };
    let [word, program, protocol, port] = words;
    if !word.eq_ignore_ascii_case("proxy-only") || !protocol.eq_ignore_ascii_case("tcp") || program.is_empty() || program.len() > 16 { return None; }
    if program.eq_ignore_ascii_case("proxy-only") || program.eq_ignore_ascii_case("browse") || program.eq_ignore_ascii_case("listen") { return None; }
    port.parse::<u16>().ok().filter(|&p| p != 0).map(|port| (program, port))
}

/// Whether `line` names the mode at all, a well-formed line or not: such a line is never a program's rule.
pub fn names_the_mode(line: &str) -> bool { line.split_whitespace().next().is_some_and(|w| w.eq_ignore_ascii_case("proxy-only")) }

/// The policy's mode: its first `proxy-only` line, and how many more there are (each left out, as a line the broker
/// does not understand). Comments are the caller's to strip.
pub fn mode_of<'a>(lines: impl Iterator<Item = &'a str>) -> (Option<Mode<'a>>, usize) {
    let (mut mode, mut more) = (None, 0);
    for line in lines.filter(|l| names_the_mode(l)) {
        match (mode, proxy_only_line(line)) {
            (None, Some((proxy, port))) => mode = Some(Mode { proxy, port }),
            _ => more += 1,
        }
    }
    (mode, more)
}

/// What becomes of `program`'s `line` in `mode` (none: every line stays).
pub fn verdict(mode: Option<&Mode>, program: &str, line: Line) -> Verdict {
    let Some(mode) = mode else { return Verdict::Keep };
    let proxy = program.eq_ignore_ascii_case(mode.proxy);
    match line {
        Line::Listen(port) if port == mode.port && !proxy => Verdict::LeaveOut,
        Line::Listen(_) => Verdict::Keep,
        _ if proxy || program.eq_ignore_ascii_case(EXCEPTION) => Verdict::Keep,
        Line::Address(address) if loopback(address) => Verdict::Keep,
        _ => Verdict::Replace,
    }
}

/// Whether a grant whose rules name `addresses` reaches past loopback (address 0: a browsing rule), so that turning the
/// mode on ends it, unless it is the proxy's or the exception's.
pub fn reaches_past_loopback(addresses: impl Iterator<Item = u32>) -> bool { addresses.into_iter().any(|a| !loopback(a)) }

/// Whether turning `mode` on ends `program`'s grant that reaches past loopback (`direct`).
pub fn ended_by(mode: &Mode, program: &str, direct: bool) -> bool {
    direct && !program.eq_ignore_ascii_case(mode.proxy) && !program.eq_ignore_ascii_case(EXCEPTION)
}

/// Whether `program` may still ask a question at run time in `mode`: the proxy and the exception only.
pub fn may_ask(mode: Option<&Mode>, program: &str) -> bool {
    mode.is_none_or(|m| program.eq_ignore_ascii_case(m.proxy) || program.eq_ignore_ascii_case(EXCEPTION))
}
