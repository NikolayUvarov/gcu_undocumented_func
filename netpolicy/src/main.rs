#![no_std]
#![no_main]
// Network policy broker (issue 102, Appendix B.6): grants flow capabilities according to `netpolicy.txt` on the boot
// disk. A grant is a network stack client minted with its own badge; the stack lets its holder reach only what the
// broker registered for that badge (destinations, a term, a volume). Serves idl/netpolicy.wit to launchers; every
// grant, refusal, expiry and revocation goes to the system log, and so does the address a host name of the policy
// resolved to when a grant was made (351-NET-0003). The policy can be changed while the system runs (108): the changed
// policy is kept in the broker's private directory of the boot disk, which only its VFS client opens (`system/
// netpolicy`), and read in place of the shipped file; the shell asks the user before it asks for a change. The policy's
// `default card N` line names the stack's preferred card (550-NET-0025), and its `card N off` lines the cards out of use
// (550-NET-0062), told to the stack at start, after each change and every 10 s (a restarted stack learns them again). A `browse` line gives a program any public address on its ports
// (000-NET-0049); the stack logs each new host it reaches so. A running program may ask, through its grant, for a TCP
// flow its grant does not name (socket.wit 2.8, netpolicy.wit 1.3): the broker names the program and its PID, the shell
// puts the question to the user, and the answer adds the rule (once, for the run, or always as a line of the policy);
// a question not answered within 60 s is refused. A `proxy-only PROGRAM tcp PORT` line (104000-NET-0121, mode.rs) lets
// no program but that proxy and the Effector agent reach past loopback: the proxy listens on 127.0.0.1:PORT, and every
// other program's lines beyond loopback give way to one rule to it, which its grant reads (socket.wit 2.15). Holds: a
// stack client to mint from (slot 2), a VFS client with the broker's own badge (slot 3), the stack's policy client (slot 4).
extern crate alloc;

mod again;
mod mode;
mod tie;

use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, BOOT_SERVICES, CAP_GRANT, CAP_WRITE};
use mind::idl::codec::{List, Text};
use mind::idl::netpolicy::{self, Error};
use mind::idl::socket::{self, ListenRule, Named, Protocol, Proxy, Rule};
use again::Again;
use mode::{Line, Mode, Verdict};
use tie::Tie;
use mind::idl::wire;
use mind::ipc::{self, Endpoint};
use mind::network::{may_change_policy, BADGE_APP_LAST, BADGE_BOOT_FIRST, BADGE_GRANT_LAST};

const SOURCE: usize = 2; // unbadged stack client: badged children are minted from it
const CONTROL: Endpoint = Endpoint(4); // the stack's policy client (mind::network::BADGE_POLICY)
const POLICY_FILE: &str = "netpolicy.txt"; // the shipped policy
const EDITED_DIR: &str = "system/netpolicy";
const EDITED: &str = "system/netpolicy/netpolicy.txt"; // the policy as changed (108)
const EDITED_NEW: &str = "system/netpolicy/netpolicy.new"; // a change on its way to EDITED
const RECEIVED: usize = 9;
const NO_CARD: u8 = 255; // socket.wit 2.5 `prefer`: no preferred card
const CARDS: u8 = 3; // the stack's cards: two wired, the Wi-Fi station
const PREFER_MS: u64 = 10_000; // how often the preferred card is told to the stack again
const GRANTS: usize = 64;
const SECONDS: u32 = 3600; // a line without a term
const BYTES: u64 = 16 * 1024 * 1024; // a line without a volume
const ANSWER_MS: u64 = 60_000; // a question no one answers in this time is refused (000-NET-0049)

// A line whose host name had no address when its grant was made, for want of a network (a boot service's, before DHCP)
// or of an answer (000-NET-0139): looked up again, and its rule added to the live grant (socket.wit 2.12).
struct Pending { name: Text<253>, port: u16, protocol: Protocol, resolver: (u32, u16), again: Again }

// `direct`: whether it reaches past loopback, so that turning the proxy-only mode on ends it (104000-NET-0121). Its rules,
// the `bytes` of its volume and its end (`ends`, uptime in ms) are kept to be told again to a stack that was started anew;
// `used` is what the stack last said of the volume, and `task` of the task the grant is tied to.
struct Grant { badge: u16, program: Text<64>, cap: usize, rules: Vec<Rule>, listen: Vec<ListenRule>, proxy: Option<u16>, bytes: u64, used: u64, ends: u64,
               taken: bool, pid: u64, task: u64, names: Vec<Named>, pending: Vec<Pending>, direct: bool }

impl Grant {
    fn tie(&self) -> Tie { tie::tie(self.program.as_str(), self.pid, self.task, mind::process::alive) }
    // Rules the stack has besides those of the grant's start, kept as it keeps them: 16 at most, none twice.
    fn keep(&mut self, rules: &[Rule]) {
        for rule in rules { if self.rules.len() < 16 && !self.rules.contains(rule) { self.rules.push(*rule); } }
    }
    // The whole grant told to the stack, with the term and the volume that are left; false when it does not take it. One
    // that is tied is registered without a rule and tied first: `policy-set` keeps the tie (socket.wit 2.19), so no other
    // holder of a copy gets a connection meanwhile.
    fn tell(&self) -> bool {
        let (badge, program) = (self.badge, self.program.as_str());
        let seconds = self.ends.saturating_sub(mind::time::uptime_ms() as u64).div_ceil(1000) as u32;
        let set = |rules: &[Rule]| matches!(socket::policy_set(CONTROL, badge, rules, seconds, self.bytes), Ok(Ok(())));
        let tied = match self.tie() {
            Tie::Open => true,
            Tie::Task(task) => set(&[]) && matches!(socket::policy_bind(CONTROL, badge, task), Ok(Ok(()))),
            Tie::Helper => set(&[]) && matches!(socket::policy_program(CONTROL, badge, program), Ok(Ok(()))),
            Tie::Over => false,
        };
        tied && set(&self.rules)
            && (self.listen.is_empty() || matches!(socket::policy_listen(CONTROL, badge, &self.listen), Ok(Ok(()))))
            && (self.names.is_empty() || matches!(socket::policy_names(CONTROL, badge, &self.names), Ok(Ok(()))))
            && self.proxy.is_none_or(|port| matches!(socket::policy_proxy(CONTROL, badge, &Proxy { address: mode::LOOPBACK, port }), Ok(Ok(()))))
    }
}

// What the policy names for a program: its rules, listening rules, the host names its rules were resolved from, the
// lines that wait for the network, its term and volume, and the port of the proxy its grant goes through (the mode).
struct Policy { rules: Vec<Rule>, listen: Vec<ListenRule>, names: Vec<Named>, pending: Vec<Pending>, seconds: u32, bytes: u64, proxy: Option<u16> }

fn parse_ip(text: &str) -> Option<u32> {
    let mut address = [0u8; 4]; let mut parts = text.split('.');
    for byte in address.iter_mut() { *byte = parts.next()?.parse().ok()?; }
    parts.next().is_none().then_some(u32::from_be_bytes(address))
}

// The resolver the policy names for its host names (`resolver A.B.C.D[:PORT]`); (0, 0): the stack's DNS server.
fn resolver(text: &str) -> (u32, u16) {
    for line in text.lines() {
        let words: Vec<&str> = line.split('#').next().unwrap_or("").split_whitespace().collect();
        if words.len() == 2 && words[0].eq_ignore_ascii_case("resolver") {
            let (address, port) = words[1].split_once(':').unwrap_or((words[1], "53"));
            if let (Some(address), Ok(port)) = (parse_ip(address), port.parse::<u16>()) { return (address, port); }
        }
    }
    (0, 0)
}

// The card the policy prefers as the default (`default card N`, 550-NET-0025): its last such line; NO_CARD without one.
fn default_card(text: &str) -> u8 {
    let mut card = NO_CARD;
    for line in text.lines() {
        let words: Vec<&str> = line.split('#').next().unwrap_or("").split_whitespace().collect();
        if let [word, kind, number] = words.as_slice() {
            if word.eq_ignore_ascii_case("default") && kind.eq_ignore_ascii_case("card") {
                if let Some(n) = number.parse::<u8>().ok().filter(|&n| n < CARDS) { card = n; }
            }
        }
    }
    card
}

// The cards the policy takes out of use (`card N off`, 550-NET-0062): a bit each.
fn off_cards(text: &str) -> u8 {
    let mut cards = 0;
    for line in text.lines() {
        let words: Vec<&str> = line.split('#').next().unwrap_or("").split_whitespace().collect();
        if let [word, number, off] = words.as_slice() {
            if word.eq_ignore_ascii_case("card") && off.eq_ignore_ascii_case("off") {
                if let Some(n) = number.parse::<u8>().ok().filter(|&n| n < CARDS) { cards |= 1 << n; }
            }
        }
    }
    cards
}

// A host name as DNS has it: dot-separated labels of letters, digits and hyphens, at least one letter.
fn is_name(word: &str) -> bool {
    word.len() <= 253 && word.bytes().any(|b| b.is_ascii_alphabetic())
        && word.split('.').all(|label| !label.is_empty() && label.len() <= 63 && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

// What a lookup gave: an address, a wait for the network (none is up yet, 111-NET-0074), no answer that settles it
// (logged), or a name that does not exist (logged).
enum Looked { Found(u32), Later, Silent, Never }

// The address of `name` now (351-NET-0003): the grant keeps it, later changes of the name do not follow.
fn lookup(program: &str, name: &str, (server, port): (u32, u16)) -> Looked {
    match socket::resolve(CONTROL, name, server, port, 3000) {
        Ok(Ok(address)) if address != 0 => {
            let [a, b, c, d] = address.to_be_bytes();
            mind::println!("[NETPOLICY] {}: {} IS {}.{}.{}.{}", program, name, a, b, c, d);
            Looked::Found(address)
        }
        Ok(Err(socket::Error::NoNetwork)) => Looked::Later,
        Ok(Err(error)) => {
            mind::println!("[NETPOLICY] {}: {} NOT RESOLVED ({:?})", program, name, error);
            if error == socket::Error::NotFound { Looked::Never } else { Looked::Silent }
        }
        _ => { mind::println!("[NETPOLICY] {}: {} NOT RESOLVED (NO ANSWER)", program, name); Looked::Silent }
    }
}

// The rules, term and volume the policy names for `program`. Lines: `program address tcp|udp|icmp [port [seconds
// [bytes]]]` or `program dns` (UDP to the configured DNS server, port 53); `#` starts a comment. The address may be a
// host name, looked up when the grant is made at the `resolver` the file names (else the stack's DNS server); a name
// that does not resolve gives no rule. The grant gets the shortest term and the smallest volume any of its lines names,
// a line that waits for the network too (the defaults where none does).
// Its `listen` lines (110-NET-0052) give the ports it may listen on and the networks peers may connect from. The host
// names its rules were resolved from come with them, one an address, at most 8 (socket.wit 2.12, 111-NET-0074); a
// name that waits for the network is kept as a pending line, and so is one a boot service's lookup had no answer for:
// its grant lives over its restarts, so a rule left out would stay out (000-NET-0139).
fn policy_for(program: &str, dns: u32, boot: bool) -> Policy {
    let (mut rules, mut listen, mut names, mut seconds, mut bytes) = (Vec::new(), Vec::new(), Vec::<Named>::new(), None::<u32>, None::<u64>);
    let mut pending = Vec::new();
    // Once a name server said nothing, the grant's other names wait too: each lookup would hold the broker as long.
    let mut silent = None::<Again>;
    let Some(text) = policy_text() else { return Policy { rules, listen, names, pending, seconds: 0, bytes: 0, proxy: None } };
    let text = text.as_str();
    let resolver = resolver(text);
    let (mode, _) = mode_of(text);
    let mode = mode.as_ref();
    // In the proxy-only mode: whether a line gave way to the rule to the proxy, and each line left out, logged once a grant.
    let mut replaced = false;
    let left_out = |line: &str| mind::println!("[NETPOLICY] PROXY ONLY: LINE OF {} LEFT OUT: {}", program, line);
    let mut limit = |s: Option<u32>, b: Option<u64>| {
        if let Some(s) = s { seconds = Some(seconds.map_or(s, |t: u32| t.min(s))); }
        if let Some(b) = b { bytes = Some(bytes.map_or(b, |v: u64| v.min(b))); }
    };
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if mode::names_the_mode(line) { continue; }
        // A browsing grant (000-NET-0049): any public address on its ports, a rule of address 0 each (socket.wit 2.7).
        if let Some((name, ports, count, s, b)) = mind::network::browse_line(line) {
            if !name.eq_ignore_ascii_case(program) { continue; }
            if mode::verdict(mode, program, Line::Browse) == Verdict::Replace { left_out(line); replaced = true; limit(s, b); continue; }
            for &port in &ports[..count] { if rules.len() < 16 { rules.push(Rule { address: 0, port, protocol: Protocol::Tcp }); } }
            limit(s, b);
            continue;
        }
        // A listening grant's port and the networks a peer may connect from (socket.wit 2.9).
        if let Some((name, port, networks, count, s, b)) = mind::network::listen_line(line) {
            if !name.eq_ignore_ascii_case(program) { continue; }
            if mode::verdict(mode, program, Line::Listen(port)) == Verdict::LeaveOut { left_out(line); continue; }
            for &(network, prefix) in &networks[..count] {
                let rule = ListenRule { port, network, prefix };
                if listen.len() < 16 && !listen.contains(&rule) { listen.push(rule); }
            }
            limit(s, b);
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.len() < 2 || !words[0].eq_ignore_ascii_case(program) || words[0].eq_ignore_ascii_case("resolver") || words[0].eq_ignore_ascii_case("browse") { continue; }
        // The proxy-only mode: a line past loopback gives way to the rule to the proxy, with its term and volume.
        if let Some(kind) = line_kind(&words) {
            if mode::verdict(mode, program, kind) == Verdict::Replace {
                left_out(line);
                replaced = true;
                let (s, b) = mind::network::line_limits(&words);
                limit(s, b);
                continue;
            }
        }
        let waiting = pending.len();
        let rule = if words[1].eq_ignore_ascii_case("dns") {
            // The card's DNS server, and the `resolver` this file names: the stack asks that one for every plain name (socket.wit 2.16).
            let own = (dns != 0).then_some(Rule { address: dns, port: 53, protocol: Protocol::Udp });
            let named = (resolver.0 != 0).then_some(Rule { address: resolver.0, port: resolver.1, protocol: Protocol::Udp });
            match (own, named) {
                (Some(own), Some(named)) if own != named => { if rules.len() < 15 { rules.push(own); } Some(named) }
                (own, named) => named.or(own),
            }
        } else {
            let protocol = match words.get(2).map(|w| w.to_ascii_lowercase()) { Some(p) if p == "tcp" => Protocol::Tcp, Some(p) if p == "udp" => Protocol::Udp, Some(p) if p == "icmp" => Protocol::Icmp, _ => continue };
            let named = parse_ip(words[1]).is_none() && is_name(words[1]);
            let port = words.get(3).and_then(|p| p.parse().ok()).unwrap_or(0);
            let address = match (parse_ip(words[1]), named) {
                (Some(address), _) => Some(address),
                (None, false) => None,
                (None, true) => match if silent.is_some() { Looked::Silent } else { lookup(program, words[1], resolver) } {
                    Looked::Found(address) => Some(address),
                    looked @ (Looked::Later | Looked::Silent) if matches!(looked, Looked::Later) || boot => {
                        let now = mind::time::uptime_ms() as u64;
                        let network = matches!(looked, Looked::Later);
                        let again = if network { Again::network(now) } else { *silent.get_or_insert_with(|| Again::silent(None, now)) };
                        if rules.len() + pending.len() < 16 {
                            if let Some(name) = Text::new(words[1]) {
                                mind::println!("[NETPOLICY] {}: {} WAITS FOR {}: ITS RULE IS ADDED TO THE GRANT ONCE IT RESOLVES", program, words[1],
                                    if network { "THE NETWORK" } else { "ITS NAME SERVER" });
                                pending.push(Pending { name, port, protocol, resolver, again });
                            }
                        }
                        None
                    }
                    _ => None,
                },
            };
            address.filter(|&a| a != 0).map(|address| {
                if named && names.len() < 8 && !names.iter().any(|n| n.address == address) {
                    if let Some(name) = Text::new(words[1]) { names.push(Named { address, name }); }
                }
                Rule { address, port, protocol }
            })
        };
        // A line's term and volume count whether its rule is made now or waits for the network (100004-NET-0105).
        if rule.is_some() || pending.len() > waiting {
            let (s, b) = mind::network::line_limits(&words);
            limit(s, b);
        }
        let Some(rule) = rule else { continue };
        if rules.len() < 16 { rules.push(rule); }
    }
    // A name whose rule did not fit among the 16 is not registered.
    names.retain(|n| rules.iter().any(|r| r.address == n.address));
    // The mode's own rules: the proxy listens on loopback; a program whose lines gave way reaches the proxy there.
    let mut proxy = None;
    if let Some(Mode { proxy: name, port }) = mode.copied() {
        if program.eq_ignore_ascii_case(name) {
            let (network, prefix) = mode::LOOPBACK_NETWORK;
            let rule = ListenRule { port, network, prefix };
            if listen.len() < 16 && !listen.contains(&rule) { listen.push(rule); }
        } else if replaced {
            let rule = Rule { address: mode::LOOPBACK, port, protocol: Protocol::Tcp };
            if rules.contains(&rule) { proxy = Some(port); }
            else if rules.len() < 16 { rules.push(rule); proxy = Some(port); }
            else { mind::println!("[NETPOLICY] PROXY ONLY: {} HOLDS 16 RULES, NO ROOM FOR THE PROXY'S", program); }
        }
    }
    Policy { rules, listen, names, pending, seconds: seconds.unwrap_or(SECONDS), bytes: bytes.unwrap_or(BYTES), proxy }
}

// A program's rule line as the proxy-only mode sees it; none for a line that gives no rule.
fn line_kind(words: &[&str]) -> Option<Line> {
    if words.get(1).is_some_and(|w| w.eq_ignore_ascii_case("dns")) { return Some(Line::Dns); }
    if !words.get(2).is_some_and(|p| ["tcp", "udp", "icmp"].iter().any(|q| p.eq_ignore_ascii_case(q))) { return None; }
    match parse_ip(words[1]) { Some(address) => Some(Line::Address(address)), None if is_name(words[1]) => Some(Line::Named), None => None }
}

// The policy's proxy-only mode (104000-NET-0121): its first `proxy-only` line; a later one is left out, as a line the
// broker does not understand.
fn mode_of(text: &str) -> (Option<Mode<'_>>, usize) { mode::mode_of(text.lines().map(|l| l.split('#').next().unwrap_or("").trim())) }

// The policy in force (108): the changed one, a change cut short before it replaced it, or the shipped one.
fn policy_text() -> Option<String> {
    [EDITED, EDITED_NEW, POLICY_FILE].iter().find_map(|path| {
        let file = mind::fs::File::open(path).ok()?;
        let mut text = alloc::vec![0u8; file.size().min(64 * 1024)];
        let len = file.read_at(0, &mut text).ok()?;
        text.truncate(len);
        String::from_utf8(text).ok()
    })
}

// A line without its comment and with single spaces.
fn normal(line: &str) -> String {
    line.split('#').next().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")
}

// Whether `line` is a line the broker understands: a rule, `program dns`, `resolver A.B.C.D[:PORT]` (108),
// `default card N` (550-NET-0025), `card N off` (550-NET-0062), or `browse program public tcp PORTS [SECONDS [BYTES]]`
// (000-NET-0049).
fn valid(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    if line.contains('#') { return false; }
    if words.first().is_some_and(|w| w.eq_ignore_ascii_case("browse")) { return mind::network::browse_line(line).is_some(); }
    if words.first().is_some_and(|w| w.eq_ignore_ascii_case("listen")) { return mind::network::listen_line(line).is_some(); }
    if mode::names_the_mode(line) { return mode::proxy_only_line(line).is_some(); }
    match words.as_slice() {
        [word, kind, number] if word.eq_ignore_ascii_case("default") && kind.eq_ignore_ascii_case("card") => number.parse::<u8>().is_ok_and(|n| n < CARDS),
        [word, number, off] if word.eq_ignore_ascii_case("card") && off.eq_ignore_ascii_case("off") => number.parse::<u8>().is_ok_and(|n| n < CARDS),
        [word, server] if word.eq_ignore_ascii_case("resolver") => {
            let (address, port) = server.split_once(':').unwrap_or((server, "53"));
            parse_ip(address).is_some_and(|a| a != 0) && port.parse::<u16>().is_ok()
        }
        [program, dns] => dns.eq_ignore_ascii_case("dns") && mind::network::browse_target_ok(program),
        [program, destination, protocol, rest @ ..] if mind::network::browse_target_ok(program) && rest.len() <= 3 => {
            let destination = parse_ip(destination).is_some_and(|a| a != 0) || is_name(destination);
            let protocol = ["tcp", "udp", "icmp"].iter().any(|p| protocol.eq_ignore_ascii_case(p));
            let numbers = rest.first().is_none_or(|p| p.parse::<u16>().is_ok()) && rest.get(1).is_none_or(|s| s.parse::<u32>().is_ok())
                && rest.get(2).is_none_or(|b| b.parse::<u64>().is_ok());
            destination && protocol && numbers
        }
        _ => false,
    }
}

// Stores `text` as the changed policy: written whole beside it, then put in its place.
fn store(text: &str) -> Result<(), Error> {
    let written = mind::fs::mkdir(EDITED_DIR)
        .and_then(|()| mind::fs::File::create(EDITED_NEW))
        .and_then(|mut file| { file.write_at(0, text.as_bytes())?; file.flush() });
    if let Err(error) = written { mind::println!("[NETPOLICY] CHANGE NOT STORED: {:?}", error); return Err(Error::Unwritable); }
    match mind::fs::remove(EDITED) { Ok(()) | Err(mind::fs::Error::NotFound) => {} Err(_) => return Err(Error::Unwritable) }
    mind::fs::rename(EDITED_NEW, EDITED).map_err(|error| { mind::println!("[NETPOLICY] CHANGE NOT STORED: {:?}", error); Error::Unwritable })
}

// A program's question (000-NET-0049): the stack's id for it, the grant that asked, what it asks for, since when.
struct Asked { id: u32, badge: u16, pid: u64, program: Text<64>, host: Text<253>, port: u16, why: Text<80>, since: u64 }

// A program's words in the log: printable ASCII only, so its reason cannot forge a line.
fn printable(text: &str) -> String { text.chars().map(|c| if c.is_ascii_graphic() || c == ' ' { c } else { '?' }).collect() }

struct Broker { grants: Vec<Grant>, next_app: u16, next_boot: u16, preferred: Option<u8>, off: Option<u8>, resolver: Option<(u32, u16)>, told: u64, read: bool, asked: Vec<Asked> }

impl Broker {
    fn badge(&mut self, boot: bool) -> u16 {
        // Badges are not reused while a grant with that badge lives; boot services prepared by init (PID 1) take the
        // boot sub-range so netstack and tls keep their reserve apart from application grants (264-NET-0118, MC-5.2).
        let (first, last, cursor) = if boot {
            (BADGE_BOOT_FIRST, BADGE_GRANT_LAST, &mut self.next_boot)
        } else {
            (1, BADGE_APP_LAST, &mut self.next_app)
        };
        loop {
            *cursor = if *cursor < first || *cursor >= last { first } else { *cursor + 1 };
            let chosen = *cursor;
            if !self.grants.iter().any(|g| g.badge == chosen) { return chosen; }
        }
    }

    // `launcher`: the asking client's badge; a launch-only client (link's) is named in the grant's line (800-NET-0038).
    fn prepare(&mut self, program: &str, launcher: u16, sender: u64) -> Result<u16, Error> {
        if program.is_empty() { return Err(Error::Invalid); }
        if self.grants.len() >= GRANTS { return Err(Error::Limit); }
        let dns = match socket::config(CONTROL) { Ok(Ok(config)) => config.dns, _ => 0 };
        let boot = sender == 1 && BOOT_SERVICES.iter().any(|s| s.eq_ignore_ascii_case(program));
        let Policy { rules, listen, names, pending, seconds, bytes, proxy } = policy_for(program, dns, boot);
        if rules.is_empty() && listen.is_empty() && pending.is_empty() { mind::println!("[NETPOLICY] REFUSED {}: NO POLICY", program); return Err(Error::NoPolicy); }
        let badge = self.badge(boot);
        let cap = ipc::mint_badged(SOURCE, CAP_WRITE | CAP_GRANT, badge).map_err(|_| Error::Limit)?;
        let waiting = pending.len();
        let direct = mode::reaches_past_loopback(rules.iter().map(|r| r.address)) || waiting > 0;
        let ends = mind::time::uptime_ms() as u64 + seconds as u64 * 1000;
        let grant = Grant { badge, program: Text::new(program).unwrap_or_default(), cap, rules, listen, proxy, bytes, used: 0, ends, taken: false, pid: 0, task: 0, names, pending, direct };
        let _ = socket::policy_drop(CONTROL, badge); // one of a broker before this one: `policy-set` would keep its tie
        if !grant.tell() {
            let _ = socket::policy_drop(CONTROL, badge);
            let _ = ipc::drop_cap(cap);
            mind::println!("[NETPOLICY] REFUSED {}: THE NETWORK STACK DID NOT TAKE THE GRANT", program);
            return Err(Error::NoNetwork);
        }
        let (rules, listen) = (&grant.rules, &grant.listen);
        let browsing = rules.iter().filter(|r| r.address == 0).count();
        let waits = if waiting > 0 { alloc::format!(", {} WAITING FOR AN ADDRESS", waiting) } else { String::new() };
        let through = proxy.map(|port| alloc::format!(", THROUGH THE PROXY ON 127.0.0.1:{}", port)).unwrap_or_default();
        mind::println!("[NETPOLICY] GRANT {} TO {}: {} RULES{}{}{}, {} S, {} BYTES{}", badge, program, rules.len(), waits,
            if browsing > 0 { ", BROWSING ANY PUBLIC ADDRESS" } else { "" }, through, seconds, bytes,
            if may_change_policy(launcher) { "" } else { ", ASKED BY A LAUNCH-ONLY CLIENT" });
        // Each port it may listen on, with the networks peers may connect from (MC-10.3).
        for rule in listen {
            let [a, b, c, d] = rule.network.to_be_bytes();
            mind::println!("[NETPOLICY] GRANT {} TO {}: LISTENS ON TCP {} FROM {}.{}.{}.{}/{}", badge, program, rule.port, a, b, c, d, rule.prefix);
        }
        self.grants.push(grant);
        Ok(badge)
    }

    // Ends grant `index`: every copy of its capability is removed and its flows closed.
    fn end(&mut self, index: usize, why: &str) {
        let grant = self.grants.swap_remove(index);
        let removed = ipc::revoke(grant.cap).unwrap_or(0);
        let _ = ipc::drop_cap(grant.cap);
        let closed = match socket::policy_drop(CONTROL, grant.badge) { Ok(Ok(n)) => n, _ => 0 };
        mind::println!("[NETPOLICY] {} {} OF {}: {} COPIES REMOVED, {} SOCKETS CLOSED", why, grant.badge, grant.program, removed, closed);
    }

    fn revoke(&mut self, program: &str) -> u32 {
        let mut count = 0;
        while let Some(index) = self.grants.iter().position(|g| g.program.as_str().eq_ignore_ascii_case(program)) { self.end(index, "REVOKED"); count += 1; }
        count
    }

    // Grants whose term or volume ran out, or whose process ended.
    // The host names that waited for the network, looked up again (111-NET-0074): each that resolves adds its rule to
    // its live grant, with its name; one that does not exist is dropped, as at the grant. A name server that says
    // nothing is asked once a pass: the pass ends there, and its names wait longer each time (000-NET-0139).
    fn resolve_pending(&mut self) {
        let mut silent = false;
        for grant in self.grants.iter_mut().filter(|g| !g.pending.is_empty()) {
            let program = String::from(grant.program.as_str());
            let mut found = Vec::new();
            grant.pending.retain_mut(|p| {
                if silent || !p.again.due(mind::time::uptime_ms() as u64) { return true; }
                match lookup(&program, p.name.as_str(), p.resolver) {
                    Looked::Found(address) => { found.push((Rule { address, port: p.port, protocol: p.protocol }, p.name)); false }
                    Looked::Later => { p.again = Again::network(mind::time::uptime_ms() as u64); true }
                    Looked::Silent => {
                        p.again = Again::silent(Some(p.again), mind::time::uptime_ms() as u64);
                        mind::println!("[NETPOLICY] {}: {} ASKED AGAIN IN {} S", program, p.name, p.again.seconds());
                        silent = true;
                        true
                    }
                    Looked::Never => false,
                }
            });
            if found.is_empty() { continue; }
            let rules: Vec<Rule> = found.iter().map(|(r, _)| *r).collect();
            for (rule, name) in &found {
                if grant.names.len() < 8 && !grant.names.iter().any(|n| n.address == rule.address) { grant.names.push(Named { address: rule.address, name: *name }); }
            }
            let answer = socket::policy_add(CONTROL, grant.badge, &rules);
            let added = matches!(answer, Ok(Ok(()))) && matches!(socket::policy_names(CONTROL, grant.badge, &grant.names), Ok(Ok(())));
            // A stack that is away or was started anew gets them with the whole grant (`expire`).
            if !matches!(answer, Ok(Err(socket::Error::Limit | socket::Error::Invalid))) { grant.keep(&rules); }
            if added {
                mind::println!("[NETPOLICY] GRANT {} TO {}: {} RULES ADDED, ITS HOST NAMES HAVE THEIR ADDRESSES", grant.badge, program, rules.len());
            } else {
                mind::println!("[NETPOLICY] GRANT {} TO {}: THE NETWORK STACK DID NOT TAKE {} RULES OF ITS HOST NAMES", grant.badge, program, rules.len());
            }
        }
    }

    // A stack that was started anew knows no grant (500-NET-0145): it is told the cards and the resolver, then each live
    // grant again with what is left of it, or every program would be refused its connections for the rest of its run.
    fn expire(&mut self, now: u64) {
        let (mut index, mut anew, mut told) = (0, false, 0);
        while index < self.grants.len() {
            let Grant { pid, ends, badge, .. } = self.grants[index];
            if pid != 0 && !mind::process::alive(pid) { self.end(index, "PROCESS ENDED, DROPPED"); continue; }
            if ends <= now { self.end(index, "EXPIRED"); continue; }
            match socket::policy_usage(CONTROL, badge) {
                Ok(Ok(usage)) if usage.left_ms == 0 => { self.end(index, "EXPIRED"); continue; }
                Ok(Ok(usage)) => (self.grants[index].used, self.grants[index].task) = (usage.sent + usage.received, usage.task),
                Ok(Err(socket::Error::NotFound)) => {
                    // The questions the stack held went with it: their programs ask again.
                    if !anew { anew = true; self.asked.clear(); self.prefer(false, now); }
                    if self.grants[index].tie() == Tie::Over { self.end(index, "ITS TASK ENDED, DROPPED"); continue; }
                    let grant = &mut self.grants[index];
                    (grant.bytes, grant.used) = (grant.bytes.saturating_sub(grant.used), 0);
                    // Whole or not at all: what the stack did not take is told again a second later.
                    if grant.tell() { told += 1 } else { let _ = socket::policy_drop(CONTROL, badge); }
                }
                Err(_) | Ok(Err(_)) => {}
            }
            index += 1;
        }
        if anew { mind::println!("[NETPOLICY] THE NETWORK STACK WAS STARTED ANEW: {} OF {} GRANTS TOLD AGAIN", told, self.grants.len()); }
    }

    // The questions the stack holds that are new to the broker, the ones past their time refused, and those whose
    // grant has gone dropped (000-NET-0049).
    fn questions(&mut self, now: u64) {
        let grants = &self.grants;
        self.asked.retain(|q| {
            let live = grants.iter().any(|g| g.badge == q.badge);
            if !live { mind::println!("[NETPOLICY] QUESTION {} OF {}: ITS PROGRAM ENDED", q.id, q.program.as_str()); }
            live
        });
        while let Some(index) = self.asked.iter().position(|q| now - q.since >= ANSWER_MS) {
            let q = self.asked.remove(index);
            let _ = socket::decide(CONTROL, q.id, 0, false, false);
            mind::println!("[NETPOLICY] QUESTION {} OF {}: NO ANSWER IN {} S, REFUSED", q.id, q.program.as_str(), ANSWER_MS / 1000);
        }
        let Ok(Ok(waiting)) = socket::questions(CONTROL) else { return };
        // The policy is read for the proxy-only mode only when a question is new to the broker.
        let mut text: Option<String> = None;
        for q in waiting.as_slice() {
            if self.asked.iter().any(|a| a.id == q.id) { continue; }
            let Some(grant) = self.grants.iter().find(|g| g.badge == q.badge) else { let _ = socket::decide(CONTROL, q.id, 0, false, false); continue };
            // In the proxy-only mode only the proxy and the exception may ask (104000-NET-0121).
            let text = text.get_or_insert_with(|| policy_text().unwrap_or_default());
            if !mode::may_ask(mode_of(text).0.as_ref(), grant.program.as_str()) {
                let _ = socket::decide(CONTROL, q.id, 0, false, false);
                mind::println!("[NETPOLICY] QUESTION {} REFUSED: PROXY ONLY ({}, PID {})", q.id, grant.program.as_str(), grant.pid);
                continue;
            }
            mind::println!("[NETPOLICY] QUESTION {}: {} (PID {}) ASKS FOR {}:{} TCP: \"{}\"", q.id, grant.program.as_str(), grant.pid,
                printable(q.host.as_str()), q.port, printable(q.why.as_str()));
            self.asked.push(Asked { id: q.id, badge: q.badge, pid: grant.pid, program: grant.program, host: q.host, port: q.port, why: q.why, since: now });
        }
    }

    fn waiting(&self) -> List<netpolicy::Question, 8> {
        let mut list = List::default();
        for q in &self.asked { list.push(netpolicy::Question { id: q.id, pid: q.pid, program: q.program, host: q.host, port: q.port, why: q.why }); }
        list
    }

    // The user's answer to question `id`, through the shell (000-NET-0049); `pid` is the shell's, for the policy's log.
    fn answer(&mut self, id: u32, choice: netpolicy::Choice, pid: u64) -> Result<(), Error> {
        let index = self.asked.iter().position(|q| q.id == id).ok_or(Error::NotFound)?;
        let q = self.asked.remove(index);
        let (program, host) = (q.program.as_str(), q.host.as_str());
        // A question asked before the proxy-only mode came on: no answer adds what the mode leaves out.
        if choice != netpolicy::Choice::No && !mode::may_ask(mode_of(&policy_text().unwrap_or_default()).0.as_ref(), program) {
            let _ = socket::decide(CONTROL, id, 0, false, false);
            mind::println!("[NETPOLICY] QUESTION {} OF {}: REFUSED: PROXY ONLY", id, program);
            return Err(Error::Denied);
        }
        if choice == netpolicy::Choice::No {
            let _ = socket::decide(CONTROL, id, 0, false, false);
            mind::println!("[NETPOLICY] QUESTION {} OF {}: REFUSED BY THE USER", id, program);
            return Ok(());
        }
        let address = parse_ip(host).or_else(|| if !is_name(host) { None } else {
            match lookup(program, host, resolver(&policy_text().unwrap_or_default())) {
                Looked::Found(address) => Some(address),
                Looked::Later => { mind::println!("[NETPOLICY] {}: {} NOT RESOLVED (NoNetwork)", program, printable(host)); None }
                Looked::Silent | Looked::Never => None,
            }
        });
        let Some(address) = address.filter(|&a| a != 0) else {
            let _ = socket::decide(CONTROL, id, 0, false, false);
            mind::println!("[NETPOLICY] QUESTION {} OF {}: {} NOT RESOLVED, REFUSED", id, program, printable(host));
            return Err(Error::NoNetwork);
        };
        // The stack that asked may have been started anew since: the answer is for this very question.
        let holds = |w: &socket::Question| (w.id, w.badge, w.port) == (id, q.badge, q.port) && w.host == q.host;
        if !matches!(socket::questions(CONTROL), Ok(Ok(waiting)) if waiting.as_slice().iter().any(holds)) { return Err(Error::NotFound); }
        match socket::decide(CONTROL, id, address, true, choice == netpolicy::Choice::Once) {
            Ok(Ok(())) => {}
            Ok(Err(socket::Error::Limit)) => return Err(Error::Limit),
            _ => return Err(Error::NotFound),
        }
        if let Some(grant) = self.grants.iter_mut().find(|g| g.badge == q.badge) {
            grant.direct |= !mode::loopback(address);
            // One given once is spent with the stack that held it.
            if choice != netpolicy::Choice::Once { grant.keep(&[Rule { address, port: q.port, protocol: Protocol::Tcp }]); }
        }
        let [a, b, c, d] = address.to_be_bytes();
        let kind = match choice { netpolicy::Choice::Once => "ONCE", netpolicy::Choice::Session => "FOR THIS RUN", _ => "ALWAYS" };
        mind::println!("[NETPOLICY] QUESTION {} OF {}: ALLOWED {} BY THE USER: {}.{}.{}.{}:{} TCP", id, program, kind, a, b, c, d, q.port);
        if choice == netpolicy::Choice::Always { Broker::add(pid, &alloc::format!("{} {} tcp {}", program, host, q.port))?; }
        Ok(())
    }

    // The policy's lines from `start`, comments and blank lines left out (108).
    fn lines(start: u32) -> List<Text<160>, 16> {
        let mut list = List::default();
        let text = policy_text().unwrap_or_default();
        for line in text.lines().map(normal).filter(|l| !l.is_empty()).skip(start as usize).take(16) {
            list.push(Text::new(&line).unwrap_or_default());
        }
        list
    }

    fn add(pid: u64, line: &str) -> Result<(), Error> {
        if !valid(line) { mind::println!("[NETPOLICY] CHANGE REFUSED FOR PID {}: NOT A POLICY LINE: {}", pid, line); return Err(Error::Invalid); }
        let mut text = policy_text().unwrap_or_default();
        if mode::names_the_mode(line) && mode_of(&text).0.is_some() {
            mind::println!("[NETPOLICY] CHANGE REFUSED FOR PID {}: THE POLICY HAS A PROXY-ONLY LINE ALREADY: {}", pid, line);
            return Err(Error::Invalid);
        }
        if !text.is_empty() && !text.ends_with('\n') { text.push('\n'); }
        text.push_str(&normal(line));
        text.push('\n');
        store(&text)?;
        mind::println!("[NETPOLICY] POLICY CHANGED BY PID {}: ADDED {}", pid, normal(line));
        Ok(())
    }

    fn remove(pid: u64, line: &str) -> Result<u32, Error> {
        let (target, text) = (normal(line), policy_text().unwrap_or_default());
        if target.is_empty() { return Err(Error::Invalid); }
        let kept: Vec<&str> = text.lines().filter(|l| normal(l) != target).collect();
        let removed = (text.lines().count() - kept.len()) as u32;
        if removed > 0 {
            store(&(kept.join("\n") + "\n"))?;
            mind::println!("[NETPOLICY] POLICY CHANGED BY PID {}: REMOVED {} ({} LINES)", pid, target, removed);
        }
        Ok(removed)
    }

    // The proxy-only mode turned on by a change (104000-NET-0121): every grant that reaches past loopback ends, the
    // proxy's and the exception's aside; asked again, the program gets a grant through the proxy.
    fn proxy_on(&mut self) {
        let text = policy_text().unwrap_or_default();
        let Some(mode) = mode_of(&text).0 else { return };
        while let Some(index) = self.grants.iter().position(|g| mode::ended_by(&mode, g.program.as_str(), g.direct)) { self.end(index, "PROXY ONLY: GRANT"); }
    }

    // Tells the stack the policy's preferred card, cards out of use and resolver: read from the policy when `read` or when
    // the last reading failed (the boot disk not mounted yet), else the ones known.
    fn prefer(&mut self, read: bool, now: u64) {
        let (card, off, dns) = match (self.preferred, self.off, self.resolver) {
            (Some(card), Some(off), Some(dns)) if !read && self.read => (card, off, dns),
            _ => {
                let text = policy_text();
                self.read = text.is_some();
                let text = text.unwrap_or_default();
                let (addr, port) = resolver(&text);
                let dns = if addr == 0 || mode::loopback(addr) { (0, 0) } else { (addr, if port == 0 { 53 } else { port }) };
                (default_card(&text), off_cards(&text), dns)
            }
        };
        // Said when the cards out of use change, and at start when there are any.
        if self.off != Some(off) && (off != 0 || self.off.is_some()) {
            mind::println!("[NETPOLICY] CARDS OUT OF USE FROM THE POLICY: {}", if off == 0 { alloc::format!("NONE") } else {
                (0..CARDS).filter(|k| off & 1 << k != 0).map(|k| alloc::format!("{}", k)).collect::<Vec<_>>().join(", ") });
        }
        self.off = Some(off);
        let _ = socket::withdraw(CONTROL, off);
        // Said when the policy names a card, or stops naming one.
        if self.preferred != Some(card) && (card != NO_CARD || self.preferred.is_some()) {
            if card == NO_CARD { mind::println!("[NETPOLICY] NO DEFAULT CARD IN THE POLICY") } else { mind::println!("[NETPOLICY] DEFAULT CARD {} FROM THE POLICY", card) }
        }
        self.preferred = Some(card);
        self.resolver = Some(dns);
        self.told = now;
        let _ = socket::prefer(CONTROL, card);
        let _ = socket::policy_resolver(CONTROL, dns.0, dns.1);
    }

    fn list(&self) -> List<netpolicy::Grant, 32> {
        let mut list = List::default();
        for g in &self.grants {
            let (left, used) = match socket::policy_usage(CONTROL, g.badge) { Ok(Ok(u)) => (u.left_ms, u.sent + u.received), _ => (0, 0) };
            list.push(netpolicy::Grant { badge: g.badge, program: g.program, rules: g.rules.len() as u8, left_ms: left, used });
        }
        list
    }
}

fn denied(what: &str, pid: u64) -> Error {
    mind::println!("[NETPOLICY] {} REFUSED FOR PID {}: A LAUNCH-ONLY CLIENT", what, pid);
    Error::Denied
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let mut broker = Broker { grants: Vec::new(), next_app: 0, next_boot: 0, preferred: None, off: None, resolver: None, told: 0, read: false, asked: Vec::new() };
    mind::println!("[NETPOLICY] READY: POLICY FROM {}", POLICY_FILE);
    broker.prefer(true, mind::time::uptime_ms() as u64);
    let (mut checked, mut looked) = (0u64, 0u64);
    loop {
        let now = mind::time::uptime_ms() as u64;
        if now - checked >= 1000 { checked = now; broker.expire(now); broker.questions(now); }
        if now - looked >= again::PENDING_MS { looked = now; broker.resolve_pending(); }
        if now - broker.told >= PREFER_MS { broker.prefer(false, now); }
        let Ok(request) = Endpoint::SERVICE.recv_timeout(RECEIVED, 1000) else { continue };
        if !request.is_call { continue; }
        let _ = match netpolicy::decode(&request, RECEIVED) {
            Err(reason) => wire::reject(reason),
            Ok((netpolicy::Request::Prepare { program }, call)) => netpolicy::reply_prepare(call, broker.prepare(program.as_str(), request.badge, request.sender)),
            // A launch-only client (link's in its developer mode) may not change the policy or end grants (800-NET-0038).
            Ok((netpolicy::Request::Revoke { .. }, call)) if !may_change_policy(request.badge) => netpolicy::reply_revoke(call, Err(denied("REVOKE", request.sender))),
            Ok((netpolicy::Request::Add { .. }, call)) if !may_change_policy(request.badge) => netpolicy::reply_add(call, Err(denied("ADD", request.sender))),
            Ok((netpolicy::Request::Remove { .. }, call)) if !may_change_policy(request.badge) => netpolicy::reply_remove(call, Err(denied("REMOVE", request.sender))),
            // Only the shell puts a question to the user and answers it (1.3).
            Ok((netpolicy::Request::Questions, call)) if !may_change_policy(request.badge) => netpolicy::reply_questions(call, Err(denied("QUESTIONS", request.sender))),
            Ok((netpolicy::Request::Answer { .. }, call)) if !may_change_policy(request.badge) => netpolicy::reply_answer(call, Err(denied("ANSWER", request.sender))),
            Ok((netpolicy::Request::Questions, call)) => netpolicy::reply_questions(call, Ok(broker.waiting().as_slice())),
            Ok((netpolicy::Request::Answer { id, choice }, call)) => {
                let answered = broker.answer(id, choice, request.sender);
                if answered.is_ok() && choice == netpolicy::Choice::Always { broker.prefer(true, now); }
                netpolicy::reply_answer(call, answered)
            }
            Ok((netpolicy::Request::Take { badge }, call)) => {
                // The capability goes out once, to the launcher that prepared it.
                let result = match broker.grants.iter_mut().find(|g| g.badge == badge && !g.taken) { Some(g) => { g.taken = true; Ok(g.cap) } None => Err(Error::NotFound) };
                netpolicy::reply_take(call, result)
            }
            Ok((netpolicy::Request::Bind { badge, pid }, call)) => {
                let result = if pid == 0 {
                    Err(Error::Invalid)
                } else {
                    match broker.grants.iter_mut().find(|g| g.badge == badge && g.pid == 0) {
                        Some(g) => {
                            g.pid = pid;
                            if !g.program.as_str().contains('/') {
                                let _ = socket::policy_bind(CONTROL, badge, pid);
                            }
                            Ok(())
                        }
                        None => Err(Error::NotFound),
                    }
                };
                netpolicy::reply_bind(call, result)
            }
            Ok((netpolicy::Request::Revoke { program }, call)) => netpolicy::reply_revoke(call, Ok(broker.revoke(program.as_str()))),
            Ok((netpolicy::Request::List, call)) => netpolicy::reply_list(call, broker.list().as_slice()),
            Ok((netpolicy::Request::Lines { start }, call)) => netpolicy::reply_lines(call, Broker::lines(start).as_slice()),
            Ok((netpolicy::Request::Add { line }, call)) => {
                let added = Broker::add(request.sender, line.as_str());
                if added.is_ok() { broker.prefer(true, now); }
                if added.is_ok() && mode::names_the_mode(line.as_str()) { broker.proxy_on(); }
                netpolicy::reply_add(call, added)
            }
            Ok((netpolicy::Request::Remove { line }, call)) => {
                let removed = Broker::remove(request.sender, line.as_str());
                if removed.is_ok_and(|n| n > 0) { broker.prefer(true, now); }
                netpolicy::reply_remove(call, removed)
            }
        };
    }
}
