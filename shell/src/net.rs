//! `net`: diagnostics of the network card driver (idl/net.wit) through the client init grants the shell.
use core::fmt::Write;
use mind::abi::SLOT_NET;
use mind::idl::{net, wire};
use mind::ipc::Endpoint;

const SOURCE: [u8; 4] = [10, 0, 2, 15]; // the address QEMU user networking hands out
const ARP_WAIT_MS: u64 = 1000; // how long an ARP request waits for its answer, by the clock (000-APP-0119)

fn mac(out: &mut impl Write, mac: &[u8]) { for (i, byte) in mac.iter().enumerate() { let _ = write!(out, "{}{:02X}", if i == 0 { "" } else { ":" }, byte); } }

fn ipv4(text: &str) -> Option<[u8; 4]> {
    let mut address = [0u8; 4]; let mut parts = text.split('.');
    for byte in address.iter_mut() { *byte = parts.next()?.parse().ok()?; }
    parts.next().is_none().then_some(address)
}

pub fn command(out: &mut impl Write, args: &[u8]) {
    let endpoint = Endpoint(SLOT_NET);
    let info = match net::info(endpoint) {
        Ok(Ok(info)) => info,
        Ok(Err(_)) | Err(_) => { let _ = writeln!(out, "NET: NO NETWORK CARD"); return; }
    };
    let own = info.mac.to_be_bytes(); let own = [own[2], own[3], own[4], own[5], own[6], own[7]];
    let text = core::str::from_utf8(args).unwrap_or("");
    let mut words = text.split_whitespace();
    match (words.next(), words.next()) {
        (None, _) => {
            let counters = net::counters(endpoint).unwrap_or_default();
            let _ = write!(out, "NET MAC="); mac(out, &own);
            let _ = writeln!(out, " LINK={} MTU={} SENT={} RECEIVED={} DROPPED={} INTERRUPTS={}", if info.link { "UP" } else { "DOWN" }, info.mtu,
                             counters.sent, counters.received, counters.dropped, counters.interrupts);
        }
        (Some(w), Some(target)) if w.eq_ignore_ascii_case("arp") => {
            let Some(target) = ipv4(target) else { let _ = writeln!(out, "NET ARP <A.B.C.D>"); return };
            arp(out, endpoint, own, target);
        }
        _ => { let _ = writeln!(out, "NET [ARP <A.B.C.D>]"); }
    }
}

// Broadcasts "who has `target`" and waits up to a second for the answer.
fn arp(out: &mut impl Write, endpoint: Endpoint, own: [u8; 6], target: [u8; 4]) {
    let mut frame = [0u8; 42];
    frame[0..6].fill(0xFF); frame[6..12].copy_from_slice(&own); frame[12..14].copy_from_slice(&[0x08, 0x06]);
    frame[14..22].copy_from_slice(&[0, 1, 0x08, 0, 6, 4, 0, 1]); // Ethernet, IPv4, request
    frame[22..28].copy_from_slice(&own); frame[28..32].copy_from_slice(&SOURCE); frame[38..42].copy_from_slice(&target);
    if !matches!(net::send(endpoint, &frame), Ok(Ok(()))) { let _ = writeln!(out, "NET: SEND FAILED"); return; }
    let mut buffer = [0u8; 1514];
    // A second from the request by the clock, however many frames come or the machine is loaded (000-APP-0119): the
    // driver answers `wait` once a frame is there, so no frame means no buffer call; one that keeps no more waiters
    // answers 0 at once, and the frames are then looked for every 10 ms.
    let deadline = mind::time::uptime_ms() as u64 + ARP_WAIT_MS;
    while let Some(left) = deadline.checked_sub(mind::time::uptime_ms() as u64).filter(|&left| left > 0) {
        if !matches!(wire::with_timeout(left as u32, || net::wait(endpoint)), Ok(n) if n > 0) {
            mind::time::sleep(10);
        }
        while let Ok(Ok(len)) = net::receive(endpoint, &mut buffer) {
            let reply = &buffer[..len.min(buffer.len())];
            if reply.len() >= 42 && reply[12..14] == [0x08, 0x06] && reply[20..22] == [0, 2] && reply[28..32] == target {
                let _ = write!(out, "ARP {}.{}.{}.{} IS AT ", target[0], target[1], target[2], target[3]); mac(out, &reply[22..28]);
                let _ = writeln!(out);
                return;
            }
        }
    }
    let _ = writeln!(out, "ARP {}.{}.{}.{}: NO ANSWER", target[0], target[1], target[2], target[3]);
}

// Commands over the network stack (idl/socket.wit): ip, ping, nslookup, fetch.
use mind::abi::SLOT_SOCKET;
use mind::idl::socket::{self, Error};

const STACK: Endpoint = Endpoint(SLOT_SOCKET);

fn dotted(out: &mut impl Write, address: u32) { let b = address.to_be_bytes(); let _ = write!(out, "{}.{}.{}.{}", b[0], b[1], b[2], b[3]); }
fn failed(out: &mut impl Write, what: &str, error: Error) { let _ = writeln!(out, "{}: {:?}", what, error); }
fn stack_failed(out: &mut impl Write) { let _ = writeln!(out, "NET: NO NETWORK STACK"); }

// An address from `a.b.c.d` or a name looked up through the configured DNS server.
fn address(out: &mut impl Write, host: &str) -> Option<u32> {
    if let Some(ip) = ipv4(host) { return Some(u32::from_be_bytes(ip)); }
    match socket::resolve(STACK, host, 0, 0, 3000) {
        Ok(Ok(address)) => Some(address),
        Ok(Err(error)) => { failed(out, host, error); None }
        Err(_) => { stack_failed(out); None }
    }
}

pub fn ip(out: &mut impl Write, args: &[u8]) {
    // ip offload on|off (issue 106): the cards complete TCP and UDP checksums of sent frames, or the stack does.
    let mut words = core::str::from_utf8(args).unwrap_or("").split_whitespace();
    if let Some(word) = words.next() {
        if word != "offload" { let _ = writeln!(out, "IP [OFFLOAD ON|OFF]"); return }
        let enable = match words.next().unwrap_or("") { "on" => true, "off" => false, _ => { let _ = writeln!(out, "IP OFFLOAD ON|OFF"); return } };
        match socket::offload(STACK, enable) {
            Ok(Ok(cards)) => { let _ = writeln!(out, "CHECKSUM OFFLOAD {}: {} CARD(S)", if enable { "ON" } else { "OFF" }, cards.count_ones()); }
            Ok(Err(error)) => failed(out, "IP OFFLOAD", error),
            Err(_) => stack_failed(out),
        }
        return;
    }
    match socket::config(STACK) {
        Ok(Ok(c)) => {
            let _ = write!(out, "IP "); dotted(out, c.address); let _ = write!(out, "/{} GATEWAY ", c.prefix); dotted(out, c.gateway);
            let _ = write!(out, " DNS "); dotted(out, c.dns); let _ = writeln!(out, " ({})", if c.dhcp { "DHCP" } else { "STATIC" });
        }
        Ok(Err(error)) => failed(out, "IP", error),
        Err(_) => { stack_failed(out); return }
    }
    // Every card (issue 105): its address and the frames it carried, then its kind and whether it is the preferred and
    // the default one (socket.wit 2.5, 550-APP-0085); a card the stack has a slot for but no driver yet, by its kind.
    let cards = match socket::cards(STACK) { Ok(Ok(cards)) => cards, _ => Default::default() };
    let interfaces = match socket::interfaces(STACK) { Ok(Ok(interfaces)) => interfaces, _ => Default::default() };
    // The cards the policy took out of use (socket.wit 2.11, 550-APP-0129); an older stack names none.
    let withdrawn = match socket::withdrawn(STACK) { Ok(Ok(bits)) => bits, _ => 0 };
    for i in interfaces.as_slice() {
        let _ = write!(out, "CARD {} MAC ", i.card); mac(out, &i.mac.to_be_bytes()[2..]);
        let _ = write!(out, " IP "); dotted(out, i.address); let _ = write!(out, "/{} GATEWAY ", i.prefix); dotted(out, i.gateway);
        let _ = write!(out, " SENT={} RECEIVED={}", i.sent, i.received);
        if let Some(card) = cards.as_slice().iter().find(|c| c.card == i.card) { state(out, card, withdrawn); }
        let _ = writeln!(out);
    }
    for card in cards.as_slice().iter().filter(|c| !interfaces.as_slice().iter().any(|i| i.card == c.card)) {
        let _ = write!(out, "CARD {}", card.card); state(out, card, withdrawn);
        let _ = writeln!(out, "{}", if card.present { "" } else { " NOT THERE" });
    }
}

/// Every card's frames as the stack counts them, the Wi-Fi station's too, the default card marked (shell.wit 1.7,
/// 000-APP-0096).
pub fn card_counters() -> Result<mind::idl::codec::List<mind::idl::shell::CardCounters, 4>, mind::idl::shell::Error> {
    let Ok(Ok(interfaces)) = socket::interfaces(STACK) else { return Err(mind::idl::shell::Error::Unavailable) };
    let cards = match socket::cards(STACK) { Ok(Ok(cards)) => cards, _ => Default::default() };
    // An empty answer once in the log, with the cards the stack knows, for a machine whose wm says NET: NO CARD.
    static EMPTY_LOGGED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    if interfaces.as_slice().is_empty() && !EMPTY_LOGGED.swap(true, core::sync::atomic::Ordering::Relaxed) {
        mind::println!("[SHELL] NET-COUNTERS: THE STACK LISTS NO INTERFACE ({} CARDS, {} UP)", cards.as_slice().len(), cards.as_slice().iter().filter(|c| c.up).count());
    }
    let mut list = mind::idl::codec::List::default();
    for i in interfaces.as_slice() {
        let card = cards.as_slice().iter().find(|c| c.card == i.card);
        list.push(mind::idl::shell::CardCounters { card: i.card, wireless: card.is_some_and(|c| c.kind == socket::CardKind::Wireless),
                                                    default: card.is_some_and(|c| c.default), sent: i.sent, received: i.received });
    }
    Ok(list)
}

// A card's kind, then DOWN, PREFERRED, DEFAULT and OFF where they apply.
fn state(out: &mut impl Write, card: &socket::Card, withdrawn: u8) {
    let _ = write!(out, "{}", crate::netstat::card_words(card.kind == socket::CardKind::Wireless, card.present && !card.up, card.preferred, card.default,
        crate::netstat::off(withdrawn, card.card)));
}

// `ping [-c count] [-i seconds] [-w seconds] [-f] [-s bytes] [-p hex] host` (000-APP-0095): each line on the screen as
// it comes, Esc or Ctrl+C stopping it, then the tally. `-s` and `-p` go through `ping-with` (socket.wit 2.6), whose answer
// says the reply's size and whether its data are what was sent. A request the policy or the stack refuses for good ends it.
pub fn ping(shell: &mut crate::Shell, args: &[u8]) {
    let asked = match crate::ping::parse(core::str::from_utf8(args).unwrap_or("")) { Ok(asked) => asked, Err(usage) => { let _ = writeln!(shell.term, "{}", usage); return } };
    let Some(target) = address(&mut shell.term, asked.host) else { return };
    let (mut tally, mut dots, mut stopped) = (crate::ping::Tally::default(), false, false);
    while asked.count == 0 || tally.sent < asked.count {
        let started = mind::time::uptime_ms() as u64;
        let out = &mut shell.term;
        // The round trip, and with -s or -p the reply's data bytes and whether they are what was sent.
        let echo = match asked.size {
            Some(size) => socket::ping_with(STACK, target, asked.wait_ms, size, asked.pattern()).map(|r| r.map(|e| (e.time_us, Some((e.size, e.matched))))),
            None => socket::ping(STACK, target, asked.wait_ms).map(|r| r.map(|us| (us, None))),
        };
        match echo {
            Ok(Ok((us, data))) => {
                tally.reply(us);
                if let Some((_, false)) = data { tally.bad_data(); }
                if !asked.fast {
                    crate::ping::place(out, tally.sent, asked.count);
                    let _ = write!(out, "REPLY FROM "); dotted(out, target);
                    match data {
                        Some((bytes, matched)) => { let _ = writeln!(out, ": {} BYTES, TIME={} US{}", bytes, us, if matched { "" } else { ", BAD DATA" }); }
                        None => { let _ = writeln!(out, ": TIME={} US", us); }
                    }
                }
            }
            Ok(Err(Error::Timeout)) if asked.fast => { tally.lost(); dots = true; let _ = write!(out, "."); }
            Ok(Err(error)) => {
                tally.lost();
                if core::mem::take(&mut dots) { let _ = writeln!(out); }
                crate::ping::place(out, tally.sent, asked.count);
                failed(out, "PING", error);
                if matches!(error, Error::Denied | Error::Invalid) { break; }
            }
            // A stack older than socket.wit 2.6 rejects the call it does not know.
            Err(mind::sys::Error::Invalid) if asked.sized() => { let _ = writeln!(out, "PING: THIS NETWORK STACK SENDS NO -S OR -P (IT IS OLDER THAN SOCKET.WIT 2.6)"); return; }
            Err(_) => { stack_failed(out); return; }
        }
        // The wait for the next request, the screen kept up to date and Esc watched meanwhile.
        let next = started + asked.interval_ms as u64;
        loop {
            shell.term.render(None);
            if crate::msh::interrupted(shell) { stopped = true; break; }
            let now = mind::time::uptime_ms() as u64;
            if now >= next || asked.count != 0 && tally.sent >= asked.count { break; }
            let _ = mind::time::sleep((next - now).min(10) as usize);
        }
        if stopped { break; }
    }
    if dots { let _ = writeln!(shell.term); }
    if stopped { let _ = writeln!(shell.term, "^C"); }
    tally.line(&mut shell.term, stopped);
}

pub fn nslookup(out: &mut impl Write, args: &[u8]) {
    let text = core::str::from_utf8(args).unwrap_or("");
    let mut words = text.split_whitespace();
    let Some(name) = words.next() else { let _ = writeln!(out, "NSLOOKUP <NAME> [SERVER[:PORT]]"); return };
    let (server, port) = match words.next() {
        None => (0, 0),
        Some(server) => {
            let (host, port) = server.split_once(':').unwrap_or((server, "53"));
            match (ipv4(host), port.parse::<u16>()) { (Some(ip), Ok(port)) => (u32::from_be_bytes(ip), port), _ => { let _ = writeln!(out, "NSLOOKUP: BAD SERVER"); return } }
        }
    };
    match socket::resolve(STACK, name, server, port, 3000) {
        Ok(Ok(address)) => { let _ = write!(out, "NAME {} ADDRESS ", name); dotted(out, address); let _ = writeln!(out); }
        Ok(Err(error)) => failed(out, name, error),
        Err(_) => stack_failed(out),
    }
}

// fetch <host>[:port] [path]: HTTP/1.0 GET; prints the response (up to 2 KiB) and its size.
pub fn fetch(out: &mut impl Write, args: &[u8]) {
    let text = core::str::from_utf8(args).unwrap_or("");
    let mut words = text.split_whitespace();
    let Some(target) = words.next() else { let _ = writeln!(out, "FETCH <HOST>[:PORT] [PATH]"); return };
    let path = words.next().unwrap_or("/");
    let (host, port) = target.split_once(':').unwrap_or((target, "80"));
    let Ok(port) = port.parse::<u16>() else { let _ = writeln!(out, "FETCH: BAD PORT"); return };
    let Some(address) = address(out, host) else { return };
    let handle = match socket::tcp_connect(STACK, address, port, 5000) {
        Ok(Ok(handle)) => handle,
        Ok(Err(error)) => { failed(out, "FETCH", error); return }
        Err(_) => { stack_failed(out); return }
    };
    let mut request = mind::util::FixedBuf::<512>::new();
    let _ = write!(request, "GET {} HTTP/1.0\r\nHost: {}\r\nUser-Agent: mind-core\r\n\r\n", path, host);
    let mut sent = 0;
    while sent < request.as_bytes().len() {
        match socket::tcp_send(STACK, handle, &request.as_bytes()[sent..]) {
            Ok(Ok(n)) => { sent += n as usize; if n == 0 { mind::time::sleep(10); } }
            _ => { let _ = writeln!(out, "FETCH: SEND FAILED"); let _ = socket::close(STACK, handle); return }
        }
    }
    let (mut total, mut shown) = (0usize, 0usize);
    let mut buffer = [0u8; 4096];
    let deadline = mind::time::uptime_ms() + 10_000;
    loop {
        match socket::tcp_receive(STACK, handle, 4096, &mut buffer) {
            Ok(Ok(n)) => {
                let show = n.min(2048 - shown);
                for &byte in &buffer[..show] { let _ = out.write_char(if byte == b'\n' || (0x20..0x7F).contains(&byte) { byte as char } else if byte == b'\r' { continue } else { '.' }); }
                shown += show; total += n;
            }
            Ok(Err(Error::Again)) if mind::time::uptime_ms() < deadline => { mind::time::sleep(10); }
            Ok(Err(Error::Closed)) => break,
            Ok(Err(error)) => { failed(out, "FETCH", error); break }
            Err(_) => { stack_failed(out); break }
        }
    }
    let _ = socket::close(STACK, handle);
    let _ = writeln!(out, "\nFETCH: {} BYTES", total);
}

// Flow grants of the network policy broker (idl/netpolicy.wit, issue 102).
use mind::abi::SLOT_NETPOLICY;
use mind::idl::netpolicy;

const BROKER: Endpoint = Endpoint(SLOT_NETPOLICY);

#[path = "../../apppkg/src/format.rs"]
mod format;
use format::FORMAT_LINE;

/// If `<pkg>/<entry>` itself has no policy, checks whether the installed package's current MANIFEST (`FORMAT_LINE`)
/// declares `helper <hpath>` lines and prepares a grant for the first declared helper (`<pkg>/<helper>`) that has a
/// policy (`264-LBD-0003`, `MC-3.1`, `MC-3.4`). `netstack` enforces `loader::program-of(pid) == "<pkg>/<helper>"`
/// (`socket.wit` 2.17), so `<pkg>/<entry>` itself cannot use the lent capability — it can only pass it to that helper.
fn prepare_declared_helper(program: &str) -> Option<u16> {
    let (pkg, entry_helper) = program.split_once('/')?;
    let base = if mind::fs::Dir::root("apps").is_ok() { "apps:" } else { "data/apps/" };
    let mut cur_path = mind::util::FixedBuf::<64>::new();
    let _ = write!(cur_path, "{}{}/current", base, pkg);
    let mut cur_buf = [0u8; 24];
    let n = mind::fs::File::open(cur_path.as_str()).ok().and_then(|f| f.read_at(0, &mut cur_buf).ok())?;
    let ver = core::str::from_utf8(&cur_buf[..n]).ok()?.trim();
    if ver.is_empty() || !ver.bytes().all(|b| b.is_ascii_digit()) { return None; }
    let mut man_path = mind::util::FixedBuf::<96>::new();
    let _ = write!(man_path, "{}{}/{}/MANIFEST", base, pkg, ver);
    let file = mind::fs::File::open(man_path.as_str()).ok()?;
    let size = file.size();
    if size == 0 || size > 512 * 1024 { return None; }
    let mut pages = mind::mem::Pages::new(size)?;
    if file.read_at(0, &mut pages.as_mut_slice()[..size]).ok()? != size { return None; }
    let text = core::str::from_utf8(&pages.as_slice()[..size]).ok()?;
    let mut lines = text.lines();
    if lines.next()? != FORMAT_LINE { return None; }
    for line in lines {
        let Some(hpath) = line.strip_prefix("helper ") else { continue };
        let hpath = hpath.trim();
        let hstem = if hpath.len() >= 4 && hpath.as_bytes()[hpath.len() - 4..].eq_ignore_ascii_case(b".elf") {
            &hpath[..hpath.len() - 4]
        } else {
            hpath
        };
        if hstem.is_empty() || hstem.eq_ignore_ascii_case(entry_helper) || pkg.len() + 1 + hstem.len() > 63 {
            continue;
        }
        let mut candidate = mind::util::FixedBuf::<64>::new();
        let _ = write!(candidate, "{}/", pkg);
        for b in hstem.bytes() { let _ = candidate.write_char(b.to_ascii_lowercase() as char); }
        if let Ok(Ok(badge)) = netpolicy::prepare(BROKER, candidate.as_str()) {
            return Some(badge);
        }
    }
    None
}

/// Asks the broker for a grant for program `path` and passes it to `lend` (through the fixed slot `receive`); a
/// program the policy names nothing for runs without the network.
pub fn grant(out: &mut impl Write, path: &str, receive: usize, lend: impl FnOnce(usize) -> Result<(), mind::sys::Error>) -> Result<Option<u16>, mind::sys::Error> {
    let mut id_buf = [0u8; 64];
    let Some(program) = mind::network::program_identity(path, &mut id_buf) else {
        let _ = writeln!(out, "NETWORK FOR {}: {:?}", path, netpolicy::Error::Invalid);
        return Ok(None);
    };
    let badge = match netpolicy::prepare(BROKER, program) {
        Ok(Ok(badge)) => badge,
        Ok(Err(netpolicy::Error::NoPolicy)) => match prepare_declared_helper(program) {
            Some(badge) => badge,
            None => { let _ = writeln!(out, "NETWORK FOR {}: {:?}", program, netpolicy::Error::NoPolicy); return Ok(None); }
        },
        Ok(Err(error)) => { let _ = writeln!(out, "NETWORK FOR {}: {:?}", program, error); return Ok(None); }
        Err(_) => { let _ = writeln!(out, "NETWORK FOR {}: NO POLICY BROKER", program); return Ok(None); }
    };
    if !matches!(netpolicy::take(BROKER, badge, receive), Ok(Ok(()))) { let _ = writeln!(out, "NETWORK FOR {}: GRANT LOST", program); return Ok(None); }
    let result = lend(receive);
    let _ = mind::ipc::drop_cap(receive); // the loader holds its copy now
    result.map(|()| Some(badge))
}

/// Ties grant `badge` to the started program: the broker drops it when the program ends.
pub fn bind(badge: u16, pid: u64) { let _ = netpolicy::bind(BROKER, badge, pid); }

pub fn grants(out: &mut impl Write) {
    match netpolicy::list(BROKER) {
        Ok(list) if list.is_empty() => { let _ = writeln!(out, "NO NETWORK GRANTS"); }
        Ok(list) => for g in list.as_slice() { let _ = writeln!(out, "GRANT {} {} RULES={} LEFT={} S USED={} BYTES", g.badge, g.program, g.rules, g.left_ms / 1000, g.used); },
        Err(_) => { let _ = writeln!(out, "NET: NO POLICY BROKER"); }
    }
}

// netstat [-i] (000-APP-0031): the stack's open sockets (socket.wit 2.4 `sockets`, every one for the operator), each
// under the program whose grant opened it (netpolicy `list`), else its task's name; then the cards as `ip` shows them.
// -i: the cards alone.
pub fn netstat(out: &mut impl Write, args: &[u8]) {
    let args = core::str::from_utf8(args).unwrap_or("").trim();
    if !args.is_empty() && args != "-i" { let _ = writeln!(out, "NETSTAT [-I]"); return; }
    if args.is_empty() {
        let grants = netpolicy::list(BROKER).unwrap_or_default();
        let (tasks, count) = crate::tasks();
        let _ = writeln!(out, "{}", crate::netstat::HEADER);
        let (mut start, mut shown) = (0u32, 0usize);
        loop {
            let page = match socket::sockets(STACK, start) {
                Ok(Ok(page)) => page,
                Ok(Err(error)) => { failed(out, "NETSTAT", error); return }
                Err(_) => { stack_failed(out); return }
            };
            for s in page.as_slice() {
                let grant = grants.as_slice().iter().find(|g| g.badge == s.badge).map(|g| g.program.as_str());
                let task = tasks[..count].iter().find(|t| t.pid == s.pid).map(|t| crate::label(&t.name));
                let program = grant.or(task).unwrap_or(if s.badge == mind::network::BADGE_OPERATOR { "shell" } else { "?" });
                let protocol = match s.protocol { socket::Protocol::Tcp => "TCP", socket::Protocol::Udp => "UDP", socket::Protocol::Icmp => "ICMP" };
                let row = crate::netstat::Row { protocol, local_port: s.local_port, remote: Some((s.remote_address, s.remote_port)), state: crate::netstat::state(s.state as usize),
                                                sent: s.sent, received: s.received, program, pid: s.pid };
                let _ = writeln!(out, "{}", crate::netstat::line(&row));
            }
            shown += page.len();
            if page.len() < 32 { break; }
            start += 32;
        }
        let _ = writeln!(out, "{} SOCKET(S)", shown);
    }
    ip(out, b"");
}

pub fn revoke(out: &mut impl Write, args: &[u8]) {
    let Some(program) = core::str::from_utf8(args).ok().and_then(|t| t.split_whitespace().next()) else { let _ = writeln!(out, "NETREVOKE <PROGRAM>"); return };
    match netpolicy::revoke(BROKER, program) {
        Ok(Ok(n)) => { let _ = writeln!(out, "REVOKED {} GRANTS OF {}", n, program); }
        Ok(Err(error)) => { let _ = writeln!(out, "NETREVOKE: {:?}", error); }
        Err(_) => { let _ = writeln!(out, "NET: NO POLICY BROKER"); }
    }
}

// The policy's lines as the broker gives them, one to a line; None without the broker.
fn policy_text() -> Option<alloc::string::String> {
    let (mut text, mut start) = (alloc::string::String::new(), 0);
    loop {
        let lines = netpolicy::lines(BROKER, start).ok()?;
        if lines.is_empty() { return Some(text); }
        for line in lines.as_slice() { text.push_str(line.as_str()); text.push('\n'); }
        start += lines.len() as u32;
    }
}

// The proxy-only mode in `text`, as the broker reads it: comments left out, its first well-formed line.
fn mode_of(text: &str) -> (Option<crate::netmode::Mode<'_>>, usize) {
    crate::netmode::mode_of(text.lines().map(|l| l.split('#').next().unwrap_or("").trim()))
}

// The line the proxy-only mode is on by in `text`, as the broker picks it: comments left out, the first well-formed one.
fn mode_line(text: &str) -> Option<&str> {
    text.lines().map(|l| l.split('#').next().unwrap_or("").trim()).find(|l| crate::netmode::names_the_mode(l) && crate::netmode::proxy_only_line(l).is_some())
}

// netpolicy [add LINE | remove LINE] (108, netpolicy.wit 1.1): the lines of the policy in force; a change only after
// the user agreed to it on the keyboard or the serial line, which no program can type into.
pub fn policy(shell: &mut crate::Shell, args: &[u8]) {
    let args = core::str::from_utf8(args).unwrap_or("").trim();
    let (verb, line) = args.split_once(char::is_whitespace).map_or((args, ""), |(v, l)| (v, l.trim()));
    let out = &mut shell.term;
    match verb {
        "" => {
            let Some(text) = policy_text() else { let _ = writeln!(out, "NET: NO POLICY BROKER"); return };
            for line in text.lines() { let _ = writeln!(out, "{}", line); }
            if text.is_empty() { let _ = writeln!(out, "NETPOLICY: NO LINES"); }
            // The proxy-only mode by the broker's own rule (104000-APP-0183): last, where wm's Settings read it.
            let (mode, more) = mode_of(&text);
            if let Some(line) = crate::proxymode::left_out(more) { let _ = writeln!(out, "{}", line); }
            let _ = writeln!(out, "{}", crate::proxymode::summary(mode.map(|m| (m.proxy, m.port))));
        }
        "add" | "remove" if !line.is_empty() => {
            let question = alloc::format!("{} THE NETWORK POLICY LINE \"{}\"?", if verb == "add" { "ADD" } else { "REMOVE" }, line);
            // A boot service's grant is taken once a boot and never renewed: a line that ends it is said first (801-APP-0143).
            if let Some(note) = (verb == "add").then(|| crate::grantterm::note(line, &mind::abi::BOOT_SERVICES[..])).flatten() {
                let _ = writeln!(shell.term, "{}", note);
            }
            // What the change does to the proxy-only mode, said before the question (104000-APP-0183).
            let text = policy_text().unwrap_or_default();
            let mode = mode_line(&text).and_then(|on| Some((crate::netmode::proxy_only_line(on)?, on)));
            let named = crate::netmode::names_the_mode(line);
            if let Some(note) = crate::proxymode::change_note(verb == "add", line, named, crate::netmode::proxy_only_line(line), mode) {
                let _ = writeln!(shell.term, "{}", note);
            }
            if !crate::msh::ask(shell, &question) { let _ = writeln!(shell.term, "NETPOLICY: NOT CHANGED"); return; }
            let out = &mut shell.term;
            let result = if verb == "add" { netpolicy::add(BROKER, line).map(|r| r.map(|()| 1)) } else { netpolicy::remove(BROKER, line) };
            match result {
                Ok(Ok(n)) => { let _ = writeln!(out, "NETPOLICY: {} {} LINE(S)", if verb == "add" { "ADDED" } else { "REMOVED" }, n); }
                Ok(Err(error)) => { let _ = writeln!(out, "NETPOLICY: {:?}", error); }
                Err(_) => { let _ = writeln!(out, "NET: NO POLICY BROKER"); }
            }
        }
        _ => { let _ = writeln!(out, "USAGE: NETPOLICY [ADD <LINE> | REMOVE <LINE>]"); }
    }
}

// TLS over the shell's own flow (idl/tls.wit, issue 103): https, tls cert.
use mind::abi::SLOT_TLS;
use mind::tls;

const TLS: Endpoint = Endpoint(SLOT_TLS);

// https [-c] <host>[:port] [path] [name]: HTTP/1.0 GET over TLS 1.3; the server must present a certificate for `name`
// (default: the host) from a root in tlsroots.pem. -c offers the device certificate when the server asks for one.
pub fn https(out: &mut impl Write, args: &[u8]) {
    let text = core::str::from_utf8(args).unwrap_or("");
    let mut words = text.split_whitespace().peekable();
    let client_certificate = words.next_if_eq(&"-c").is_some();
    let Some(target) = words.next() else { let _ = writeln!(out, "HTTPS [-C] <HOST>[:PORT] [PATH] [NAME]"); return };
    let path = words.next().unwrap_or("/");
    let (host, port) = target.split_once(':').unwrap_or((target, "443"));
    let name = words.next().unwrap_or(host);
    let Ok(port) = port.parse::<u16>() else { let _ = writeln!(out, "HTTPS: BAD PORT"); return };
    let Some(address) = address(out, host) else { return };
    let session = match tls::attach(TLS, SLOT_SOCKET) {
        Ok(Ok(session)) => session,
        Ok(Err(error)) => { let _ = writeln!(out, "HTTPS: {:?}", error); return }
        Err(_) => { let _ = writeln!(out, "HTTPS: NO TLS SERVICE"); return }
    };
    match tls::connect(TLS, session, name, address, port, client_certificate, 10_000) {
        Ok(Ok(peer)) => { let _ = writeln!(out, "HTTPS: {} VERIFIED, TLS 1.3 SUITE {:04X}{}", name, peer.suite, if peer.client_certificate { ", CLIENT CERTIFICATE SENT" } else { "" }); }
        Ok(Err(error)) => { let _ = writeln!(out, "HTTPS: {:?}", error); let _ = tls::close(TLS, session); return }
        Err(_) => { let _ = writeln!(out, "HTTPS: NO TLS SERVICE"); return }
    }
    let mut request = mind::util::FixedBuf::<512>::new();
    let _ = write!(request, "GET {} HTTP/1.0\r\nHost: {}\r\nUser-Agent: mind-core\r\n\r\n", path, name);
    if !matches!(tls::send(TLS, session, request.as_bytes()), Ok(Ok(_))) { let _ = writeln!(out, "HTTPS: SEND FAILED"); let _ = tls::close(TLS, session); return }
    let (mut total, mut shown) = (0usize, 0usize);
    let mut buffer = [0u8; 4096];
    let deadline = mind::time::uptime_ms() + 10_000;
    loop {
        match tls::receive(TLS, session, 4096, &mut buffer) {
            Ok(Ok(n)) => {
                let show = n.min(2048 - shown);
                for &byte in &buffer[..show] { let _ = out.write_char(if byte == b'\n' || (0x20..0x7F).contains(&byte) { byte as char } else if byte == b'\r' { continue } else { '.' }); }
                shown += show; total += n;
            }
            Ok(Err(tls::Error::Again)) if mind::time::uptime_ms() < deadline => { mind::time::sleep(10); }
            Ok(Err(tls::Error::Closed)) => break,
            Ok(Err(error)) => { let _ = writeln!(out, "HTTPS: {:?}", error); break }
            Err(_) => { let _ = writeln!(out, "HTTPS: NO TLS SERVICE"); break }
        }
    }
    let _ = tls::close(TLS, session);
    let _ = writeln!(out, "\nHTTPS: {} BYTES", total);
}

// tls cert: the device certificate in PEM (the key service keeps the private key).
pub fn tls_command(out: &mut impl Write, args: &[u8]) {
    if core::str::from_utf8(args).unwrap_or("").trim() != "cert" { let _ = writeln!(out, "TLS CERT"); return }
    let mut der = [0u8; 512];
    let length = match tls::certificate(TLS, &mut der) {
        Ok(Ok(length)) => length,
        Ok(Err(error)) => { let _ = writeln!(out, "TLS: {:?}", error); return }
        Err(_) => { let _ = writeln!(out, "TLS: NO TLS SERVICE"); return }
    };
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let _ = writeln!(out, "-----BEGIN CERTIFICATE-----");
    for (index, chunk) in der[..length].chunks(3).enumerate() {
        let bits = chunk.iter().enumerate().fold(0u32, |acc, (i, &b)| acc | (b as u32) << (16 - 8 * i));
        for i in 0..4 { let _ = out.write_char(if i <= chunk.len() { ALPHABET[(bits >> (18 - 6 * i) & 63) as usize] as char } else { '=' }); }
        if index % 16 == 15 { let _ = writeln!(out); }
    }
    if length % 48 != 0 { let _ = writeln!(out); }
    let _ = writeln!(out, "-----END CERTIFICATE-----");
}
