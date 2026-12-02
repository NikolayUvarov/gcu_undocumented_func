//! The devices listed coming back after the start (700-BLT-0015), against a model controller: each command answered a
//! step (10 ms) later, a page that ends after the page timeout (5.12 s) while its device sleeps, an LE connection that
//! never completes while its device sleeps, and, in one case, a controller that makes one connection at a time. Evidence
//! for the stack's order and timing against this model only (MC-12.1); what the RTL8852B does is the bench's.
mod common;
use bt_host::buf::Addr;
use bt_host::hci;
use bt_host::stack::{Stack, LE_TURN_MS};

const STEP: u64 = 10;
const PAGE_TIMEOUT: u64 = 5_120;
const START: u64 = 1_000;
const NEVER: u64 = u64::MAX;

/// The Ryzen's list of 2026-12-02, in its order.
const RYZEN: &str = "28:FA:19:5C:A3:B7 audio\nC4:E7:E1:93:0C:C4 le-hid random\n7C:C3:A1:8B:45:E5 hid\n70:CD:60:FC:92:AF hid\n";
const JBL: Addr = Addr([0xB7, 0xA3, 0x5C, 0x19, 0xFA, 0x28]);
const MX: Addr = Addr([0xC4, 0x0C, 0x93, 0xE1, 0xE7, 0xC4]);
const KEYBOARD: Addr = Addr([0xE5, 0x45, 0x8B, 0xA1, 0xC3, 0x7C]);
const TRACKPAD: Addr = Addr([0xAF, 0x92, 0xFC, 0x60, 0xCD, 0x70]);

/// A device in the model: asleep until `wakes` ms after the start (NEVER: all the case), then a page or an LE
/// connection takes it `answer` ms after it began or after the device woke.
struct Dev { addr: Addr, wakes: u64, answer: u64 }

fn dev(addr: Addr, wakes: u64, answer: u64) -> Dev { Dev { addr, wakes, answer } }

/// A connection the model made: when (ms after the start), the device, whether a page and an LE connection were both
/// being made then.
struct Link { at: u64, addr: Addr, le_pending: bool }

struct Radio {
    stack: Stack, now: u64, devs: Vec<Dev>, one_at_a_time: bool,
    /// Events for the next step: the answers to this step's commands, and what they set off; events due later.
    answers: Vec<(u8, Vec<u8>)>, later: Vec<(u64, u8, Vec<u8>)>,
    /// The controller's page and its LE initiator: the device, since when.
    page: Option<(Addr, u64)>, le: Option<(Addr, u64)>,
    handle: u16,
    /// What happened, in ms after the start: each connection begun (the device, over LE), each refused, each made.
    tries: Vec<(u64, Addr, bool)>, refused: u32, links: Vec<Link>, scans: Vec<u64>, both: u32,
    log: Vec<(u64, String)>,
}

impl Radio {
    fn new(list: &str, devs: Vec<Dev>, listen: bool, one_at_a_time: bool) -> Self {
        let mut stack = Stack::new();
        stack.devices.load(list, |n, l| panic!("line {} not understood: {}", n, l));
        stack.scan.on = listen;
        stack.start(START);
        let mut r = Radio { stack, now: START, devs, one_at_a_time, answers: Vec::new(), later: Vec::new(), page: None, le: None, handle: 0x40, tries: Vec::new(), refused: 0,
                            links: Vec::new(), scans: Vec::new(), both: 0, log: Vec::new() };
        r.commands();
        r
    }

    fn since(&self) -> u64 { self.now - START }
    fn device(&self, a: Addr) -> &Dev { self.devs.iter().find(|d| d.addr == a).expect("a device of the model") }
    /// Whether the device, tried since `since`, is taken now.
    fn taken(&self, a: Addr, since: u64) -> bool {
        let d = self.device(a);
        d.wakes != NEVER && self.now >= since.max(START + d.wakes) + d.answer
    }

    fn status(&mut self, status: u8, op: u16) { self.answers.push((hci::EV_COMMAND_STATUS, vec![status, 1, op as u8, (op >> 8) as u8])); }
    fn complete(&mut self, op: u16, ret: &[u8]) {
        let mut ev = vec![1, op as u8, (op >> 8) as u8];
        ev.extend_from_slice(ret);
        self.answers.push((hci::EV_COMMAND_COMPLETE, ev));
    }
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
                    self.page = Some((a, self.now));
                    self.tries.push((self.since(), a, false));
                    self.status(0, op);
                }
                hci::LE_CREATE_CONNECTION => {
                    let a = Addr(p[6..12].try_into().unwrap());
                    if self.le.is_some() || self.one_at_a_time && self.page.is_some() { self.refused += 1; self.status(0x0C, op); continue; }
                    self.le = Some((self.addr_le(a), self.now));
                    self.tries.push((self.since(), a, true));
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
                    Some((a, _)) => { let mut r = vec![0]; r.extend_from_slice(&a.0); self.complete(op, &r); self.connection(0x02, a); }
                    None => self.complete(op, &[0x02]),
                },
                hci::LE_SET_SCAN_ENABLE => { if p[0] == 1 { self.scans.push(self.since()); } self.complete(op, &[0]); }
                hci::READ_BUFFER_SIZE => self.complete(op, &[0, 0xFD, 0x03, 64, 8, 0, 0, 0]),
                hci::READ_LOCAL_FEATURES => self.complete(op, &[0, 0xFF, 0xFF, 0xFF, 0xFE, 0xDB, 0xFF, 0x7B, 0x87]),
                hci::LE_READ_BUFFER_SIZE => self.complete(op, &[0, 251, 0, 4]),
                hci::DISCONNECT | hci::AUTHENTICATION_REQUESTED | hci::SET_CONNECTION_ENCRYPTION | hci::INQUIRY | hci::LE_CONNECTION_UPDATE | hci::LE_START_ENCRYPTION => self.status(0, op),
                _ => self.complete(op, &[0]),
            }
        }
        // ACL packets (an LE link's pairing) taken and acknowledged at once.
        while let Some(n) = self.stack.ctl.next_acl(&mut out) {
            let h = u16::from_le_bytes([out[0], out[1]]) & 0x0FFF;
            let _ = n;
            self.answers.push((hci::EV_NUMBER_OF_COMPLETED_PACKETS, vec![1, h as u8, (h >> 8) as u8, 1, 0]));
        }
        let mut line = [0u8; bt_host::buf::LINE];
        let at = self.since();
        while let Some(l) = self.stack.ctl.log.take(&mut line) { self.log.push((at, l.to_string())); }
    }
    fn addr_le(&self, a: Addr) -> Addr { a }

    /// One step: last step's answers in, the devices' doings, the stack's time, its commands out.
    fn step(&mut self) {
        self.now += STEP;
        for (code, p) in std::mem::take(&mut self.answers) { self.stack.event(code, &p); }
        let now = self.now;
        let due: Vec<(u64, u8, Vec<u8>)> = self.later.iter().filter(|e| e.0 <= now).cloned().collect();
        self.later.retain(|e| e.0 > now);
        for (_, code, p) in due { self.stack.event(code, &p); }
        if let Some((a, since)) = self.page {
            if self.taken(a, since) { self.page = None; self.connection(0, a); }
            else if self.now >= since + PAGE_TIMEOUT { self.page = None; self.connection(0x04, a); }
        }
        if let Some((a, since)) = self.le {
            if self.taken(a, since) { self.le = None; self.le_connection(0, a); }
        }
        if self.page.is_some() && self.le.is_some() { self.both += 1; }
        self.stack.tick(self.now);
        self.commands();
    }

    fn run(&mut self, ms: u64) { for _ in 0..ms / STEP { self.step(); } }

    fn came(&self, a: Addr) -> Option<&Link> { self.links.iter().find(|l| l.addr == a) }
    fn tried(&self, a: Addr) -> Vec<u64> { self.tries.iter().filter(|t| t.1 == a).map(|t| t.0).collect() }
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
// speaker; the asleep keyboard's pages back off 15, 30 and 60 s; each device's first try and return are said.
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
    let pages: Vec<Addr> = r.tries.iter().filter(|t| !t.2).map(|t| t.1).take(3).collect();
    assert_eq!(pages, vec![KEYBOARD, TRACKPAD, JBL]);
    assert!(r.came(JBL).is_some_and(|l| l.at <= 12_000));
    // The mouse is caught within its 2 s pause and the step after it woke; the keyboard at its next page after waking.
    assert!(r.came(MX).is_some_and(|l| (100_000..=102_500).contains(&l.at)), "the mouse came at {:?}", r.came(MX).map(|l| l.at));
    // The keyboard's back-off: after each failed page (5.12 s), 15, 30, then 60 s.
    let kb = r.tried(KEYBOARD);
    let gaps: Vec<u64> = kb.windows(2).map(|w| w[1] - w[0]).collect();
    assert_eq!(gaps.len(), 3, "the keyboard's pages: {:?}", kb);
    for (gap, wait) in gaps.iter().zip([15_000, 30_000, 60_000]) {
        assert!((PAGE_TIMEOUT + wait..=PAGE_TIMEOUT + wait + 100).contains(gap), "the keyboard's pages: {:?}", kb);
    }
    let kb_came = r.came(KEYBOARD).expect("the keyboard came after it woke").at;
    println!("came: trackpad {} ms, speaker {} ms, mouse {} ms, keyboard {} ms; the keyboard's pages {:?}", tp.at, r.came(JBL).unwrap().at, r.came(MX).unwrap().at, kb_came, kb);
    for l in r.log.iter().filter(|l| l.1.contains("CAME") || l.1.contains("FIRST TRY")) { println!("{:>7} {}", l.0, l.1); }
    // Once a device: when it came, its first try and the tries failed before; the first try's line says when.
    for (a, kind, failed) in [(TRACKPAD, "HID", 0), (JBL, "AUDIO", 0), (KEYBOARD, "HID", 3), (MX, "LE HID", r.tried(MX).len() - 1)] {
        let (first, came) = (r.tried(a)[0], r.came(a).unwrap().at);
        assert_eq!(came_line(&r, a, kind), format!("{} ({}): CAME {} S AFTER THE START; FIRST TRIED AT {} S, {} TRIES FAILED BEFORE", a, kind, secs(came), secs(first), failed));
        assert_eq!(r.said(&format!("{}: ", a)).iter().filter(|l| l.1.contains("THE FIRST TRY")).count(), 1);
        assert!(r.said(&format!("THE FIRST TRY, {} S AFTER THE START", secs(first))).iter().any(|l| l.1.starts_with(&a.to_string())), "{}'s first try", a);
    }
    assert!(kb_came > 90_000);
}

// Listening asked: the devices listed are tried before the round, and the round runs once none is due or being
// connected, never beside a page or an LE connection. The model answers each command a step later, so the setup's last
// commands still wait when the stack is first ready.
#[test]
fn the_listening_round_waits_for_the_devices_listed() {
    let devs = vec![dev(KEYBOARD, NEVER, 0), dev(MX, NEVER, 0)];
    let mut r = Radio::new("7C:C3:A1:8B:45:E5 hid\nC4:E7:E1:93:0C:C4 le-hid random\n", devs, true, false);
    let mut overlap = 0;
    for _ in 0..120_000 / STEP {
        r.step();
        if r.stack.scan.active() && (r.page.is_some() || r.le.is_some()) { overlap += 1; }
    }
    let (kb, mx) = (r.tried(KEYBOARD), r.tried(MX));
    assert!(kb[0] < 500 && mx[0] < 500, "the first tries: {:?} {:?}", kb, mx);
    let first_round = *r.scans.first().expect("a round ran");
    assert!(first_round > kb[0].max(mx[0]), "the round at {} ms before the tries at {:?} {:?}", first_round, kb, mx);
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
    assert!(r.came(MX).is_some());
    let line = came_line(&r, MX, "LE HID");
    assert!(line.ends_with(&format!(", {} TRIES FAILED BEFORE", r.tried(MX).len() - 1)), "{} after {:?}", line, r.tried(MX));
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
