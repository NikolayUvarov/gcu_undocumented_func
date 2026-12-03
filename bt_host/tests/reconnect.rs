//! The devices listed coming back after the start, and a pairing window (700-BLT-0015), against a model controller:
//! each command answered a step (10 ms) later, a page that ends after the page timeout given while its device sleeps,
//! an LE connection that never completes while its device sleeps, a keyboard that forgot its key and pairs again with
//! a passkey typed on it, and, in one case, a controller that makes one connection at a time. Evidence for the stack's
//! order and timing against this model only (MC-12.1); what the RTL8852B does is the bench's.
mod common;
use bt_host::buf::Addr;
use bt_host::devices::PairAsks;
use bt_host::hci;
use bt_host::l2cap;
use bt_host::stack::{Stack, LE_TURN_MS, WINDOW_MS};
use common::*;

const STEP: u64 = 10;
const START: u64 = 1_000;
const NEVER: u64 = u64::MAX;
/// The page timeouts the stack gives: 5.12 s, and 2.56 s in a pairing window.
const FULL_PAGE: u64 = 5_120;
const SHORT_PAGE: u64 = 2_560;

/// The Ryzen's list of 2026-12-02, in its order.
const RYZEN: &str = "28:FA:19:5C:A3:B7 audio\nC4:E7:E1:93:0C:C4 le-hid random\n7C:C3:A1:8B:45:E5 hid\n70:CD:60:FC:92:AF hid\n";
const JBL: Addr = Addr([0xB7, 0xA3, 0x5C, 0x19, 0xFA, 0x28]);
const MX: Addr = Addr([0xC4, 0x0C, 0x93, 0xE1, 0xE7, 0xC4]);
const KEYBOARD: Addr = Addr([0xE5, 0x45, 0x8B, 0xA1, 0xC3, 0x7C]);
const TRACKPAD: Addr = Addr([0xAF, 0x92, 0xFC, 0x60, 0xCD, 0x70]);

/// A device in the model: awake from `wakes` ms after the start until `sleeps` (NEVER: never or always), when a page
/// or an LE connection takes it `answer` ms after it began or after the device woke.
struct Dev { addr: Addr, wakes: u64, sleeps: u64, answer: u64 }

fn dev(addr: Addr, wakes: u64, answer: u64) -> Dev { Dev { addr, wakes, sleeps: NEVER, answer } }

/// A connection begun: when (ms after the start), the device, whether over LE, the page timeout it had.
struct Try { at: u64, addr: Addr, le: bool, timeout: u64 }

/// A connection the model made: when, the device, whether an LE connection was being made then.
struct Link { at: u64, addr: Addr, le_pending: bool }

struct Radio {
    stack: Stack, now: u64, devs: Vec<Dev>, one_at_a_time: bool,
    /// Events for the next step: the answers to this step's commands, and what they set off; events due later.
    answers: Vec<(u8, Vec<u8>)>, later: Vec<(u64, u8, Vec<u8>)>,
    /// The controller's page (the device, since when, its timeout), its page timeout, its LE initiator.
    page: Option<(Addr, u64, u64)>, page_ms: u64, le: Option<(Addr, u64)>,
    handle: u16, handles: Vec<(u16, Addr)>,
    /// Devices that forgot their key and have the passkey typed this long after it is shown.
    forgot: Vec<Addr>, typing: u64,
    /// What happened, in ms after the start.
    tries: Vec<Try>, refused: u32, links: Vec<Link>, scans: Vec<u64>, both: u32, passkey_shown: Vec<u64>, disconnects: u32,
    log: Vec<(u64, String)>,
}

impl Radio {
    fn new(list: &str, devs: Vec<Dev>, listen: bool, one_at_a_time: bool) -> Self { Self::with_keys(list, "", devs, listen, one_at_a_time) }

    fn with_keys(list: &str, keys: &str, devs: Vec<Dev>, listen: bool, one_at_a_time: bool) -> Self {
        let mut stack = Stack::new();
        stack.devices.load(list, |n, l| panic!("line {} not understood: {}", n, l));
        stack.devices.load_keys(keys);
        stack.scan.on = listen;
        stack.start(START);
        let mut r = Radio { stack, now: START, devs, one_at_a_time, answers: Vec::new(), later: Vec::new(), page: None, page_ms: FULL_PAGE, le: None, handle: 0x40,
                            handles: Vec::new(), forgot: Vec::new(), typing: 0, tries: Vec::new(), refused: 0, links: Vec::new(), scans: Vec::new(), both: 0,
                            passkey_shown: Vec::new(), disconnects: 0, log: Vec::new() };
        r.commands();
        r
    }

    fn since(&self) -> u64 { self.now - START }
    fn device(&self, a: Addr) -> &Dev { self.devs.iter().find(|d| d.addr == a).expect("a device of the model") }
    /// Whether the device, tried since `since`, is taken now.
    fn taken(&self, a: Addr, since: u64) -> bool {
        let d = self.device(a);
        let (wakes, sleeps) = (START.saturating_add(d.wakes), START.saturating_add(d.sleeps));
        d.wakes != NEVER && self.now >= since.max(wakes) + d.answer && since.max(wakes) + d.answer < sleeps
    }
    fn addr_of(&self, h: u16) -> Addr { self.handles.iter().find(|x| x.0 == h).expect("a link of the model").1 }
    fn handle_of(&self, a: Addr) -> u16 { self.handles.iter().rev().find(|x| x.1 == a).expect("a link of the model").0 }

    fn status(&mut self, status: u8, op: u16) { self.answers.push((hci::EV_COMMAND_STATUS, vec![status, 1, op as u8, (op >> 8) as u8])); }
    fn complete(&mut self, op: u16, ret: &[u8]) {
        let mut ev = vec![1, op as u8, (op >> 8) as u8];
        ev.extend_from_slice(ret);
        self.answers.push((hci::EV_COMMAND_COMPLETE, ev));
    }
    fn event(&mut self, code: u8, p: Vec<u8>) { self.answers.push((code, p)); }
    fn connection(&mut self, status: u8, a: Addr) {
        let h = self.handle;
        let mut p = vec![status, h as u8, (h >> 8) as u8];
        p.extend_from_slice(&a.0);
        p.extend_from_slice(&[1, 0]);
        self.answers.push((hci::EV_CONNECTION_COMPLETE, p));
        if status == 0 { self.made(a); }
    }
    fn le_connection(&mut self, status: u8, a: Addr) {
        let h = self.handle;
        let mut p = vec![hci::LE_CONNECTION_COMPLETE, status, h as u8, (h >> 8) as u8, 0, 1];
        p.extend_from_slice(&a.0);
        p.extend_from_slice(&[0x18, 0, 0, 0, 0xF4, 0x01, 0]);
        self.answers.push((hci::EV_LE_META, p));
        if status == 0 { self.made(a); }
    }
    fn made(&mut self, a: Addr) {
        let le_pending = self.le.is_some();
        self.links.push(Link { at: self.since(), addr: a, le_pending });
        self.handles.push((self.handle, a));
        self.handle += 1;
    }

    /// The stack's commands, answered in the next step as a controller would.
    fn commands(&mut self) {
        let mut out = [0u8; 300];
        while let Some(n) = self.stack.ctl.next_command(&mut out) {
            let (op, p) = (u16::from_le_bytes([out[0], out[1]]), out[3..n].to_vec());
            match op {
                hci::CREATE_CONNECTION => {
                    let a = Addr(p[..6].try_into().unwrap());
                    if self.page.is_some() || self.one_at_a_time && self.le.is_some() { self.refused += 1; self.status(0x0C, op); continue; }
                    self.page = Some((a, self.now, self.page_ms));
                    self.tries.push(Try { at: self.since(), addr: a, le: false, timeout: self.page_ms });
                    self.status(0, op);
                }
                hci::WRITE_PAGE_TIMEOUT => { self.page_ms = u16::from_le_bytes([p[0], p[1]]) as u64 * 5 / 8; self.complete(op, &[0]); }
                hci::LE_CREATE_CONNECTION => {
                    let a = Addr(p[6..12].try_into().unwrap());
                    if self.le.is_some() || self.one_at_a_time && self.page.is_some() { self.refused += 1; self.status(0x0C, op); continue; }
                    self.le = Some((a, self.now));
                    self.tries.push(Try { at: self.since(), addr: a, le: true, timeout: 0 });
                    self.status(0, op);
                }
                hci::LE_CREATE_CONNECTION_CANCEL => match self.le.take() {
                    // The cancelled connection's end comes a few steps after the command's answer.
                    Some(_) => {
                        self.complete(op, &[0]);
                        self.le_connection(0x02, Addr([0; 6]));
                        let end = self.answers.pop().unwrap();
                        self.later.push((self.now + 3 * STEP, end.0, end.1));
                    }
                    None => self.complete(op, &[0x0C]),
                },
                hci::CREATE_CONNECTION_CANCEL => match self.page.take() {
                    Some((a, _, _)) => { let mut r = vec![0]; r.extend_from_slice(&a.0); self.complete(op, &r); self.connection(0x02, a); }
                    None => self.complete(op, &[0x02]),
                },
                hci::LE_SET_SCAN_ENABLE => { if p[0] == 1 { self.scans.push(self.since()); } self.complete(op, &[0]); }
                hci::READ_BUFFER_SIZE => self.complete(op, &[0, 0xFD, 0x03, 64, 8, 0, 0, 0]),
                hci::READ_LOCAL_FEATURES => self.complete(op, &[0, 0xFF, 0xFF, 0xFF, 0xFE, 0xDB, 0xFF, 0x7B, 0x87]),
                hci::LE_READ_BUFFER_SIZE => self.complete(op, &[0, 251, 0, 4]),
                // A keyboard that forgot us: its key refused, then Secure Simple Pairing with a passkey typed on it.
                hci::AUTHENTICATION_REQUESTED => {
                    self.status(0, op);
                    let a = self.addr_of(u16::from_le_bytes([p[0], p[1]]));
                    if self.forgot.contains(&a) { self.event(hci::EV_LINK_KEY_REQUEST, a.0.to_vec()); }
                }
                hci::LINK_KEY_REPLY => {
                    let a = Addr(p[..6].try_into().unwrap());
                    self.complete(op, &[0]);
                    let h = self.handle_of(a);
                    self.event(hci::EV_AUTHENTICATION_COMPLETE, vec![0x06, h as u8, (h >> 8) as u8]);
                }
                hci::LINK_KEY_NEGATIVE_REPLY => { let a = Addr(p[..6].try_into().unwrap()); self.complete(op, &[0]); self.event(hci::EV_IO_CAPABILITY_REQUEST, a.0.to_vec()); }
                hci::IO_CAPABILITY_REPLY => {
                    let a = Addr(p[..6].try_into().unwrap());
                    self.complete(op, &[0]);
                    // KeyboardOnly, MITM: we show the passkey, it is typed on the keyboard.
                    self.event(hci::EV_IO_CAPABILITY_RESPONSE, [&a.0[..], &[2, 0, 5]].concat());
                    self.event(hci::EV_USER_PASSKEY_NOTIFICATION, [&a.0[..], &123_456u32.to_le_bytes()].concat());
                    self.passkey_shown.push(self.since() + STEP);
                    let (at, h) = (self.now + self.typing, self.handle_of(a));
                    self.later.push((at, hci::EV_SIMPLE_PAIRING_COMPLETE, [&[0][..], &a.0[..]].concat()));
                    self.later.push((at, hci::EV_LINK_KEY_NOTIFICATION, [&a.0[..], &[0x5A; 16], &[5]].concat()));
                    self.later.push((at, hci::EV_AUTHENTICATION_COMPLETE, vec![0, h as u8, (h >> 8) as u8]));
                }
                hci::SET_CONNECTION_ENCRYPTION => { self.status(0, op); self.event(hci::EV_ENCRYPTION_CHANGE, vec![0, p[0], p[1], 1]); }
                hci::DISCONNECT => { self.disconnects += 1; self.status(0, op); }
                hci::INQUIRY | hci::LE_CONNECTION_UPDATE | hci::LE_START_ENCRYPTION => self.status(0, op),
                _ => self.complete(op, &[0]),
            }
        }
        // ACL packets (a pairing's, a channel's) taken and acknowledged at once.
        while self.stack.ctl.next_acl(&mut out).is_some() {
            let h = u16::from_le_bytes([out[0], out[1]]) & 0x0FFF;
            self.answers.push((hci::EV_NUMBER_OF_COMPLETED_PACKETS, vec![1, h as u8, (h >> 8) as u8, 1, 0]));
        }
        self.drain();
    }

    fn drain(&mut self) {
        let mut line = [0u8; bt_host::buf::LINE];
        let at = self.since();
        while let Some(l) = self.stack.ctl.log.take(&mut line) { self.log.push((at, l.to_string())); }
    }

    /// One step: last step's answers in, the devices' doings, the stack's time, its commands out.
    fn step(&mut self) {
        self.now += STEP;
        for (code, p) in std::mem::take(&mut self.answers) { self.stack.event(code, &p); }
        let now = self.now;
        let due: Vec<(u64, u8, Vec<u8>)> = self.later.iter().filter(|e| e.0 <= now).cloned().collect();
        self.later.retain(|e| e.0 > now);
        for (_, code, p) in due { self.stack.event(code, &p); }
        if let Some((a, since, timeout)) = self.page {
            if self.taken(a, since) && self.now < since + timeout { self.page = None; self.connection(0, a); }
            else if self.now >= since + timeout { self.page = None; self.connection(0x04, a); }
        }
        if let Some((a, since)) = self.le {
            if self.taken(a, since) { self.le = None; self.le_connection(0, a); }
        }
        if self.page.is_some() && self.le.is_some() { self.both += 1; }
        self.stack.tick(self.now);
        self.commands();
    }

    fn run(&mut self, ms: u64) { for _ in 0..ms / STEP { self.step(); } }
    fn run_to(&mut self, since: u64) { while self.since() < since { self.step(); } }

    fn came(&self, a: Addr) -> Option<&Link> { self.links.iter().find(|l| l.addr == a) }
    fn tried(&self, a: Addr) -> Vec<u64> { self.tries.iter().filter(|t| t.addr == a).map(|t| t.at).collect() }
    fn said(&self, needle: &str) -> Vec<&(u64, String)> { self.log.iter().filter(|l| l.1.contains(needle)).collect() }
}

/// Milliseconds as the stack says them: seconds and a tenth.
fn secs(ms: u64) -> String { format!("{}.{}", ms / 1000, ms % 1000 / 100) }

/// The line that says when a device came: once, with its first try and the tries failed before.
fn came_line(r: &Radio, a: Addr, kind: &str) -> String {
    let lines = r.said(&format!("{} ({}): CAME", a, kind));
    assert_eq!(lines.len(), 1, "{} said once: {:?}", a, lines);
    lines[0].1.clone()
}

// The Ryzen's start on 2026-12-02: the mouse and the keyboard asleep, the trackpad and the speaker awake. The trackpad
// is paged and connected within seconds while the mouse's LE connection is pending, the classic HID devices before the
// speaker; the keyboard, in its pairing window, is caught within seconds of waking; each device's first try and
// return are said.
#[test]
fn the_ryzens_list_comes_back_in_seconds_while_the_mouse_sleeps() {
    let devs = vec![dev(JBL, 0, 1_500), dev(MX, 100_000, 300), dev(KEYBOARD, 90_000, 1_000), dev(TRACKPAD, 0, 2_000)];
    let mut r = Radio::new(RYZEN, devs, false, false);
    r.run(180_000);
    // The trackpad: in under 10 s, the mouse's LE connection pending meanwhile.
    let tp = r.came(TRACKPAD).expect("the trackpad came");
    assert!(tp.at <= 10_000 && tp.le_pending, "the trackpad came at {} ms (LE pending: {})", tp.at, tp.le_pending);
    assert!(r.tried(MX)[0] < 1_000 && r.both > 0, "the mouse's first try at {:?}", r.tried(MX));
    // The classic pages at the start: the keyboard and the trackpad, then the speaker.
    let pages: Vec<Addr> = r.tries.iter().filter(|t| !t.le).map(|t| t.addr).take(3).collect();
    assert_eq!(pages, vec![KEYBOARD, TRACKPAD, JBL]);
    assert!(r.came(JBL).is_some_and(|l| l.at <= 12_000));
    // The mouse is caught within its 2 s pause and the step after it woke; the keyboard by its window's next page.
    assert!(r.came(MX).is_some_and(|l| (100_000..=102_500).contains(&l.at)), "the mouse came at {:?}", r.came(MX).map(|l| l.at));
    let kb = r.came(KEYBOARD).expect("the keyboard came after it woke").at;
    assert!((90_000..=90_000 + SHORT_PAGE + 500 + 1_000 + 100).contains(&kb), "the keyboard came at {} ms", kb);
    println!("came: trackpad {} ms, speaker {} ms, mouse {} ms, keyboard {} ms", tp.at, r.came(JBL).unwrap().at, r.came(MX).unwrap().at, kb);
    for l in r.log.iter().filter(|l| l.1.contains("CAME") || l.1.contains("FIRST TRY") || l.1.contains("WINDOW")) { println!("{:>7} {}", l.0, l.1); }
    // Once a device: when it came, its first try and the tries failed before; the first try's line says when.
    let tries = |a: Addr| r.tried(a).iter().filter(|&&t| t < r.came(a).unwrap().at).count();
    for (a, kind) in [(TRACKPAD, "HID"), (JBL, "AUDIO"), (KEYBOARD, "HID"), (MX, "LE HID")] {
        let (first, came) = (r.tried(a)[0], r.came(a).unwrap().at);
        assert_eq!(came_line(&r, a, kind), format!("{} ({}): CAME {} S AFTER THE START; FIRST TRIED AT {} S, {} TRIES FAILED BEFORE", a, kind, secs(came), secs(first), tries(a) - 1));
        assert_eq!(r.said(&format!("{}: ", a)).iter().filter(|l| l.1.contains("THE FIRST TRY")).count(), 1);
        assert!(r.said(&format!("THE FIRST TRY, {} S AFTER THE START", secs(first))).iter().any(|l| l.1.starts_with(&a.to_string())), "{}'s first try", a);
    }
}

// Listening asked: the devices listed are tried before the round, and the round runs once none is due or being
// connected, never beside a page or an LE connection. The model answers each command a step later, so the setup's last
// commands still wait when the stack is first ready.
#[test]
fn the_listening_round_waits_for_the_devices_listed() {
    let devs = vec![dev(KEYBOARD, NEVER, 0), dev(MX, NEVER, 0)];
    let mut r = Radio::new("7C:C3:A1:8B:45:E5 hid\nC4:E7:E1:93:0C:C4 le-hid random\n", devs, true, false);
    let mut overlap = 0;
    for _ in 0..(WINDOW_MS + 120_000) / STEP {
        r.step();
        if r.stack.scan.active() && (r.page.is_some() || r.le.is_some()) { overlap += 1; }
    }
    let (kb, mx) = (r.tried(KEYBOARD), r.tried(MX));
    assert!(kb[0] < 500 && mx[0] < 500, "the first tries: {:?} {:?}", &kb[..2], &mx[..2]);
    let first_round = *r.scans.first().expect("a round ran");
    assert!(first_round > kb[0].max(mx[0]), "the round at {} ms before the tries at {:?} {:?}", first_round, &kb[..2], &mx[..2]);
    assert_eq!(overlap, 0, "steps with a round beside a connection being made");
    println!("first tries: keyboard {:?}, mouse {:?}; rounds at {:?}", &kb[..2], &mx[..2], r.scans);
}

// A controller that refuses a connection while another is made (Command Disallowed): the stack makes one at a time
// from then on, says so once, takes no turn from the refused device, and cuts an LE wait to its turn while another
// device waits, so the trackpad and the speaker still come within seconds.
#[test]
fn a_controller_that_makes_one_connection_at_a_time() {
    let devs = vec![dev(JBL, 0, 1_500), dev(MX, 100_000, 300), dev(KEYBOARD, 90_000, 1_000), dev(TRACKPAD, 0, 2_000)];
    let mut r = Radio::new(RYZEN, devs, false, true);
    r.run(180_000);
    assert_eq!(r.refused, 1, "refused once, then one at a time");
    assert_eq!(r.said("ONE CONNECTION AT A TIME").len(), 1);
    assert!(r.stack.one_at_a_time && r.both == 0);
    let tp = r.came(TRACKPAD).expect("the trackpad came").at;
    let jbl = r.came(JBL).expect("the speaker came").at;
    assert!(tp <= 10_000 && jbl <= 20_000, "the trackpad at {} ms, the speaker at {} ms", tp, jbl);
    println!("one at a time: trackpad {} ms, speaker {} ms, mouse {:?}, its tries {:?}", tp, jbl, r.came(MX).map(|l| l.at), r.tried(MX));
    // The mouse's refused try was no failure: its line counts the LE tries the controller took, all but the last.
    let mx = r.came(MX).expect("the mouse came").at;
    let line = came_line(&r, MX, "LE HID");
    let taken = r.tried(MX).iter().filter(|&&t| t < mx).count();
    assert!(line.ends_with(&format!(", {} TRIES FAILED BEFORE", taken - 1)), "{} after {:?}", line, r.tried(MX));
}

// Two LE devices, the first asleep: its wait is cut to LE_TURN_MS while the other waits, so the other comes within
// seconds; alone again, the asleep one's waits are whole (30 s).
#[test]
fn an_asleep_le_device_takes_only_its_turn_from_another() {
    const LE_KEYBOARD: Addr = Addr([0x01, 0x02, 0x03, 0x04, 0x05, 0xC6]);
    let devs = vec![dev(MX, NEVER, 0), dev(LE_KEYBOARD, 0, 500)];
    let mut r = Radio::new("C4:E7:E1:93:0C:C4 le-hid random\nC6:05:04:03:02:01 le-hid random\n", devs, false, false);
    r.run(120_000);
    let kb = r.came(LE_KEYBOARD).expect("the LE keyboard came").at;
    assert!(kb <= LE_TURN_MS + 2_000, "the LE keyboard came at {} ms", kb);
    println!("the LE keyboard came at {} ms; the mouse's tries {:?}", kb, r.tried(MX));
    // The cancelled wait's end, which comes after the cancel's answer, is not taken for the keyboard's try.
    assert_eq!(r.refused, 0);
    assert!(came_line(&r, LE_KEYBOARD, "LE HID").ends_with(", 0 TRIES FAILED BEFORE"), "{:?}", r.said("C6:05:04:03:02:01"));
    // After it: the mouse's tries 30 s and its 2 s pause apart.
    let mx: Vec<u64> = r.tried(MX).into_iter().filter(|&t| t > kb).collect();
    assert!(mx.len() >= 3, "{:?}", mx);
    for w in mx.windows(2) { assert!((32_000..=32_100).contains(&(w[1] - w[0])), "the mouse's tries: {:?}", mx); }
}

// The start's pairing window: an asleep keyboard is paged every few seconds for five minutes, after its first page with
// the short page timeout, so that a 15 s pairing mode is met by three pages or more; a speaker beside it keeps its
// back-off and its full pages. After the window the keyboard's back-off, 60 s after a failure, comes back.
#[test]
fn the_pairing_window_and_the_back_off_after_it() {
    let devs = vec![dev(JBL, NEVER, 0), dev(KEYBOARD, NEVER, 0)];
    let mut r = Radio::new("28:FA:19:5C:A3:B7 audio\n7C:C3:A1:8B:45:E5 hid\n", devs, false, false);
    r.run(WINDOW_MS + 240_000);
    assert_eq!(r.said("PAIRING WINDOW OF 300 S: 1 CLASSIC HID DEVICES, WHILE NOT CONNECTED, PAGED AGAIN 500 MS AFTER A PAGE FAILS, EACH PAGE AFTER THE FIRST GIVEN 2560 MS").len(), 1);
    let kb: Vec<&Try> = r.tries.iter().filter(|t| t.addr == KEYBOARD).collect();
    // The first page whole, the window's pages short; the speaker's always whole.
    assert_eq!(kb[0].timeout, FULL_PAGE);
    assert!(kb.iter().skip(1).filter(|t| t.at < WINDOW_MS).all(|t| t.timeout == SHORT_PAGE));
    assert!(r.tries.iter().filter(|t| t.addr == JBL).all(|t| t.timeout == FULL_PAGE));
    // Any 15 s of the window, a keyboard's pairing mode, holds two of its pages or more, one of them whole.
    for from in (0..WINDOW_MS - 15_000).step_by(100) {
        let n = kb.iter().filter(|t| (from..from + 15_000).contains(&t.at)).count();
        let whole = kb.iter().filter(|t| (from..=from + 15_000 - t.timeout).contains(&t.at)).count();
        assert!(n >= 2 && whole >= 1, "{} pages ({} whole) from {} ms: {:?}", n, whole, from, kb.iter().map(|t| t.at).take(20).collect::<Vec<_>>());
    }
    // After it, its back-off: 60 s after each failed page, said once.
    let after: Vec<u64> = kb.iter().filter(|t| t.at > WINDOW_MS + SHORT_PAGE + 1_000).map(|t| t.at).collect();
    assert!(after.len() >= 3, "{:?}", after);
    for w in after.windows(2) { assert!((60_000 + FULL_PAGE..=60_000 + FULL_PAGE + 100).contains(&(w[1] - w[0])), "after the window: {:?}", after); }
    assert_eq!(r.said("7C:C3:A1:8B:45:E5: ITS PAIRING WINDOW IS OVER, NOT CONNECTED").len(), 1);
    // The speaker's back-off from the start: 15, 30, then 60 s after its failed pages, a keyboard's page in between at most.
    let jbl = r.tried(JBL);
    for (w, wait) in jbl.windows(2).zip([15_000, 30_000, 60_000, 60_000]) {
        let gap = w[1] - w[0];
        assert!((wait + FULL_PAGE..=wait + FULL_PAGE + SHORT_PAGE + 200).contains(&gap), "the speaker's pages: {:?}", jbl);
    }
    println!("the keyboard's pages: {} in the window, then {:?}; the speaker's {:?}", kb.len() - after.len(), after, jbl);
}

// The owner's ask: the keyboard forgot the Ryzen and is put into pairing mode for 15 s, long after the start's window.
// Asked through `data/inbox/bt-pair.txt`, it is paged every few seconds, caught in those 15 s, its old key refused,
// paired again with a passkey typed on it: the passkey is said the moment it is shown, and the link waits the minute
// the typing takes.
#[test]
fn the_owner_asks_and_a_keyboard_that_forgot_us_pairs_again() {
    const ASK: u64 = 400_000;
    const PAIRING_MODE: u64 = 440_000;
    let mut kb = dev(KEYBOARD, PAIRING_MODE, 800);
    kb.sleeps = PAIRING_MODE + 15_000;
    let mut r = Radio::with_keys("7C:C3:A1:8B:45:E5 hid\n", "7C:C3:A1:8B:45:E5 000102030405060708090A0B0C0D0E0F 05\n", vec![kb], false, false);
    (r.forgot, r.typing) = (vec![KEYBOARD], 60_000);
    r.run_to(ASK);
    assert!(r.came(KEYBOARD).is_none());
    // Without the ask its back-off would page it next at this time and 65 s later, both missing its pairing mode.
    let next = r.stack.devices.get(KEYBOARD).unwrap().next_try - START;
    assert!(next + FULL_PAGE < PAIRING_MODE && next + FULL_PAGE + 60_000 > PAIRING_MODE + 15_000, "its next page at {} ms", next);
    let mut asks = PairAsks::new();
    let now = r.now;
    let stack = &mut r.stack;
    assert!(asks.read(Some(("7C:C3:A1:8B:45:E5 # the keyboard, 15:00\n", 7)), |a| stack.pairing_window(a, now), |_, l| panic!("{}", l)));
    r.drain();
    assert_eq!(r.said("7C:C3:A1:8B:45:E5: PAIRING WINDOW OF 300 S, AS ASKED: PUT IT INTO PAIRING MODE NOW").len(), 1);
    r.run_to(PAIRING_MODE + 15_000 + 90_000);
    let came = r.came(KEYBOARD).expect("caught in its pairing mode").at;
    assert!((PAIRING_MODE..PAIRING_MODE + 15_000).contains(&came), "came at {} ms", came);
    // Its key refused: forgotten, paired again; the passkey said in the step it was shown; no disconnection meanwhile.
    assert_eq!(r.said("ITS KEY REFUSED (STATUS 06): FORGOTTEN, PAIRING AGAIN; A PAIRING WINDOW OF 300 S IF IT GOES").len(), 1);
    // That window runs from the refusal, past the one asked for.
    assert!(r.stack.devices.get(KEYBOARD).unwrap().window_until >= START + came + WINDOW_MS);
    let shown = r.passkey_shown[0];
    let typed = r.said("7C:C3:A1:8B:45:E5: TYPE 123456 ON IT, THEN ENTER");
    assert_eq!((typed.len(), typed[0].0), (1, shown));
    assert_eq!(r.disconnects, 0);
    let encrypted = r.said("7C:C3:A1:8B:45:E5: ENCRYPTED");
    assert!(encrypted.len() == 1 && encrypted[0].0 >= shown + 60_000, "{:?}", encrypted);
    assert!(r.said("LINK KEY OF TYPE 5 KEPT").len() == 1);
    println!("asked at {} ms, caught at {} ms in its pairing mode from {} ms, passkey shown at {} ms, encrypted at {} ms", ASK, came, PAIRING_MODE, shown, encrypted[0].0);
}

// The owner's asks as bt_hci reads them every few seconds: a file that appears, or whose text or time changes, is a
// new ask; the same file read again is not; one that goes and comes back is.
#[test]
fn the_owners_asks_are_read_once_each() {
    let mut asks = PairAsks::new();
    let mut got = Vec::new();
    let mut bad = Vec::new();
    let text = "# pair these\n7C:C3:A1:8B:45:E5\n70:CD:60:FC:92:AF  # the trackpad\nnot an address\n";
    assert!(!asks.read(None, |a| got.push(a), |n, l| bad.push((n, l.to_string()))));
    assert!(asks.read(Some((text, 100)), |a| got.push(a), |n, l| bad.push((n, l.to_string()))));
    assert_eq!((got.clone(), bad.clone()), (vec![KEYBOARD, TRACKPAD], vec![(4, "not an address".to_string())]));
    got.clear();
    assert!(!asks.read(Some((text, 100)), |a| got.push(a), |_, _| {}));
    assert!(asks.read(Some((text, 102)), |a| got.push(a), |_, _| {}));
    assert!(asks.read(Some(("7C:C3:A1:8B:45:E5 # again\n", 102)), |a| got.push(a), |_, _| {}));
    assert!(!asks.read(None, |a| got.push(a), |_, _| {}));
    assert!(asks.read(Some(("7C:C3:A1:8B:45:E5 # again\n", 102)), |a| got.push(a), |_, _| {}));
    assert_eq!(got, vec![KEYBOARD, TRACKPAD, KEYBOARD, KEYBOARD]);
    // A device not listed, or an LE one, gets no window, and says why.
    let mut s = Sim::new("7C:C3:A1:8B:45:E5 hid\nC4:E7:E1:93:0C:C4 le-hid random\n");
    s.stack.pairing_window(TRACKPAD, 5_000);
    s.stack.pairing_window(MX, 5_000);
    assert!(s.logged("70:CD:60:FC:92:AF: NOT A DEVICE LISTED: NO PAIRING WINDOW") && s.logged("C4:E7:E1:93:0C:C4: AN LE DEVICE, LOOKED FOR EVERY 2 S: NO PAIRING WINDOW NEEDED"));
}

// A HID device that connects to us and asks for its channel before the link is secure: the channel waits for the
// pairing however long the passkey's typing takes (here 70 s), and is admitted once the link is encrypted.
#[test]
fn a_channel_held_for_security_waits_for_a_slow_passkey() {
    let mut s = Sim::new("11:22:33:44:55:66 hid\n");
    let mut req = PEER.0.to_vec();
    req.extend_from_slice(&[0x40, 0x25, 0x00, 1]);
    s.event(hci::EV_CONNECTION_REQUEST, &req);
    s.connected(0x0E);
    s.send(0x0E, l2cap::SIGNALLING, &sig(l2cap::CONNECTION_REQUEST, 1, &[0x11, 0, 0x50, 0]), 64);
    assert_eq!(ops(&s.run()), vec![hci::AUTHENTICATION_REQUESTED]);
    s.frames();
    // The pairing: the passkey shown, typed 70 s later.
    let a = PEER.0;
    s.event(hci::EV_LINK_KEY_REQUEST, &a);
    s.event(hci::EV_IO_CAPABILITY_REQUEST, &a);
    s.event(hci::EV_USER_PASSKEY_NOTIFICATION, &[a[0], a[1], a[2], a[3], a[4], a[5], 0x40, 0xE2, 0x01, 0]);
    assert!(s.logged("TYPE 123456 ON IT, THEN ENTER"));
    for _ in 0..70 { s.tick(1_000); }
    assert!(!s.logged("NO ANSWER IN"), "{:?}", s.log);
    let mut key = a.to_vec();
    key.extend((0..16u8).map(|i| 0xA0 + i));
    key.push(5);
    s.event(hci::EV_SIMPLE_PAIRING_COMPLETE, &[0, a[0], a[1], a[2], a[3], a[4], a[5]]);
    s.event(hci::EV_LINK_KEY_NOTIFICATION, &key);
    s.event(hci::EV_AUTHENTICATION_COMPLETE, &[0, 0x0E, 0]);
    s.encrypted(0x0E);
    let f = s.frames();
    assert_eq!((f[0].2[0], &f[0].2[4 + 2..4 + 6]), (l2cap::CONNECTION_RESPONSE, &[0x50, 0, 0, 0][..]), "{:?}", f);
}
