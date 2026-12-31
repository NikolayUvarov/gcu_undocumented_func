#![no_std]
#![no_main]
// netcheck <check>...: tries network access with the flow grant its launcher got from the policy broker (issue 102)
// and prints one line per check: OK, or why not. Checks: tcp:A.B.C.D:PORT (connect), udp:A.B.C.D:PORT (send a
// datagram), ping:A.B.C.D, dns:NAME, hold:A.B.C.D:PORT:SECONDS (keep a connection and send once a second until it
// fails or the time is up), open:A.B.C.D:PORT (connect and keep the connection until the program ends), sockets (the
// stack's list of this grant's open sockets, socket.wit 2.4), cards (each card's kind and state, which one is preferred
// and which is the default, socket.wit 2.5, and which are out of use, 2.11), withdraw:MASK (asks to take cards out of
// use, which a grant may not, 2.11), card (the card client in SLOT_NET, which a launcher lends read-only for
// REQUEST_NET_COUNTERS: its info and counters read, a frame sent or received and a ring lent each refused, 000-NET-0015),
// sessions (ten parser sessions in a row, each with a helper of its own, with one endpoint left in the quota, 109-KRN-0133),
// echo:A.B.C.D:SIZE:HEX (an echo of SIZE data bytes of the pattern HEX, its reply's size and data checked, socket.wit 2.6),
// ask:HOST:PORT:SECONDS (asks for a TCP flow its grant does not name and waits that long for the user's answer, then
// connects if allowed, socket.wit 2.8), listen:PORT:SECONDS (listens on PORT for up to SECONDS, accepts one connection,
// reads a line and sends it back after `ECHO `, socket.wit 2.9), talk:A.B.C.D:PORT:TEXT (connects, sends TEXT and a
// newline, prints the first line back; loopback, socket.wit 2.14), proxy (where its grant's proxy listens, NONE outside the
// proxy-only mode, socket.wit 2.15), wifi (the station's client in SLOT_WIFI, which a
// launcher lends for REQUEST_WIFI: the reading client it mints taken and the lent one dropped, the status and the
// country read through it, join, leave, forget and set-country each refused, and both as before, 550-NET-0058).
// A console program; without a grant every network check reports NO GRANT.
// Its own secrets in keystore (REQUEST_SECRETS, 000-NET-0045): secret-put:NAME:FILE keeps the file's bytes as secret
// NAME, secret-get:NAME prints its length and SHA-256 (never the value), secret-delete:NAME, secrets lists the names;
// NO SECRETS CLIENT when the loader gave it none (a run by a path). On the same client (keystore.wit 1.6, 308-NET-0055):
// key-state prints whether keystore holds the device key; unlock and passphrase-set try the passphrase's calls with a
// fixed word of their own, never one from the command line, which a client without the passphrase's badge is refused.
// Its own keys there (keystore.wit 1.10, 261-NET-0143), KIND being ed25519 or x25519 and bytes given in hex:
// own-key-create:NAME:KIND, own-key-import:NAME:KIND:SECRET (a test's published key: a command line is no place for
// another), own-keys, own-key-delete:NAME, own-key-sign:NAME:DIGEST, own-key-agree:NAME:EPHEMERAL[:PARAMETERS], and
// own-key-spend:NAME:N, which asks for N signatures and says how many were made before the first refusal.
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_NET, SLOT_NETWORK, SLOT_SECRETS, SLOT_WIFI};
use mind::idl::{keystore, net, socket, wifi};
use mind::ipc::Endpoint;
use mind::http::Parser as _;
use mind::mem::Pages;
use mind::parse::Session;
use mind::util::FixedBuf;
use core::fmt::Write;

mind::request!(REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_SECRETS);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
// Where the station's reading client arrives: a fixed slot netcheck holds nothing in (21, the shell's broker client).
const READER: usize = 21;

fn ipv4(text: &str) -> Option<u32> {
    let mut address = [0u8; 4]; let mut parts = text.split('.');
    for byte in address.iter_mut() { *byte = parts.next()?.parse().ok()?; }
    parts.next().is_none().then_some(u32::from_be_bytes(address))
}

fn report(check: &str, result: mind::sys::Result<Result<(), socket::Error>>) {
    match result {
        Ok(Ok(())) => mind::println!("NETCHECK {} OK", check),
        Ok(Err(error)) => mind::println!("NETCHECK {} {:?}", check, error),
        Err(mind::sys::Error::Rights) | Err(mind::sys::Error::Invalid) => mind::println!("NETCHECK {} NO GRANT", check),
        Err(error) => mind::println!("NETCHECK {} {:?}", check, error),
    }
}

fn hold(address: u32, port: u16, seconds: u32) -> mind::sys::Result<Result<(), socket::Error>> {
    let handle = match socket::tcp_connect(STACK, address, port, 3000)? { Ok(handle) => handle, Err(error) => return Ok(Err(error)) };
    mind::println!("NETCHECK HOLDING {}", handle);
    let mut told = None;
    for _ in 0..seconds {
        // Whether a new connection would take another card (550-NET-0127), said when it changes.
        let moved = match mind::flow::moved(STACK)? { Ok(moved) => moved, Err(error) => return Ok(Err(error)) };
        if told != Some(moved) { mind::println!("NETCHECK HOLDING {}: {}", handle, if moved { "A NEW CONNECTION WOULD TAKE ANOTHER CARD" } else { "ON THE CARD A NEW CONNECTION WOULD TAKE" }); }
        told = Some(moved);
        if let Err(error) = socket::tcp_send(STACK, handle, b"x")? { return Ok(Err(error)); }
        mind::time::sleep(1000);
    }
    let _ = socket::close(STACK, handle);
    Ok(Ok(()))
}

// Opens TCP connections to `address`:`port` until refused (264-NET-0118), holds them for `seconds`, then closes them.
fn fill_tcp(address: u32, port: u16, seconds: u32) -> mind::sys::Result<Result<(), socket::Error>> {
    let mut handles = [0u32; 64];
    let mut count = 0usize;
    let refused = loop {
        if count == handles.len() { break socket::Error::Limit; }
        match socket::tcp_connect(STACK, address, port, 5000)? {
            Ok(handle) => { handles[count] = handle; count += 1; }
            Err(error) => break error,
        }
    };
    mind::println!("NETCHECK FILL-TCP OPENED {} REFUSED {:?}", count, refused);
    for _ in 0..seconds { mind::time::sleep(1000); }
    for &handle in &handles[..count] { let _ = socket::close(STACK, handle); }
    mind::println!("NETCHECK FILL-TCP CLOSED {}", count);
    Ok(if refused == socket::Error::Limit && count > 0 { Ok(()) } else { Err(refused) })
}

// One line per socket the stack lists for this grant (socket.wit 2.4).
fn sockets() -> mind::sys::Result<Result<(), socket::Error>> {
    let list = match socket::sockets(STACK, 0)? { Ok(list) => list, Err(error) => return Ok(Err(error)) };
    for s in list.as_slice() {
        let [a, b, c, d] = s.remote_address.to_be_bytes();
        mind::println!("NETCHECK SOCKET {} {:?} LOCAL {} REMOTE {}.{}.{}.{}:{} {:?} BADGE {} SENT {} RECEIVED {} CARD {}",
            s.id, s.protocol, s.local_port, a, b, c, d, s.remote_port, s.state, s.badge, s.sent, s.received, s.card);
    }
    mind::println!("NETCHECK {} SOCKETS", list.as_slice().len());
    Ok(Ok(()))
}

fn cards() -> mind::sys::Result<Result<(), socket::Error>> {
    let list = match socket::cards(STACK)? { Ok(list) => list, Err(error) => return Ok(Err(error)) };
    let off = match socket::withdrawn(STACK)? { Ok(off) => off, Err(error) => return Ok(Err(error)) };
    for c in list.as_slice() {
        let flag = |on: bool, word: &'static str| if on { word } else { "" };
        mind::println!("NETCHECK CARD {} {:?}{}{}{}{}{}{}", c.card, c.kind, flag(c.present, " PRESENT"), flag(c.up, " UP"), flag(c.configured, " CONFIGURED"),
                       flag(c.preferred, " PREFERRED"), flag(c.default, " DEFAULT"), flag(off & 1 << c.card != 0, " OFF"));
    }
    let present = list.as_slice().iter().filter(|c| c.present).fold(0u8, |m, c| m | 1 << c.card);
    if present != 0 && off & present == present { mind::println!("NETCHECK EVERY CARD OUT OF USE"); }
    Ok(Ok(()))
}

// An echo of `size` data bytes of the pattern `hex` (up to 16 bytes; none: the stack's own): the reply must carry as
// many bytes, and the same (000-NET-0040).
fn echo(address: u32, size: u16, hex: &str) -> mind::sys::Result<Result<(), socket::Error>> {
    let mut pattern = [0u8; 16];
    let mut count = 0;
    for pair in hex.as_bytes().chunks(2).take(16) {
        let Some(byte) = core::str::from_utf8(pair).ok().and_then(|text| u8::from_str_radix(text, 16).ok()) else { return Ok(Err(socket::Error::Invalid)) };
        pattern[count] = byte;
        count += 1;
    }
    Ok(match socket::ping_with(STACK, address, 2000, size, &pattern[..count])? {
        Ok(echo) => {
            mind::println!("NETCHECK echo: {} BYTES BACK IN {} US, {}", echo.size, echo.time_us, if echo.matched { "THE SAME DATA" } else { "OTHER DATA" });
            if echo.matched && echo.size == size { Ok(()) } else { Err(socket::Error::Invalid) }
        }
        Err(error) => Err(error),
    })
}

// Asks for `host`:`port` and waits up to `seconds` for the answer; allowed, it connects to the address the rule names
// (000-NET-0049).
fn ask(host: &str, port: u16, seconds: u32) -> mind::sys::Result<Result<(), socket::Error>> {
    let id = match socket::ask(STACK, host, port, "netcheck's check of a question at run time")? { Ok(id) => id, Err(error) => return Ok(Err(error)) };
    mind::println!("NETCHECK ASKED {} FOR {}:{}", id, host, port);
    let started = mind::time::uptime_ms();
    loop {
        let ruling = match socket::asked(STACK, id)? { Ok(ruling) => ruling, Err(error) => return Ok(Err(error)) };
        match ruling.state {
            socket::QuestionState::Allowed => {
                let [a, b, c, d] = ruling.address.to_be_bytes();
                mind::println!("NETCHECK ANSWER ALLOWED {}.{}.{}.{}", a, b, c, d);
                return Ok(socket::tcp_connect(STACK, ruling.address, port, 3000)?.map(|handle| { let _ = socket::close(STACK, handle); }));
            }
            socket::QuestionState::Refused => { mind::println!("NETCHECK ANSWER REFUSED"); return Ok(Err(socket::Error::Denied)); }
            socket::QuestionState::Pending if mind::time::uptime_ms() - started >= seconds as usize * 1000 => {
                mind::println!("NETCHECK ANSWER PENDING");
                return Ok(Err(socket::Error::Timeout));
            }
            socket::QuestionState::Pending => { mind::time::sleep(250); }
        }
    }
}

// Ten parser sessions in a row with one endpoint free, as the updater has: each has a helper of its own and parses a
// head, and its end frees the endpoint for the next (109-KRN-0133).
fn sessions() -> mind::sys::Result<Result<(), socket::Error>> {
    let mut held = [0usize; 16];
    let mut count = 0;
    while count < held.len() {
        match Endpoint::create() { Ok(endpoint) => { held[count] = endpoint.0; count += 1; } Err(_) => break }
    }
    if count == 0 { mind::println!("NETCHECK sessions: NO ENDPOINT IN THE QUOTA"); return Ok(Err(socket::Error::Invalid)); }
    count -= 1;
    let _ = mind::ipc::drop_cap(held[count]);
    // The kernel frees that endpoint on its next reap pass: the first session waits for it, at most 2 s; each one after
    // must get its parser at once after the last one's end.
    let started = mind::time::uptime_ms();
    let mut own = 0;
    for round in 1..=10 {
        let Some(mut session) = (loop {
            match Session::own(Endpoint::LOADER) {
                Ok(session) => break Some(session),
                Err(_) if round == 1 && mind::time::uptime_ms() - started < 2000 => { mind::time::sleep(10); }
                Err(why) => { mind::println!("NETCHECK sessions: SESSION {}: NO PARSER OF ITS OWN ({:?})", round, why); break None }
            }
        }) else { break };
        // A head as mind::http hands it over: without the blank line that ends it.
        match session.head(b"HTTP/1.1 200 OK\r\nContent-Length: 5") {
            Ok(head) if head.status == 200 && head.length == Some(5) => own += 1,
            other => { mind::println!("NETCHECK sessions: SESSION {}: {:?}", round, other.map(|h| h.status)); break }
        }
    }
    for endpoint in &held[..count] { let _ = mind::ipc::drop_cap(*endpoint); }
    mind::println!("NETCHECK sessions: {} OF 10 WITH A PARSER OF THEIR OWN, {} ENDPOINTS HELD", own, count);
    Ok(if own == 10 { Ok(()) } else { Err(socket::Error::Invalid) })
}

// The card client in SLOT_NET: what it may read, and what a read-only one is refused (000-NET-0015).
fn card() -> mind::sys::Result<Result<(), socket::Error>> {
    let nic = Endpoint(SLOT_NET);
    if mind::dev::cap_info(SLOT_NET).0 != CAP_KIND_ENDPOINT { mind::println!("NETCHECK card NO CARD CLIENT"); return Ok(Err(socket::Error::Invalid)); }
    match net::info(nic)? {
        Ok(info) => mind::println!("NETCHECK card INFO MAC {:012X} MTU {} LINK {}", info.mac, info.mtu, if info.link { "UP" } else { "DOWN" }),
        Err(error) => mind::println!("NETCHECK card INFO {:?}", error),
    }
    let counted = net::counters(nic)?;
    mind::println!("NETCHECK card COUNTERS SENT {} RECEIVED {} DROPPED {}", counted.sent, counted.received, counted.dropped);
    let shown = |what: &str, result: Result<(), net::Error>| match result { Ok(()) => mind::println!("NETCHECK card {} OK", what), Err(error) => mind::println!("NETCHECK card {} {:?}", what, error) };
    shown("SEND", net::send(nic, &[0xFF; 60])?);
    let mut frame = [0u8; 1514];
    shown("RECEIVE", net::receive(nic, &mut frame)?.map(drop));
    let pages = Pages::new(4096).ok_or(mind::sys::Error::NoMemory)?;
    let lent = pages.share()?;
    shown("ATTACH", net::attach(nic, lent)?.map(drop));
    let _ = mind::ipc::revoke(lent);
    let _ = mind::ipc::drop_cap(lent);
    Ok(Ok(()))
}

// The station's reading client (wifi.wit 1.3), taken from the one in SLOT_WIFI, which is dropped: it reads, every change
// is refused, and the station is as it was (550-NET-0058).
fn wifi_reader() -> mind::sys::Result<Result<(), socket::Error>> {
    if mind::dev::cap_info(SLOT_WIFI).0 != CAP_KIND_ENDPOINT { mind::println!("NETCHECK wifi NO STATION CLIENT"); return Ok(Err(socket::Error::Invalid)); }
    if let Err(error) = wifi::reader(Endpoint(SLOT_WIFI), READER)? { mind::println!("NETCHECK wifi READER {:?}", error); return Ok(Err(socket::Error::Invalid)); }
    let _ = mind::ipc::drop_cap(SLOT_WIFI);
    let station = Endpoint(READER);
    let (status, country) = (wifi::status(station)?, wifi::country(station)?);
    let ssid = status.ssid.as_slice();
    mind::println!("NETCHECK wifi READER: {:?} {} CHANNEL {}, COUNTRY {} {:?}", status.state, core::str::from_utf8(ssid).unwrap_or("?"), status.channel,
                   country.applied.as_str(), country.state);
    let shown = |what: &str, denied: Result<(), wifi::Error>| match denied {
        Err(wifi::Error::Denied) => { mind::println!("NETCHECK wifi {} DENIED", what); 1 }
        other => { mind::println!("NETCHECK wifi {} {:?}", what, other); 0 }
    };
    let denied = shown("JOIN", wifi::join(station, ssid, "", false)?) + shown("LEAVE", wifi::leave(station)?)
        + shown("FORGET", wifi::forget(station, ssid)?.map(drop)) + shown("SET-COUNTRY", wifi::set_country(station, "US")?.map(drop));
    let same = wifi::status(station)? == status && wifi::country(station)? == country;
    mind::println!("NETCHECK wifi {} OF 4 DENIED, THE STATION {}", denied, if same { "AS BEFORE" } else { "CHANGED" });
    let _ = mind::ipc::drop_cap(READER);
    Ok(if denied == 4 && same { Ok(()) } else { Err(socket::Error::Invalid) })
}

fn check(text: &str) -> mind::sys::Result<Result<(), socket::Error>> {
    let mut parts = text.split(':');
    let (kind, a, b, c) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let address = ipv4(a).unwrap_or(0);
    let port = b.parse::<u16>().unwrap_or(0);
    Ok(match kind {
        "tcp" => socket::tcp_connect(STACK, address, port, 3000)?.map(|handle| { let _ = socket::close(STACK, handle); }),
        "udp" => match socket::udp_open(STACK, 0)? {
            Ok(handle) => { let sent = socket::udp_send(STACK, handle, address, port, b"mind")?; let _ = socket::close(STACK, handle); sent }
            Err(error) => Err(error),
        },
        "udp-open" => socket::udp_open(STACK, a.parse().unwrap_or(0))?.map(|handle| { let _ = socket::close(STACK, handle); }),
        "ping" => socket::ping(STACK, address, 1000)?.map(drop),
        "dns" => socket::resolve(STACK, a, 0, 0, 3000)?.map(drop),
        "dns-at" => socket::resolve(STACK, a, ipv4(b).unwrap_or(0), c.parse().unwrap_or(0), 3000)?.map(drop),
        "resolve-tcp" => match socket::resolve(STACK, a, 0, 0, 3000)? {
            Ok(resolved) => socket::tcp_connect(STACK, resolved, port, 3000)?.map(|handle| { let _ = socket::close(STACK, handle); }),
            Err(error) => Err(error),
        },
        "hold" => return hold(address, port, c.parse().unwrap_or(10)),
        "fill-tcp" => return fill_tcp(address, port, c.parse().unwrap_or(10)),
        // A request's first line only, so the connection has moved bytes and a web server waits for the rest; left
        // open for a later `sockets`.
        "open" => socket::tcp_connect(STACK, address, port, 3000)?.map(|handle| { let _ = socket::tcp_send(STACK, handle, b"GET / HTTP/1.0\r\n"); }),
        "sockets" => return sockets(),
        "cards" => return cards(),
        // A grant asking to take cards out of use (socket.wit 2.11): refused, as only the policy and the operator may.
        "withdraw" => socket::withdraw(STACK, a.parse().unwrap_or(0))?,
        "card" => return card(),
        "wifi" => return wifi_reader(),
        "sessions" => return sessions(),
        "echo" => return echo(address, b.parse().unwrap_or(u16::MAX), c),
        "ask" => return ask(a, port, c.parse().unwrap_or(5)),
        "listen" => return listen(a.parse().unwrap_or(0), b.parse().unwrap_or(10)),
        "talk" => return talk(address, port, c),
        "proxy" => return proxy(),
        _ => Err(socket::Error::Invalid),
    })
}

// Where its grant's proxy listens (socket.wit 2.15, 104000-NET-0121): an address and port, or NONE.
fn proxy() -> mind::sys::Result<Result<(), socket::Error>> {
    Ok(socket::grant_proxy(STACK)?.map(|proxy| {
        let [a, b, c, d] = proxy.address.to_be_bytes();
        if proxy.port == 0 { mind::println!("NETCHECK PROXY NONE"); } else { mind::println!("NETCHECK PROXY {}.{}.{}.{}:{}", a, b, c, d, proxy.port); }
    }))
}

// Connects, sends `text` and a newline, and prints the first line it gets back (the loopback check, 104000-NET-0122).
fn talk(address: u32, port: u16, text: &str) -> mind::sys::Result<Result<(), socket::Error>> {
    let handle = match socket::tcp_connect(STACK, address, port, 3000)? { Ok(handle) => handle, Err(error) => return Ok(Err(error)) };
    let mut line = FixedBuf::<128>::new();
    let _ = write!(line, "{}\n", text);
    if let Err(error) = socket::tcp_send(STACK, handle, line.as_str().as_bytes())? { let _ = socket::close(STACK, handle); return Ok(Err(error)); }
    let mut got = FixedBuf::<256>::new();
    let start = mind::time::uptime_ms();
    let result = loop {
        let mut data = [0u8; 256];
        match socket::tcp_receive(STACK, handle, 256, &mut data)? {
            Ok(n) => {
                let _ = got.write_str(core::str::from_utf8(&data[..n]).unwrap_or("?"));
                if got.as_str().contains('\n') { break Ok(()); }
            }
            Err(socket::Error::Again) if mind::time::uptime_ms() - start < 5000 => { mind::time::sleep(20); }
            Err(error) => break Err(error),
        }
    };
    let _ = socket::close(STACK, handle);
    if result.is_ok() { mind::println!("NETCHECK REPLY {}", got.as_str().split('\n').next().unwrap_or("")); }
    Ok(result)
}

// Listens on `port` (socket.wit 2.9) for up to `seconds`, takes the first connection, reads its first line and sends it
// back after `ECHO `; the listening socket is closed after it.
fn listen(port: u16, seconds: u32) -> mind::sys::Result<Result<(), socket::Error>> {
    let listener = match socket::tcp_listen(STACK, port, 2)? { Ok(handle) => handle, Err(error) => return Ok(Err(error)) };
    mind::println!("NETCHECK LISTENING ON {}", port);
    let start = mind::time::uptime_ms();
    let accepted = loop {
        match socket::tcp_accept(STACK, listener)? {
            Ok(accepted) => break accepted,
            Err(socket::Error::Again) if mind::time::uptime_ms() - start < seconds as usize * 1000 => { mind::time::sleep(50); }
            Err(error) => { let _ = socket::close(STACK, listener); return Ok(Err(error)); }
        }
    };
    let [a, b, c, d] = accepted.address.to_be_bytes();
    mind::println!("NETCHECK ACCEPTED {}.{}.{}.{}:{}", a, b, c, d, accepted.port);
    let mut line = FixedBuf::<256>::new();
    let read = mind::time::uptime_ms();
    let result = loop {
        let mut data = [0u8; 256];
        match socket::tcp_receive(STACK, accepted.socket, 256, &mut data)? {
            Ok(n) => {
                let _ = line.write_str(core::str::from_utf8(&data[..n]).unwrap_or("?"));
                if line.as_str().contains('\n') { break Ok(()); }
            }
            Err(socket::Error::Again) if mind::time::uptime_ms() - read < 5000 => { mind::time::sleep(20); }
            Err(socket::Error::Closed) if !line.as_str().is_empty() => break Ok(()),
            Err(error) => break Err(error),
        }
    };
    let result = result.and_then(|()| {
        let text = line.as_str().split('\n').next().unwrap_or("");
        mind::println!("NETCHECK RECEIVED {}", text);
        let mut reply = FixedBuf::<264>::new();
        let _ = write!(reply, "ECHO {}\n", text);
        socket::tcp_send(STACK, accepted.socket, reply.as_str().as_bytes()).ok().unwrap_or(Err(socket::Error::Closed)).map(drop)
    });
    mind::time::sleep(200); // the echo leaves before the close
    let _ = socket::close(STACK, accepted.socket);
    let _ = socket::close(STACK, listener);
    Ok(result)
}

// The bytes of `text`, two hex digits each: their number, None for more than `out` holds or for other text.
fn bytes(text: &str, out: &mut [u8]) -> Option<usize> {
    if text.len() % 2 != 0 || text.len() / 2 > out.len() || !text.is_ascii() { return None; }
    for (byte, pair) in out.iter_mut().zip(text.as_bytes().chunks(2)) { *byte = u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok()?; }
    Some(text.len() / 2)
}

fn hex(bytes: &[u8]) -> FixedBuf<160> {
    let mut text = FixedBuf::new();
    let _ = text.write_str(" ");
    for byte in bytes { let _ = write!(text, "{:02x}", byte); }
    text
}

// One check of the program's own keys: true when `word` is one.
fn own_key(word: &str) -> bool {
    let (call, rest) = word.split_once(':').unwrap_or((word, ""));
    if !matches!(call, "own-key-create" | "own-key-import" | "own-keys" | "own-key-delete" | "own-key-sign" | "own-key-agree" | "own-key-spend") { return false; }
    if mind::dev::cap_info(SLOT_SECRETS).0 != CAP_KIND_ENDPOINT { mind::println!("NETCHECK {} NO SECRETS CLIENT", word); return true; }
    let (keys, mut parts) = (Endpoint(SLOT_SECRETS), rest.split(':'));
    let (name, second, third) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let shown = |result: mind::sys::Result<Result<FixedBuf<160>, keystore::Error>>| match result {
        Ok(Ok(text)) => mind::println!("NETCHECK {} OK{}", word, text.as_str()),
        Ok(Err(error)) => mind::println!("NETCHECK {} {:?}", word, error),
        Err(error) => mind::println!("NETCHECK {} {:?}", word, error),
    };
    let kind = match second { "ed25519" => Some(keystore::OwnKeyKind::Ed25519), "x25519" => Some(keystore::OwnKeyKind::X25519), _ => None };
    let (mut a, mut b) = ([0u8; 80], [0u8; 80]);
    match (call, kind) {
        ("own-key-create", Some(kind)) => shown(keystore::own_key_create(keys, name, kind).map(|r| r.map(|public| hex(public.as_slice())))),
        ("own-key-import", Some(kind)) => {
            let Some(n) = bytes(third, &mut a[..32]) else { mind::println!("NETCHECK {} NOT HEX", word); return true };
            shown(keystore::own_key_import(keys, name, kind, &a[..n]).map(|r| r.map(|public| hex(public.as_slice()))));
        }
        ("own-key-delete", _) => shown(keystore::own_key_delete(keys, name).map(|r| r.map(|gone| { let mut t = FixedBuf::new(); let _ = write!(t, " {}", gone); t }))),
        ("own-key-sign", _) => {
            let Some(n) = bytes(second, &mut a) else { mind::println!("NETCHECK {} NOT HEX", word); return true };
            let result = keystore::own_key_sign(keys, name, keystore::SignedData::OpenpgpDigest, &a[..n], &mut b);
            shown(result.map(|r| r.map(|n| hex(&b[..n]))));
        }
        ("own-key-agree", _) => {
            let (Some(n), Some(m)) = (bytes(second, &mut a[..32]), bytes(third, &mut b)) else { mind::println!("NETCHECK {} NOT HEX", word); return true };
            let form = if m == 0 { keystore::Agreement::OpenpgpX25519 } else { keystore::Agreement::OpenpgpEcdh };
            shown(keystore::own_key_agree(keys, name, form, &a[..n], &b[..m]).map(|r| r.map(|key| hex(key.as_slice()))));
        }
        ("own-key-spend", _) => {
            let mut made = 0u32;
            let refused = loop {
                if made >= second.parse().unwrap_or(0) { break None; }
                match keystore::own_key_sign(keys, name, keystore::SignedData::OpenpgpDigest, &[7; 32], &mut b) { Ok(Ok(_)) => made += 1, Ok(Err(error)) => break Some(error), Err(_) => break Some(keystore::Error::Denied) }
            };
            mind::println!("NETCHECK {} MADE {} THEN {:?}", word, made, refused);
        }
        ("own-keys", _) => match keystore::own_key_list(keys) {
            Ok(Ok(list)) => {
                for key in list.as_slice() { mind::println!("NETCHECK OWN KEY {} {:?}{}", key.name.as_str(), key.kind, hex(key.public.as_slice()).as_str()); }
                mind::println!("NETCHECK {} OK {}", word, list.len());
            }
            Ok(Err(error)) => mind::println!("NETCHECK {} {:?}", word, error),
            Err(error) => mind::println!("NETCHECK {} {:?}", word, error),
        },
        _ => mind::println!("NETCHECK {} NO KIND", word),
    }
    true
}

// One check of the program's own secrets: true when `word` is one.
fn secret(word: &str) -> bool {
    let (kind, rest) = word.split_once(':').unwrap_or((word, ""));
    if !matches!(kind, "secret-put" | "secret-get" | "secret-delete" | "secrets" | "key-state" | "unlock" | "passphrase-set") { return false; }
    let keys = mind::ipc::Endpoint(SLOT_SECRETS);
    if mind::dev::cap_info(SLOT_SECRETS).0 != CAP_KIND_ENDPOINT { mind::println!("NETCHECK {} NO SECRETS CLIENT", word); return true; }
    let shown = |result: mind::sys::Result<Result<FixedBuf<96>, keystore::Error>>| match result {
        Ok(Ok(text)) => mind::println!("NETCHECK {} OK{}", word, text.as_str()),
        Ok(Err(error)) => mind::println!("NETCHECK {} {:?}", word, error),
        Err(error) => mind::println!("NETCHECK {} {:?}", word, error),
    };
    match kind {
        "secret-put" => {
            let (name, path) = rest.split_once(':').unwrap_or((rest, ""));
            let (Ok(file), Some(mut value)) = (mind::fs::File::open(path), Pages::new(VALUE_MAX)) else { mind::println!("NETCHECK {} NO FILE", word); return true };
            let n = file.read_at(0, &mut value.as_mut_slice()[..VALUE_MAX]).unwrap_or(0);
            shown(keystore::secret_put(keys, name, &value.as_slice()[..n]).map(|r| r.map(|()| FixedBuf::new())));
            wipe(value.as_mut_slice());
        }
        "secret-get" => {
            let Some(mut value) = Pages::new(VALUE_MAX) else { mind::println!("NETCHECK {} NO MEMORY", word); return true };
            let got = keystore::secret_get(keys, rest, &mut value.as_mut_slice()[..VALUE_MAX]);
            shown(got.map(|r| r.map(|n| {
                let mut text = FixedBuf::new();
                let _ = write!(text, " {} BYTES SHA-256 ", n);
                for byte in mind::sha256::digest(&value.as_slice()[..n]) { let _ = write!(text, "{:02x}", byte); }
                text
            })));
            wipe(value.as_mut_slice());
        }
        "secret-delete" => shown(keystore::secret_delete(keys, rest).map(|r| r.map(|gone| { let mut t = FixedBuf::new(); let _ = write!(t, " {}", gone); t }))),
        "key-state" => shown(keystore::key_state(keys).map(|r| r.map(|state| { let mut t = FixedBuf::new(); let _ = write!(t, " {:?}", state); t }))),
        "unlock" => shown(keystore::unlock(keys, NOT_THE_PASSPHRASE).map(|r| r.map(|()| FixedBuf::new()))),
        "passphrase-set" => shown(keystore::passphrase_set(keys, "", NOT_THE_PASSPHRASE).map(|r| r.map(|()| FixedBuf::new()))),
        _ => shown(keystore::secret_list(keys).map(|r| r.map(|names| {
            let mut text = FixedBuf::new();
            for (i, name) in names.as_slice().iter().enumerate() { let _ = write!(text, "{}{}", if i == 0 { " " } else { "," }, name.as_str()); }
            if names.as_slice().is_empty() { let _ = write!(text, " (NONE)"); }
            text
        }))),
    }
    true
}

const VALUE_MAX: usize = 16384; // keystore.wit's longest secret
const NOT_THE_PASSPHRASE: &str = "netcheck-is-not-the-owner"; // the word unlock and passphrase-set try

fn wipe(bytes: &mut [u8]) { for byte in bytes.iter_mut() { unsafe { core::ptr::write_volatile(byte, 0) }; } }

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("netcheck — tries network access with the grant the policy broker gave it, one line per check.\nUsage: netcheck <check>...   tcp:A.B.C.D:PORT  udp:A.B.C.D:PORT  ping:A.B.C.D  dns:NAME  hold:A.B.C.D:PORT:SECONDS  open:A.B.C.D:PORT  sockets  cards  card  sessions  echo:A.B.C.D:SIZE:HEX  ask:HOST:PORT:SECONDS  listen:PORT:SECONDS  wifi\nIts own secrets in keystore: secret-put:NAME:FILE  secret-get:NAME (length and SHA-256 only)  secret-delete:NAME  secrets\nThe device key's state and the passphrase's calls, with a fixed word: key-state  unlock  passphrase-set");
    for word in mind::process::args_str().split_whitespace() { if !own_key(word) && !secret(word) { report(word, check(word)); } }
}
