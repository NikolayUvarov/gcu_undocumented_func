//! effector485 against `mindlink serve --run` over a pseudo-terminal (800-LNK-0011): a batch of put, mkdir, move, list,
//! run with output and log; an idempotency key that repeats does the work once; cancel stops a running program; the
//! queue and the results outlive the daemon; a lease holds the machine for one session (800-LNK-0021); two machines
//! share one cable, each with its own queue and lease (800-LNK-0026); the API's version, the console stream and a
//! supervised daemon (800-LNK-0039); a line no machine answers, a fake U-Boot's prompt, typed on as it is (800-LNK-0043).
mod common;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};

const MINDLINK: &str = env!("CARGO_BIN_EXE_mindlink");
const EFFECTOR: &str = env!("CARGO_BIN_EXE_effector485");

struct Kill(Child);
impl Drop for Kill { fn drop(&mut self) { self.0.kill().ok(); self.0.wait().ok(); } }

/// Starts `program` and returns it with the first line it prints.
fn start(program: &str, args: &[&str]) -> (Kill, String) {
    let mut child = Command::new(program).args(args).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    (Kill(child), line)
}

fn daemon(pty: &str, state: &Path) -> (Kill, String) {
    let (d, line) = start(EFFECTOR, &["daemon", pty, "--listen", "127.0.0.1:0", "--state", state.to_str().unwrap()]);
    let at = line.split_whitespace().nth(3).unwrap().trim_end_matches(',').to_string();
    (d, at)
}

/// The client's exit code and its output.
fn e485(at: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(EFFECTOR).args(["--at", at]).args(args).output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

fn field<'a>(json: &'a str, name: &str) -> &'a str {
    let at = json.find(&format!("\"{name}\":\"")).unwrap_or_else(|| panic!("no {name} in {json}")) + name.len() + 4;
    &json[at..at + json[at..].find('"').unwrap()]
}

#[test]
fn a_batch_idempotency_cancel_and_a_restart() {
    let d = std::env::temp_dir().join(format!("effector485-test-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    for sub in ["srv", "cli", "state"] { std::fs::create_dir_all(d.join(sub)).unwrap(); }
    std::fs::write(d.join("srv.log"), "booted\nready\n").unwrap();
    std::fs::write(d.join("cli/hello.sh"), b"#!/bin/sh\necho ran >> runs.txt\necho hello \"$@\"\nexit 3\n").unwrap();
    std::fs::write(d.join("cli/slow.sh"), b"#!/bin/sh\nwhile true; do echo tick; sleep 0.2; done\n").unwrap();
    // The other end's note after its name, as MIND Core's link gives on a live boot (205-LNK-0058); short, for the host's name.
    let (_serve, line) = start(MINDLINK, &["pty", "serve", d.join("srv").to_str().unwrap(), "--log", d.join("srv.log").to_str().unwrap(), "--run",
                                           "--note", "in memory"]);
    let pty = line.split_whitespace().nth(1).unwrap().to_string();
    let (daemon1, at) = daemon(&pty, &d.join("state"));
    let file = |name: &str| format!("file={}", d.join("cli").join(name).display());
    let ok = |args: &[&str]| { let (code, out) = e485(&at, args); assert_eq!(code, 0, "{args:?}: {out}"); out };

    let said = ok(&["submit", "hello", "--key", "T-hello", "--reason", "test: hello", "--wait"]);
    assert!(said.contains(", protocol 1, payload up to 1024; in memory\n"), "{said}");

    ok(&["submit", "put", &file("hello.sh"), "--key", "T-put", "--reason", "test: put", "--wait"]);
    assert!(d.join("srv/hello.sh").exists());
    // A put into directories that are missing makes them.
    ok(&["submit", "put", &file("hello.sh"), "name=deep/er/h.sh", "--key", "T-put-deep", "--reason", "test: put into a new directory", "--wait"]);
    assert!(d.join("srv/deep/er/h.sh").exists());
    ok(&["submit", "mkdir", "name=apps/x", "--key", "T-mkdir", "--reason", "test: mkdir", "--wait"]);
    ok(&["submit", "move", "from=hello.sh", "to=apps/x/hello.sh", "--key", "T-move", "--reason", "test: move", "--wait"]);
    assert!(ok(&["submit", "list", "name=apps/x", "--key", "T-list", "--reason", "test: list", "--wait"]).contains("hello.sh\t"));
    let (code, out) = e485(&at, &["submit", "run", "name=apps/x/hello.sh", "args=a b", "--key", "T-run", "--reason", "test: run", "--wait"]);
    assert!(code == 3 && out.contains("hello a b") && out.contains("exit code 3"), "{code}: {out}");
    // The same key again: the same operation, not a second run.
    let again = ok(&["submit", "run", "name=apps/x/hello.sh", "args=a b", "--key", "T-run", "--reason", "test: run"]);
    assert!(again.contains("\"status\":\"completed\""), "{again}");
    assert_eq!(std::fs::read_to_string(d.join("srv/runs.txt")).unwrap(), "ran\n");
    let (code, out) = e485(&at, &["submit", "mkdir", "name=apps/x", "--key", "T-run", "--reason", "test: a used key"]);
    assert!(code != 0 && out.contains("was used for a run"), "{out}");
    assert!(ok(&["submit", "log", "--key", "T-log", "--reason", "test: log", "--wait"]).contains("booted\nready\n"));

    // A program cancelled while it runs.
    ok(&["submit", "install", &file("slow.sh"), "--key", "T-install", "--reason", "test: install", "--wait"]);
    let slow = ok(&["submit", "run", "name=apps/slow.sh", "--key", "T-slow", "--reason", "test: a long run"]);
    let id = field(&slow, "id").to_string();
    for _ in 0..50 {
        if ok(&["output", &id]).contains("tick\ntick\n") { break; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    ok(&["cancel", &id, "--key", "T-cancel", "--reason", "test: cancel"]);
    let (code, out) = e485(&at, &["wait", &id]);
    assert!(code == 1 && out.contains("tick") && out.contains(": cancelled"), "{code}: {out}");
    assert_eq!(ok(&["list", "--active"]), "");
    let endpoints = ok(&["endpoints"]);
    assert!(endpoints.contains("\"online\":true") && endpoints.contains(", protocol 1; in memory\""), "{endpoints}");

    // A restarted daemon keeps the results and the keys.
    drop(daemon1);
    let (_daemon2, at2) = daemon(&pty, &d.join("state"));
    let (code, out) = e485(&at2, &["submit", "run", "name=apps/x/hello.sh", "--key", "T-run", "--reason", "test: run"]);
    assert!(code == 0 && out.contains("\"status\":\"completed\"") && out.contains("hello a b"), "{out}");
    assert_eq!(std::fs::read_to_string(d.join("srv/runs.txt")).unwrap(), "ran\n");
    // 800-LNK-0015: a line for the other end's shell, followed as a program is.
    let (code, out) = e485(&at2, &["submit", "shell", "line=echo shell $((6*7))", "--key", "T-shell", "--reason", "test: shell", "--wait"]);
    assert!(code == 0 && out.contains(": completed, exit code 0") && out.contains("shell 42"), "{out}");
    let listed = e485(&at2, &["list"]).1;
    assert_eq!(listed.lines().count(), 11, "{listed}");
    // 800-LNK-0032: keys, which `mindlink serve` does not take; a name that is no key fails before the line.
    let (code, out) = e485(&at2, &["submit", "key", "names=ctrl-alt-f6 alt-0", "pace_ms=0", "--key", "T-key", "--reason", "test: key", "--wait"]);
    assert!(code == 1 && out.contains(": failed") && out.contains("does not serve this"), "{code}: {out}");
    let (code, out) = e485(&at2, &["submit", "key", "names=ctrl-nope", "--key", "T-key2", "--reason", "test: key", "--wait"]);
    assert!(code == 1 && out.contains("is not a key name"), "{code}: {out}");
    // 800-LNK-0035: the pointer's steps, in the same way.
    let (code, out) = e485(&at2, &["submit", "pointer", "steps=at 50 25 click", "--key", "T-pointer", "--reason", "test: pointer", "--wait"]);
    assert!(code == 1 && out.contains(": failed") && out.contains("does not serve this"), "{code}: {out}");
    let (code, out) = e485(&at2, &["submit", "pointer", "steps=down left", "--key", "T-pointer2", "--reason", "test: pointer", "--wait"]);
    assert!(code == 1 && out.contains("add up"), "{code}: {out}");
    let (code, out) = e485(&at2, &["submit", "type", "--key", "T-type", "--reason", "test: type"]);
    assert!(code == 1 && out.contains("a type needs \"text\""), "{code}: {out}");
    std::fs::remove_dir_all(&d).ok();
}


// 351-LNK-0013: a release put by one operation and followed in the log to the updater's verdict: through a restart of the
// other end, whose log begins again, and of the daemon; refused; left by a cancel and at its limit; not begun at an
// updater without a source. The log's lines are the test's: what the updater itself does, the QEMU suites show.
#[test]
fn a_release_staged_and_followed() {
    use std::io::Write;
    use std::time::{Duration, Instant};
    let d = std::env::temp_dir().join(format!("effector485-stage-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    let (srv, log, tree) = (d.join("srv"), d.join("srv.log"), d.join("release"));
    for dir in [&srv, &d.join("state")] { std::fs::create_dir_all(dir).unwrap(); }
    let release = |version: u32| {
        std::fs::remove_dir_all(&tree).ok();
        for (name, text) in [("blobs/aa", "kernel".to_string()), ("blobs/bb", "x".repeat(5000)), ("channels/stable", format!("{{\"channel\":\"stable\",\"version\":{version}}}\nsigned\n")),
                             (&format!("releases/{version}/x86_64/MANIFEST")[..], "m".into()), ("timestamps/stable", format!("stamp {version}"))] {
            let file = tree.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
    };
    let say = |text: &str| std::fs::OpenOptions::new().append(true).open(&log).unwrap().write_all(text.as_bytes()).unwrap();
    // Before the release: an old refusal, which is not its verdict.
    let boot = "0.500 updater: [UPDATER] SOURCE data/link/rel (THE CABLE'S, 801-LNK-0044): ALWAYS, AUTOMATIC APPLY\n";
    std::fs::write(&log, format!("{boot}2.000 updater: [UPDATER] CHECK: REFUSED: Signature\n")).unwrap();
    let line = common::hub();
    let port = format!("tcp:{line}");
    let serve = || common::serve_with(&line, &srv, None, &["--log", log.to_str().unwrap()]);
    let first = serve();
    let (daemon1, at) = daemon(&port, &d.join("state"));
    let begin = |at: &str, key: &str, more: &[&str]| {
        let dir = format!("dir={}", tree.display());
        let (code, out) = e485(at, &[&["submit", "stage", &dir][..], more, &["--key", key, "--reason", "test: a release"]].concat());
        assert_eq!(code, 0, "{out}");
        field(&out, "id").to_string()
    };
    let until = |at: &str, id: &str, want: &str| {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let v = e485(at, &["status", id]).1;
            if v.contains(want) { return v; }
            assert!(Instant::now() < end, "{want} not reached: {v}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };

    release(6);
    let id = begin(&at, "S-1", &[]);
    let v = until(&at, &id, "now the updater");
    assert!(v.contains("\"status\":\"running\"") && v.contains("\"files_sent\":5") && v.contains("\"version\":6"), "{v}");
    for name in ["blobs/bb", "releases/6/x86_64/MANIFEST", "timestamps/stable"] { assert_eq!(std::fs::read(srv.join("rel").join(name)).unwrap(), std::fs::read(tree.join(name)).unwrap()); }
    say("9.000 updater: [UPDATER] CHECK stable: VERSION 6, MINIMUM 1, EXPIRES x; RUNNING 5\n9.900 updater: [UPDATER] FETCH: VERSION 6 STAGED IN SLOT B: 2 FILES, 5006 BYTES FETCHED\n");
    until(&at, &id, "\"slot\":\"B\"");
    // A log that cannot be read for a while ends nothing: it is asked again.
    std::fs::rename(&log, d.join("away")).unwrap();
    assert!(until(&at, &id, "\"log_error\":").contains("\"status\":\"running\""));
    std::fs::rename(d.join("away"), &log).unwrap();
    // Other operations are done meanwhile.
    assert_eq!(e485(&at, &["submit", "list", "name=rel", "--key", "S-list", "--reason", "test: meanwhile", "--wait"]).0, 0);
    // The other end restarts, and the daemon too: the new boot's log is longer than the old one, and begins with its lines.
    drop(first);
    until(&at, &id, "\"status\":\"running\"");
    drop(daemon1);
    std::fs::write(&log, format!("{}{}", boot.replace("0.500", "0.501"), "1.000 vfs: files\n".repeat(40))).unwrap();
    let _second = serve();
    let (daemon2, at) = daemon(&port, &d.join("state"));
    say("1.200 updater: [UPDATER] SLOT B ON TRIAL, VERSION 6; THE NEWER RECORD: B\n");
    until(&at, &id, "\"trial_version\":6");
    // A line written in two parts is one line.
    say("4.000 updater: [UPDATER] SLOT B CONF");
    std::thread::sleep(Duration::from_millis(1500));
    assert!(until(&at, &id, "\"status\":").contains("\"status\":\"running\""));
    say("IRMED ON THE DISK: INIT CONFIRMED IT\n");
    let v = until(&at, &id, "\"status\":\"completed\"");
    assert!(v.contains("\"confirmed\":\"4.000 updater: [UPDATER] SLOT B CONFIRMED ON THE DISK: INIT CONFIRMED IT\"") && !v.contains("REFUSED: Signature"), "{v}");
    assert_eq!(e485(&at, &["wait", &id]).0, 0);

    // The same release again: nothing to send, and the verdict is in the log already.
    let again = begin(&at, "S-2", &[]);
    assert!(until(&at, &again, "\"status\":\"completed\"").contains("\"files_sent\":0"));

    // Refused: the updater's line is the error.
    release(7);
    let refused = begin(&at, "S-3", &[]);
    until(&at, &refused, "now the updater");
    say("50.000 updater: [UPDATER] CHECK stable: VERSION 7, MINIMUM 1, EXPIRES x; RUNNING 6\n50.100 updater: [UPDATER] FETCH: REFUSED: Signature\n");
    let v = until(&at, &refused, "\"status\":\"failed\"");
    assert!(v.contains("\"error\":\"50.100 updater: [UPDATER] FETCH: REFUSED: Signature\""), "{v}");
    let (code, out) = e485(&at, &["wait", &refused]);
    assert!(code == 1 && out.contains("CHECK stable: VERSION 7") && out.contains("REFUSED: Signature"), "{code}: {out}");

    // The wait ended by a cancel, and by the limit: the release stays.
    release(8);
    let left = begin(&at, "S-4", &[]);
    until(&at, &left, "now the updater");
    assert_eq!(e485(&at, &["cancel", &left, "--key", "S-4c", "--reason", "test: a cancel"]).0, 0);
    assert!(until(&at, &left, "\"status\":\"cancelled\"").contains("the release stays at the other end"));
    release(9);
    let late = begin(&at, "S-5", &["timeout_seconds=3"]);
    assert!(until(&at, &late, "\"status\":\"timeout\"").contains("gave no verdict in the time given"));

    // An updater that reads no data/link/rel is told at once, and nothing is put.
    std::fs::remove_dir_all(srv.join("rel")).unwrap();
    std::fs::write(&log, "0.500 updater: [UPDATER] NO update.txt: IT ACTS ONLY WHEN ASKED, AND HAS NO SOURCE\n").unwrap();
    let none = begin(&at, "S-6", &[]);
    assert!(until(&at, &none, "\"status\":\"failed\"").contains("the other end's updater has no source"));
    assert!(!srv.join("rel").exists());
    let (code, out) = e485(&at, &["submit", "stage", "--key", "S-7", "--reason", "test: no tree"]);
    assert!(code == 1 && out.contains("a stage needs \"dir\""), "{out}");
    drop(daemon2);
    std::fs::remove_dir_all(&d).ok();
}

/// A raw HTTP request with the headers given; the answer's head and body.
fn raw(at: &str, head: &str) -> (String, String) {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(at).unwrap();
    s.write_all(format!("{head}\r\nConnection: close\r\n\r\n").as_bytes()).unwrap();
    let mut answer = String::new();
    s.read_to_string(&mut answer).unwrap();
    let (h, b) = answer.split_once("\r\n\r\n").unwrap();
    (h.to_string(), b.to_string())
}

/// A WebSocket to the page's feed, as a browser on the daemon's own page opens it; the answer's head.
fn feed(at: &str, origin: &str) -> (std::net::TcpStream, String) {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(at).unwrap();
    write!(s, "GET /api/v1/stream HTTP/1.1\r\nHost: {at}\r\nOrigin: {origin}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
               Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n").unwrap();
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") { if s.read(&mut b).unwrap() == 0 { break; } head.push(b[0]); }
    s.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    (s, String::from_utf8_lossy(&head).into_owned())
}

/// A masked text frame, as a page sends one.
fn page_says(s: &mut std::net::TcpStream, text: &str) {
    use std::io::Write;
    let mask = [0x37u8, 0xfa, 0x21, 0x3d];
    let mut f = vec![0x81, 0x80 | text.len() as u8];
    f.extend_from_slice(&mask);
    f.extend(text.bytes().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    s.write_all(&f).unwrap();
}

/// The feed's text messages until one has `want`; None when it closes, or after 20 s (its beat never lets a read time out).
fn feed_until(s: &mut std::net::TcpStream, want: &str) -> Option<String> {
    use std::io::Read;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while std::time::Instant::now() < deadline {
        let mut h = [0u8; 2];
        s.read_exact(&mut h).ok()?;
        let len = match h[1] & 0x7f {
            126 => { let mut l = [0u8; 2]; s.read_exact(&mut l).ok()?; u16::from_be_bytes(l) as usize }
            127 => { let mut l = [0u8; 8]; s.read_exact(&mut l).ok()?; u64::from_be_bytes(l) as usize }
            n => n as usize,
        };
        let mut payload = vec![0u8; len];
        s.read_exact(&mut payload).ok()?;
        if h[0] & 0x0f == 8 { return None; }
        let text = String::from_utf8_lossy(&payload).into_owned();
        if text.contains(want) { return Some(text); }
    }
    None
}

#[test]
fn the_page_its_feed_and_other_sites() {
    let d = std::env::temp_dir().join(format!("effector485-page-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    for sub in ["srv", "cli", "state", "state2"] { std::fs::create_dir_all(d.join(sub)).unwrap(); }
    std::fs::write(d.join("srv.log"), "booted\n").unwrap();
    std::fs::write(d.join("cli/count.sh"), b"#!/bin/sh\ni=0; while [ $i -lt 30 ]; do echo line $i; i=$((i+1)); sleep 0.05; done\n").unwrap();
    let (_serve, line) = start(MINDLINK, &["pty", "serve", d.join("srv").to_str().unwrap(), "--log", d.join("srv.log").to_str().unwrap(), "--run"]);
    let pty = line.split_whitespace().nth(1).unwrap().to_string();
    let (_daemon, at) = daemon(&pty, &d.join("state"));
    let own = format!("http://{at}");
    let ok = |args: &[&str]| { let (code, out) = e485(&at, args); assert_eq!(code, 0, "{args:?}: {out}"); out };

    // The page, from its own address; another site's page and another host name are refused.
    let (head, body) = raw(&at, &format!("GET / HTTP/1.1\r\nHost: {at}"));
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("text/html") && body.contains("<title>effector485</title>"), "{head}");
    let (head, _) = raw(&at, &format!("POST /api/v1/operations HTTP/1.1\r\nHost: {at}\r\nOrigin: http://example.com\r\nContent-Length: 2\r\n\r\n{{}}"));
    assert!(head.starts_with("HTTP/1.1 403"), "{head}");
    let port = at.rsplit(':').next().unwrap();
    let (head, _) = raw(&at, &format!("GET /api/v1/endpoints HTTP/1.1\r\nHost: rebound.example:{port}"));
    assert!(head.starts_with("HTTP/1.1 403"), "{head}");
    let (_, head) = feed(&at, "http://example.com");
    assert!(head.starts_with("HTTP/1.1 403"), "{head}");

    // The feed: the cable's state, the operations, and the output of the one followed as it comes.
    let (mut s, head) = feed(&at, &own);
    assert!(head.starts_with("HTTP/1.1 101") && head.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo="), "{head}");
    assert!(feed_until(&mut s, "\"type\":\"hello\"").unwrap().contains("\"key_needed\":false"));
    assert!(feed_until(&mut s, "\"type\":\"links\"").unwrap().contains("\"online\":true"));
    ok(&["submit", "install", &format!("file={}", d.join("cli/count.sh").display()), "--key", "P-install", "--reason", "test: install", "--wait"]);
    let run = ok(&["submit", "run", "name=apps/count.sh", "--key", "P-run", "--reason", "test: a run the page follows"]);
    let id = field(&run, "id").to_string();
    page_says(&mut s, &format!("{{\"follow\":\"{id}\"}}"));
    let mut text = String::new();
    loop {
        let m = feed_until(&mut s, "\"type\":\"output\"").expect("the run's output");
        text.push_str(&m[m.find("\"text\":\"").unwrap() + 8..m.rfind('"').unwrap()].replace("\\n", "\n"));
        if m.contains("\"status\":\"completed\"") { break; }
    }
    let lines: String = (0..30).map(|i| format!("line {i}\n")).collect();
    assert_eq!(text, lines);
    // 800-LNK-0018: the cable's totals, each second, for the speed; the endpoint answers them too.
    let traffic = feed_until(&mut s, "\"type\":\"traffic\"").expect("the traffic");
    let number = |m: &str, name: &str| -> u64 {
        let at = m.find(&format!("\"{name}\":")).unwrap() + name.len() + 3;
        m[at..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()
    };
    assert!(number(&traffic, "sent") > 0 && number(&traffic, "received") > 0, "{traffic}");
    assert!(ok(&["endpoints"]).contains("\"sent_bytes\":"));

    // 800-LNK-0016: a replace from a file and one back to the boot image both end; the second stayed running before.
    let done = |key: &str, args: &[&str]| {
        let mut call = vec!["submit"];
        call.extend_from_slice(args);
        call.extend_from_slice(&["--key", key, "--reason", "test: replace"]);
        let id = field(&ok(&call), "id").to_string();
        for _ in 0..100 {
            let status = ok(&["status", &id]);
            if !status.contains("\"status\":\"queued\"") && !status.contains("\"status\":\"running\"") { return status; }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("{id} did not end");
    };
    let file = format!("file={}", d.join("cli/count.sh").display());
    assert!(done("P-replace", &["replace", "unit=rtc", &file]).contains("\"status\":\"completed\""));
    assert!(done("P-back", &["replace", "unit=rtc", "back=true"]).contains("\"status\":\"completed\""));
    let log = std::fs::read_to_string(d.join("srv.log")).unwrap();
    assert!(log.contains("[SERVE] REPLACE rtc FROM replace/count.sh\n") && log.contains("[SERVE] REPLACE rtc FROM ITS BOOT IMAGE\n"), "{log}");

    // Pages that never read take no time from the cable's work, and a ninth page is refused.
    let silent: Vec<_> = (0..7).map(|_| feed(&at, &own).0).collect();
    let started = std::time::Instant::now();
    for i in 0..10 { ok(&["submit", "hello", "--key", &format!("P-hello-{i}"), "--reason", "test: work beside silent pages", "--wait"]); }
    assert!(started.elapsed() < std::time::Duration::from_secs(20), "{:?}", started.elapsed());
    let (_, head) = feed(&at, &own);
    assert!(head.starts_with("HTTP/1.1 503"), "{head}");
    drop(silent);

    // With a key, the feed asks for it and closes on a wrong one.
    std::fs::write(d.join("key"), "sesame\n").unwrap();
    let (_keyed, at2) = start(EFFECTOR, &["daemon", "/nonexistent/tty", "--listen", "127.0.0.1:0", "--state", d.join("state2").to_str().unwrap(),
                                           "--key-file", d.join("key").to_str().unwrap()]);
    let at2 = at2.split_whitespace().nth(3).unwrap().trim_end_matches(',').to_string();
    let (mut s, _) = feed(&at2, &format!("http://{at2}"));
    assert!(feed_until(&mut s, "\"type\":\"hello\"").unwrap().contains("\"key_needed\":true"));
    page_says(&mut s, "{\"key\":\"wrong\"}");
    assert!(feed_until(&mut s, "\"type\":\"error\"").is_some());
    assert!(feed_until(&mut s, "\"type\":\"links\"").is_none());
    let (mut s, _) = feed(&at2, &format!("http://{at2}"));
    feed_until(&mut s, "\"type\":\"hello\"").unwrap();
    page_says(&mut s, "{\"key\":\"sesame\"}");
    assert!(feed_until(&mut s, "\"type\":\"links\"").unwrap().contains("\"online\":false"));
    std::fs::remove_dir_all(&d).ok();
}

/// A call as a program makes one, with `headers` (each ending in CRLF) and a JSON body; the answer's head and body.
fn send(at: &str, method: &str, path: &str, headers: &str, body: &str) -> (String, String) {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(at).unwrap();
    write!(s, "{method} {path} HTTP/1.1\r\nHost: {at}\r\nConnection: close\r\n{headers}Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut answer = String::new();
    s.read_to_string(&mut answer).unwrap();
    let (h, b) = answer.split_once("\r\n\r\n").unwrap();
    (h.to_string(), b.to_string())
}

#[test]
fn a_reservation_holds_the_machine() {
    let d = std::env::temp_dir().join(format!("effector485-reserve-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    for sub in ["srv", "state"] { std::fs::create_dir_all(d.join(sub)).unwrap(); }
    std::fs::write(d.join("srv.log"), "booted\n").unwrap();
    let (_serve, line) = start(MINDLINK, &["pty", "serve", d.join("srv").to_str().unwrap(), "--log", d.join("srv.log").to_str().unwrap(), "--run"]);
    let pty = line.split_whitespace().nth(1).unwrap().to_string();
    let (daemon1, at) = daemon(&pty, &d.join("state"));
    let ok = |args: &[&str]| { let (code, out) = e485(&at, args); assert_eq!(code, 0, "{args:?}: {out}"); out };
    let leases = "/api/v1/terminal-reservations";

    // The lease: SESSION:PIN alone on the first line, and the PIN never shown again.
    let out = Command::new(EFFECTOR).args(["--at", &at, "reserve", "--minutes", "5", "--reason", "test: a slot update", "--owner", "EFF"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let lease = String::from_utf8(out.stdout).unwrap().lines().next().unwrap().to_string();
    let (session, pin) = lease.split_once(':').unwrap();
    assert!(session.starts_with("R-") && session.len() == 10 && pin.len() == 12, "{lease}");
    let (head, body) = send(&at, "GET", leases, "", "");
    assert!(head.starts_with("HTTP/1.1 200") && body.contains(session) && body.contains("\"owner\":\"EFF\"") && body.contains("\"reason\":\"test: a slot update\""), "{body}");
    assert!(!body.contains(pin) && !body.contains("\"pin\""), "{body}");
    assert!(ok(&["reservations"]).contains(&format!("{session}\tEFF\ttest: a slot update\tuntil ")));
    let (head, body) = send(&at, "POST", leases, "", r#"{"duration_minutes":5,"reason":"test: another","owner":"DRV"}"#);
    assert!(head.starts_with("HTTP/1.1 409") && body.contains("\"code\":\"terminal_reserved\"") && body.contains(session) && !body.contains(pin), "{head}\n{body}");
    for bad in [r#"{"duration_minutes":61,"reason":"test"}"#, r#"{"duration_minutes":0.5,"reason":"test"}"#, r#"{"duration_minutes":5,"reason":" "}"#] {
        assert!(send(&at, "POST", leases, "", bad).0.starts_with("HTTP/1.1 400"), "{bad}");
    }

    // Another session's change waits, saying for what; a read passes it.
    let theirs = field(&ok(&["submit", "mkdir", "name=theirs", "--key", "L-theirs", "--reason", "test: another session's mkdir"]), "id").to_string();
    assert!(ok(&["submit", "log", "--key", "L-log", "--reason", "test: a read passes", "--wait"]).contains("booted"));
    let status = ok(&["status", &theirs]);
    assert!(status.contains("\"status\":\"queued\"") && status.contains("\"waiting\":{\"code\":\"terminal_reserved\"")
            && status.contains("reserved by EFF (test: a slot update) until ") && status.contains(&format!("UTC ({session})")), "{status}");
    assert!(ok(&["endpoints"]).contains(&format!("\"reservation\":{{\"session_id\":\"{session}\"")));

    // The holder's own run, with the flag or the environment.
    ok(&["submit", "mkdir", "name=mine", "--key", "L-mine", "--reason", "test: the holder's mkdir", "--reservation", &lease, "--wait"]);
    let out = Command::new(EFFECTOR).args(["--at", &at, "submit", "mkdir", "name=mine2", "--key", "L-mine2", "--reason", "test: the holder's, by the environment", "--wait"])
        .env("EFFECTOR485_RESERVATION", &lease).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(ok(&["status", &theirs]).contains("\"status\":\"queued\""));
    assert!(d.join("srv/mine").is_dir() && d.join("srv/mine2").is_dir() && !d.join("srv/theirs").exists());

    // A wrong PIN neither submits, renews nor releases; the right one renews, by the body or the headers.
    let wrong = format!("{session}:WRONGWRONGWR");
    let (code, out) = e485(&at, &["submit", "hello", "--key", "L-wrong", "--reason", "test: a wrong PIN", "--reservation", &wrong]);
    assert!(code != 0 && out.contains("PIN"), "{out}");
    let (head, body) = send(&at, "PATCH", leases, "", &format!(r#"{{"duration_minutes":10,"reservation_session_id":"{session}","reservation_pin":"WRONGWRONGWR"}}"#));
    assert!(head.starts_with("HTTP/1.1 409") && body.contains("PIN"), "{head}\n{body}");
    let (code, out) = e485(&at, &["release", &wrong]);
    assert!(code != 0 && out.contains("PIN"), "{out}");
    let (head, body) = send(&at, "PATCH", leases, &format!("X-Effector-Reservation-Session: {session}\r\nX-Effector-Reservation-Pin: {pin}\r\n"), r#"{"duration_minutes":10}"#);
    assert!(head.starts_with("HTTP/1.1 200") && body.contains("\"duration_minutes\":10") && body.contains("\"renewal_attempts\":1"), "{body}");
    assert!(ok(&["renew", &lease, "--minutes", "3"]).contains(&format!("{session}: held until ")));

    // The lease outlives a restart: the mkdir still waits, and the page's feed says why.
    drop(daemon1);
    let (_daemon2, at2) = daemon(&pty, &d.join("state"));
    let ok2 = |args: &[&str]| { let (code, out) = e485(&at2, args); assert_eq!(code, 0, "{args:?}: {out}"); out };
    assert!(ok2(&["status", &theirs]).contains("\"code\":\"terminal_reserved\""));
    let (mut s, _) = feed(&at2, &format!("http://{at2}"));
    assert!(feed_until(&mut s, "\"type\":\"links\"").unwrap().contains(&format!("\"reservation\":{{\"session_id\":\"{session}\"")));
    assert!(feed_until(&mut s, "\"type\":\"ops\"").unwrap().contains("\"waiting\":{\"code\":\"terminal_reserved\""));

    // Released, the waiting mkdir runs.
    assert_eq!(ok2(&["release", &lease]).trim(), format!("{session}: released"));
    for _ in 0..100 {
        if ok2(&["status", &theirs]).contains("\"status\":\"completed\"") { break; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(d.join("srv/theirs").is_dir() && !ok2(&["status", &theirs]).contains("waiting"));
    assert!(ok2(&["endpoints"]).contains("\"reservation\":null"));
    assert_eq!(send(&at2, "GET", leases, "", "").1, "{\"reservations\":[]}");
    assert!(feed_until(&mut s, "\"reservation\":null").is_some());
    let (head, _) = send(&at2, "DELETE", leases, "", &format!(r#"{{"reservation_session_id":"{session}","reservation_pin":"{pin}"}}"#));
    assert!(head.starts_with("HTTP/1.1 409"), "{head}");
    std::fs::remove_dir_all(&d).ok();
}

// 800-LNK-0026: two machines on one cable, at addresses 1 and 2: each operation reaches its own machine alone, and a
// lease on one leaves the other free.
#[test]
fn two_machines_on_one_cable() {
    let d = std::env::temp_dir().join(format!("effector485-bus-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    for sub in ["srv1", "srv2", "cli", "state"] { std::fs::create_dir_all(d.join(sub)).unwrap(); }
    std::fs::write(d.join("cli/a.bin"), vec![7u8; 50_000]).unwrap();
    let line = common::hub();
    let _one = common::serve(&line, &d.join("srv1"), Some(1));
    let _two = common::serve(&line, &d.join("srv2"), Some(2));
    let (_daemon, first) = start(EFFECTOR, &["daemon", &format!("tcp:{line}"), "--addresses", "1,2", "--listen", "127.0.0.1:0",
                                              "--state", d.join("state").to_str().unwrap()]);
    let at = first.split_whitespace().nth(3).unwrap().trim_end_matches(',').to_string();
    let ok = |args: &[&str]| { let (code, out) = e485(&at, args); assert_eq!(code, 0, "{args:?}: {out}"); out };
    let file = format!("file={}", d.join("cli/a.bin").display());

    // Both answer their hellos.
    let mut endpoints = String::new();
    for _ in 0..100 {
        endpoints = ok(&["endpoints"]);
        if endpoints.matches("\"online\":true").count() == 2 { break; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(endpoints.contains("\"agent_id\":\"link-1\"") && endpoints.contains("\"agent_id\":\"link-2\""), "{endpoints}");
    assert_eq!(endpoints.matches("\"online\":true").count(), 2, "{endpoints}");

    let (code, out) = e485(&at, &["submit", "hello", "--key", "B-none", "--reason", "test: no machine named"]);
    assert!(code != 0 && out.contains("name one with \"agent_id\""), "{out}");
    ok(&["--agent", "link-1", "submit", "put", &file, "name=one.bin", "--key", "B-put-1", "--reason", "test: put to 1", "--wait"]);
    ok(&["--agent", "link-2", "submit", "put", &file, "name=two.bin", "--key", "B-put-2", "--reason", "test: put to 2", "--wait"]);
    assert!(d.join("srv1/one.bin").exists() && !d.join("srv2/one.bin").exists());
    assert!(d.join("srv2/two.bin").exists() && !d.join("srv1/two.bin").exists());
    let listed = ok(&["--agent", "link-2", "submit", "list", "--key", "B-list-2", "--reason", "test: list 2", "--wait"]);
    assert!(listed.contains("two.bin") && !listed.contains("one.bin"), "{listed}");

    // A lease on link-1 holds back link-1's changes alone.
    let lease = ok(&["--agent", "link-1", "reserve", "--minutes", "5", "--owner", "TEST", "--reason", "test: link-1 held"]);
    let lease = lease.lines().next().unwrap().to_string();
    let held = ok(&["--agent", "link-1", "submit", "mkdir", "name=held", "--key", "B-held", "--reason", "test: waits"]);
    let id = field(&held, "id").to_string();
    ok(&["--agent", "link-2", "submit", "mkdir", "name=free", "--key", "B-free", "--reason", "test: passes", "--wait"]);
    assert!(d.join("srv2/free").is_dir());
    let status = ok(&["status", &id]);
    assert!(status.contains("\"status\":\"queued\"") && status.contains("link-1 is reserved by TEST"), "{status}");
    let (code, out) = e485(&at, &["--agent", "link-2", "--reservation", &lease, "submit", "mkdir", "name=x", "--key", "B-wrong", "--reason", "test: wrong machine"]);
    assert!(code != 0 && out.contains("holds link-1, not link-2"), "{out}");
    assert!(ok(&["reservations"]).contains("\tlink-1"));
    ok(&["release", &lease]);
    let (code, out) = e485(&at, &["wait", &id]);
    assert!(code == 0 && out.contains(": completed"), "{out}");
    assert!(d.join("srv1/held").is_dir() && !d.join("srv2/held").exists());
    let ones = ok(&["--agent", "link-1", "list"]);
    assert!(ones.lines().count() == 2 && ones.contains("B-") == false && ones.contains("test: put to 1") && ones.contains("test: waits"), "{ones}");
    std::fs::remove_dir_all(&d).ok();
}

/// A JSON body for `raw`, as a POST carries it.
fn post(at: &str, path: &str, body: &str) -> (String, String) {
    raw(at, &format!("POST {path} HTTP/1.1\r\nHost: {at}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()))
}

/// The console's text from `from`, waited for until it holds `want` (or 10 s).
fn console_until(at: &str, from: u64, want: &str) -> String {
    let mut body = String::new();
    for _ in 0..100 {
        body = raw(at, &format!("GET /api/v1/console?agent_id=link&from={from} HTTP/1.1\r\nHost: {at}")).1;
        if body.contains(want) { break; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    body
}

#[test]
fn the_console_the_version_and_a_supervised_daemon() {
    let d = std::env::temp_dir().join(format!("effector485-console-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    for sub in ["srv", "state", "state2", "state3"] { std::fs::create_dir_all(d.join(sub)).unwrap(); }
    // The other end's console is `cat`, and it prints two boot lines outside frames after its first answer.
    let (_serve, line) = start(MINDLINK, &["pty", "serve", d.join("srv").to_str().unwrap(), "--console", "cat", "--banner", "U-Boot 2025.10\\nMIND Core loader\\n"]);
    let pty = line.split_whitespace().nth(1).unwrap().to_string();
    let (_daemon, at) = daemon(&pty, &d.join("state"));

    // The version, the kinds and what each version brought.
    let (head, body) = raw(&at, &format!("GET /api/v1/version HTTP/1.1\r\nHost: {at}"));
    assert!(head.starts_with("HTTP/1.1 200") && body.contains("\"api_version\":\"1.3\"") && body.contains("\"kind\":\"shell\",\"required\":[\"line\"]"), "{body}");
    assert!(body.contains("\"version\":\"1.0\"") && body.contains("/api/v1/console") && body.contains("\"version\":\"1.3\""), "{body}");

    // The boot's lines, outside frames, are the console's first text.
    let body = console_until(&at, 0, "MIND Core loader");
    assert!(body.contains("\"text\":\"U-Boot 2025.10\\r\\nMIND Core loader\\r\\n\"") && body.contains("\"gap\":0"), "{body}");
    assert!(body.contains("\"offered\":true") && body.contains("\"pieces\":[{\"offset\":0,"), "{body}");
    // They came before its first answer, as a board's do: the machine answers (100004-LNK-0052).
    assert!((0..50).any(|_| { std::thread::sleep(std::time::Duration::from_millis(100)); e485(&at, &["endpoints"]).1.contains("\"online\":true") }));

    // An input, sent twice under one number, is written once; `cat` gives it back.
    let (head, body) = post(&at, "/api/v1/console/input", r#"{"agent_id":"link","seq":1,"text":"hello\n"}"#);
    assert!(head.starts_with("HTTP/1.1 200") && body.contains("\"written\":true"), "{head} {body}");
    let (_, body) = post(&at, "/api/v1/console/input", r#"{"agent_id":"link","seq":1,"text":"hello\n"}"#);
    assert!(body.contains("\"written\":false"), "{body}");
    let (_, body) = post(&at, "/api/v1/console/input", r#"{"agent_id":"link","seq":2,"data":"d29ybGQK"}"#);
    assert!(body.contains("\"written\":true"), "{body}");
    let body = console_until(&at, 0, "world");
    assert!(body.contains("loader\\r\\nhello\\nworld\\n\"") && body.contains("\"input_seq\":2"), "{body}");
    // From an offset: the bytes after it, and nothing past the end.
    let body = console_until(&at, 4, "world");
    assert!(body.contains("\"from\":4") && body.contains("\"text\":\"ot 2025.10") && body.contains("\"pieces\":[{\"offset\":4,"), "{body}");
    let end = body.split("\"next\":").nth(1).unwrap().split(',').next().unwrap().to_string();
    let (_, body) = raw(&at, &format!("GET /api/v1/console?agent_id=link&from={end} HTTP/1.1\r\nHost: {at}"));
    assert!(body.contains("\"text\":\"\""), "{body}");
    let (head, _) = post(&at, "/api/v1/console/input", r#"{"agent_id":"link","seq":3}"#);
    assert!(head.starts_with("HTTP/1.1 400"), "{head}");

    // Supervised: refused on a wide address, or without a key.
    std::fs::write(d.join("key"), "a-test-key\n").unwrap();
    let key = d.join("key");
    let refused = |args: &[&str]| Command::new(EFFECTOR).args(args).output().unwrap();
    let out = refused(&["daemon", "tcp:127.0.0.1:9", "--listen", "0.0.0.0:0", "--state", d.join("state2").to_str().unwrap(), "--key-file", key.to_str().unwrap(), "--supervised"]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("--supervised listens only on a loopback address"), "{out:?}");
    let out = refused(&["daemon", "tcp:127.0.0.1:9", "--listen", "127.0.0.1:0", "--state", d.join("state2").to_str().unwrap(), "--supervised"]);
    assert!(!out.status.success(), "{out:?}");
    // On the loopback with a key: no page, the API behind the key, and it ends when its standard input closes.
    let mut child = Command::new(EFFECTOR).args(["daemon", "tcp:127.0.0.1:9", "--listen", "127.0.0.1:0", "--state", d.join("state3").to_str().unwrap(),
                                                 "--key-file", key.to_str().unwrap(), "--supervised"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut first).unwrap();
    let sup = first.split_whitespace().nth(3).unwrap().trim_end_matches(',').to_string();
    let (head, _) = raw(&sup, &format!("GET / HTTP/1.1\r\nHost: {sup}\r\nX-API-Key: a-test-key"));
    assert!(head.starts_with("HTTP/1.1 404"), "{head}");
    let (head, _) = raw(&sup, &format!("GET /api/v1/version HTTP/1.1\r\nHost: {sup}"));
    assert!(head.starts_with("HTTP/1.1 401"), "{head}");
    let (head, _) = raw(&sup, &format!("GET /api/v1/version HTTP/1.1\r\nHost: {sup}\r\nX-API-Key: a-test-key"));
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    drop(child.stdin.take());
    let ended = (0..50).any(|_| { std::thread::sleep(std::time::Duration::from_millis(100)); child.try_wait().unwrap().is_some() });
    if !ended { child.kill().ok(); }
    child.wait().ok();
    assert!(ended, "a supervised daemon outlived its standard input");
    std::fs::remove_dir_all(&d).ok();
}

/// A fake U-Boot on a pseudo-terminal (800-LNK-0043): it echoes what is printable, runs a line at a carriage return
/// (`version` answers), clears it at Ctrl-C, and prints its prompt `=> `; no `link` answers there.
#[cfg(target_os = "linux")]
mod uboot {
    use std::ffi::{c_char, c_int, c_uint, CStr};
    use std::fs::{File, OpenOptions};
    use std::io::{Read, Write};
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    #[repr(C)]
    struct Termios { iflag: c_uint, oflag: c_uint, cflag: c_uint, lflag: c_uint, line: u8, cc: [u8; 32], ispeed: c_uint, ospeed: c_uint }

    extern "C" {
        fn posix_openpt(flags: c_int) -> c_int;
        fn grantpt(fd: c_int) -> c_int;
        fn unlockpt(fd: c_int) -> c_int;
        fn ptsname_r(fd: c_int, buf: *mut c_char, len: usize) -> c_int;
        fn tcgetattr(fd: c_int, t: *mut Termios) -> c_int;
        fn tcsetattr(fd: c_int, when: c_int, t: *const Termios) -> c_int;
        fn cfmakeraw(t: *mut Termios);
    }

    const O_RDWR_NOCTTY: c_int = 2 | 0o400;

    /// The board's line for the daemon, held open and raw so it never hangs up; each byte the board got, with its time;
    /// its side of the line, for what the test has it print.
    pub struct Board { pub path: String, _held: File, pub got: Arc<Mutex<Vec<(u8, Instant)>>>, out: Mutex<File> }

    impl Board {
        pub fn say(&self, text: &str) { self.out.lock().unwrap().write_all(text.as_bytes()).unwrap(); }
    }

    /// A pseudo-terminal: the board's side, the path the daemon opens, and that side held open and raw.
    pub fn pty() -> (File, String, File) {
        let fd = unsafe { posix_openpt(O_RDWR_NOCTTY) };
        assert!(fd >= 0 && unsafe { grantpt(fd) } == 0 && unsafe { unlockpt(fd) } == 0, "no pseudo-terminal");
        let master = unsafe { File::from_raw_fd(fd) };
        let mut name = [0 as c_char; 128];
        assert_eq!(unsafe { ptsname_r(fd, name.as_mut_ptr(), name.len()) }, 0);
        let path = unsafe { CStr::from_ptr(name.as_ptr()) }.to_string_lossy().into_owned();
        let held = OpenOptions::new().read(true).write(true).custom_flags(0o400).open(&path).unwrap();
        let mut t: Termios = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { tcgetattr(held.as_raw_fd(), &mut t) }, 0);
        unsafe { cfmakeraw(&mut t) };
        assert_eq!(unsafe { tcsetattr(held.as_raw_fd(), 0, &t) }, 0);
        (master, path, held)
    }

    pub fn board() -> Board {
        let (mut master, path, held) = pty();
        let got = Arc::new(Mutex::new(Vec::new()));
        let seen = got.clone();
        let mut out = master.try_clone().unwrap();
        let say = Mutex::new(master.try_clone().unwrap());
        std::thread::spawn(move || {
            let (mut line, mut buf) = (String::new(), [0u8; 256]);
            while let Ok(n) = master.read(&mut buf) {
                if n == 0 { break; }
                for &b in &buf[..n] {
                    seen.lock().unwrap().push((b, Instant::now()));
                    let say = match b {
                        b'\r' | b'\n' => {
                            let answer = match line.as_str() {
                                "" => String::new(),
                                "version" => "U-Boot 2025.10-fake, built for the test\r\n".to_string(),
                                other => format!("Unknown command '{other}' - try 'help'\r\n"),
                            };
                            line.clear();
                            format!("\r\n{answer}=> ")
                        }
                        3 => { line.clear(); "<INTERRUPT>\r\n=> ".to_string() }
                        0x20..=0x7e => { line.push(b as char); (b as char).to_string() }
                        _ => String::new(),
                    };
                    if out.write_all(say.as_bytes()).is_err() { return; }
                }
            }
        });
        Board { path, _held: held, got, out: say }
    }
}

// 800-LNK-0043: a line on which no machine answers takes its input as it is, paced and written once, from the lease's
// holder alone, and a break; while `mindlink serve` answers, a raw write and a break are refused.
#[cfg(target_os = "linux")]
#[test]
fn a_line_without_link_as_a_console() {
    let d = std::env::temp_dir().join(format!("effector485-uboot-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    for sub in ["srv", "state", "state2", "state3"] { std::fs::create_dir_all(d.join(sub)).unwrap(); }
    let board = uboot::board();
    let (_daemon, at) = daemon(&board.path, &d.join("state"));
    let input = "/api/v1/console/input";

    // Nobody answers the link: the line is in console mode.
    assert!(raw(&at, &format!("GET /api/v1/endpoints HTTP/1.1\r\nHost: {at}")).1.contains("\"online\":false,\"mode\":\"console\""));
    assert!(raw(&at, &format!("GET /api/v1/console?agent_id=link HTTP/1.1\r\nHost: {at}")).1.contains("\"mode\":\"console\""));

    // Ctrl-C clears what the daemon's hellos left at the prompt; `version`, sent twice under one number, runs once.
    let (head, body) = post(&at, input, r#"{"agent_id":"link","seq":1,"data":"Aw=="}"#);
    assert!(head.starts_with("HTTP/1.1 200") && body.contains("\"written\":true") && body.contains("\"mode\":\"console\""), "{head} {body}");
    assert!(console_until(&at, 0, "<INTERRUPT>").contains("<INTERRUPT>"));
    assert!(post(&at, input, r#"{"seq":2,"text":"version\r"}"#).1.contains("\"written\":true"));
    assert!(post(&at, input, r#"{"seq":2,"text":"version\r"}"#).1.contains("\"written\":false"));
    assert!(post(&at, input, r#"{"seq":3,"text":"x","pace_ms":1001}"#).0.starts_with("HTTP/1.1 400"));
    let body = console_until(&at, 0, "built for the test\\r\\n=> ");
    assert!(body.contains("version\\r\\nU-Boot 2025.10-fake, built for the test\\r\\n=> "), "{body}");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(console_until(&at, 0, "built for the test").matches("built for the test").count(), 1);
    // The board got the line after Ctrl-C, a character every 20 ms, and nothing of the daemon's since.
    let got = board.got.lock().unwrap().clone();
    let after = got.iter().rposition(|&(b, _)| b == 3).unwrap() + 1;
    let typed: Vec<u8> = got[after..].iter().map(|&(b, _)| b).collect();
    assert_eq!(typed, b"version\r", "{:?}", String::from_utf8_lossy(&typed));
    let span = got[got.len() - 1].1 - got[after].1;
    assert!(span >= std::time::Duration::from_millis(7 * 15), "{span:?}");

    // A lease: the line takes its holder's input and break alone.
    let lease = e485(&at, &["reserve", "--minutes", "5", "--owner", "TEST", "--reason", "test: U-Boot's prompt"]).1;
    let (session, pin) = lease.lines().next().unwrap().split_once(':').unwrap();
    let held = format!("X-Effector-Reservation-Session: {session}\r\nX-Effector-Reservation-Pin: {pin}\r\n");
    let (head, body) = send(&at, "POST", input, "", r#"{"seq":4,"text":"\r"}"#);
    assert!(head.starts_with("HTTP/1.1 409") && body.contains("\"code\":\"reservation_not_held\"") && body.contains("takes the holder's input only"), "{head} {body}");
    let (head, body) = send(&at, "POST", input, &held, r#"{"seq":4,"text":"\r"}"#);
    assert!(head.starts_with("HTTP/1.1 200") && body.contains("\"written\":true"), "{head} {body}");
    let brk = "/api/v1/console/break";
    assert!(send(&at, "POST", brk, "", r#"{"ms":100}"#).0.starts_with("HTTP/1.1 409"));
    assert!(send(&at, "POST", brk, &held, r#"{"ms":5}"#).0.starts_with("HTTP/1.1 400"));
    let (head, body) = send(&at, "POST", brk, &held, r#"{"ms":100}"#);
    assert!(head.starts_with("HTTP/1.1 200") && body.contains("\"sent\":true") && body.contains("\"ms\":100"), "{head} {body}");
    assert!(e485(&at, &["release", lease.lines().next().unwrap()]).0 == 0);

    // `mindlink serve` answers: the line is the link's, and a break is refused.
    let (_serve, line) = start(MINDLINK, &["pty", "serve", d.join("srv").to_str().unwrap()]);
    let pty = line.split_whitespace().nth(1).unwrap().to_string();
    let (_daemon2, at2) = daemon(&pty, &d.join("state2"));
    let mut endpoints = String::new();
    for _ in 0..100 {
        endpoints = e485(&at2, &["endpoints"]).1;
        if endpoints.contains("\"online\":true") { break; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(endpoints.contains("\"online\":true,\"mode\":\"link\""), "{endpoints}");
    let (head, body) = post(&at2, brk, "{}");
    assert!(head.starts_with("HTTP/1.1 409") && body.contains("\"code\":\"link_mode\"") && body.contains("the link's frames share this line"), "{head} {body}");

    // Two machines on a cable, one answering: `line` takes no raw input. With none answering, it does, and a TCP line
    // has no break.
    let hub = common::hub();
    let _one = common::serve(&hub, &d.join("srv"), Some(1));
    let (_daemon3, first) = start(EFFECTOR, &["daemon", &format!("tcp:{hub}"), "--addresses", "1,2", "--listen", "127.0.0.1:0", "--state", d.join("state3").to_str().unwrap()]);
    let at3 = first.split_whitespace().nth(3).unwrap().trim_end_matches(',').to_string();
    for _ in 0..100 {
        if e485(&at3, &["endpoints"]).1.contains("\"online\":true") { break; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let (head, body) = post(&at3, input, r#"{"agent_id":"line","seq":1,"text":"boot\r"}"#);
    assert!(head.starts_with("HTTP/1.1 409") && body.contains("link-1 answers the link"), "{head} {body}");
    assert!(post(&at3, brk, r#"{"agent_id":"line"}"#).1.contains("\"code\":\"link_mode\""));
    assert!(raw(&at3, &format!("GET /api/v1/console?agent_id=line HTTP/1.1\r\nHost: {at3}")).1.contains("\"mode\":\"link\""));
    let empty = common::hub();
    std::fs::create_dir_all(d.join("state4")).unwrap();
    let (_daemon4, first) = start(EFFECTOR, &["daemon", &format!("tcp:{empty}"), "--addresses", "1,2", "--listen", "127.0.0.1:0", "--state", d.join("state4").to_str().unwrap()]);
    let at4 = first.split_whitespace().nth(3).unwrap().trim_end_matches(',').to_string();
    let (head, body) = post(&at4, input, r#"{"agent_id":"line","seq":1,"text":"boot\r"}"#);
    assert!(head.starts_with("HTTP/1.1 200") && body.contains("\"written\":true") && body.contains("\"mode\":\"console\""), "{head} {body}");
    let (head, body) = post(&at4, brk, r#"{"agent_id":"line"}"#);
    assert!(head.starts_with("HTTP/1.1 409") && body.contains("\"code\":\"unsupported\""), "{head} {body}");
    assert!(post(&at4, brk, r#"{"agent_id":"link-1"}"#).0.starts_with("HTTP/1.1 400"));
    std::fs::remove_dir_all(&d).ok();
}

// 800-LNK-0043: while the line prints, as U-Boot's countdown does each second, no hello reaches it; once it has been
// quiet for 3 s, one does within a round.
#[cfg(target_os = "linux")]
#[test]
fn no_hello_while_the_line_prints() {
    use std::time::{Duration, Instant};
    let d = std::env::temp_dir().join(format!("effector485-quiet-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(d.join("state")).unwrap();
    let board = uboot::board();
    let (_daemon, at) = daemon(&board.path, &d.join("state"));
    let got = || board.got.lock().unwrap().len();
    let wait = |until: Duration, done: &dyn Fn() -> bool| { let start = Instant::now(); while !done() && start.elapsed() < until { std::thread::sleep(Duration::from_millis(20)); } };

    // The first hello, on a quiet line, then the countdown: a line every 500 ms for 5 s, and no frame meanwhile.
    wait(Duration::from_secs(10), &|| got() > 0);
    std::thread::sleep(Duration::from_millis(200));
    let before = got();
    assert!(before > 0, "no hello on a quiet line");
    let mut last = Instant::now();
    for left in (1..=10).rev() {
        board.say(&format!("\rHit any key to stop autoboot: {left:2} "));
        last = Instant::now();
        std::thread::sleep(Duration::from_millis(500));
    }
    assert_eq!(got(), before, "a frame reached the board while it printed");
    let endpoints = raw(&at, &format!("GET /api/v1/endpoints HTTP/1.1\r\nHost: {at}")).1;
    assert!(endpoints.contains("\"hello_held\":\"printing\""), "{endpoints}");
    assert!(console_until(&at, 0, "autoboot:  1").contains("autoboot:  1"));

    // Quiet: no hello before 3 s, and one within 3 s and a round of about 3.6 s.
    wait(Duration::from_millis(2500).saturating_sub(last.elapsed()), &|| got() > before);
    assert_eq!(got(), before, "a hello {:?} after the last line", last.elapsed());
    wait(Duration::from_millis(3000 + 3600 + 1000), &|| got() > before);
    assert!(got() > before, "no hello {:?} after the line went quiet", last.elapsed());
    std::fs::remove_dir_all(&d).ok();
}

/// A stand-in board for 100004-LNK-0052 on a pseudo-terminal, its console UART the link's line. Its `link` answers HELLO,
/// naming its boot, POLL, with its uptime or empty as a slave from before the additions of 2026-11-29, and REBOOT; it
/// refuses MKDIR with READ_ONLY. It starts programs of four names, numbered from 1 in each boot, the worst case
/// for a stale STOP (000-LNK-0065; MIND Core's `link` starts elsewhere at each boot): `quick` prints its boot and ends, `sleeper` runs until stopped, `guarded` and `unstoppable` run
/// for 3 s and refuse STOP with DENIED and UNSUPPORTED. A line for its shell, `wait <ms>`, holds it silent for that long
/// once its answer is out, as MIND Core's `link` did before 000-LNK-0069 (000-LNK-0066); `work <ms>` takes as long, and
/// it answers meanwhile. A quick restart prints nothing and answers again at once; another restart, asked or its own, prints a firmware's lines with their pauses: the
/// kernel's, the SPL's, U-Boot's countdown, which `stop` typed in it stops at a prompt that takes `boot`, and the loader's
/// window; then it answers again. Each byte it gets is kept with its time and the stage it came in.
#[cfg(target_os = "linux")]
mod standin {
    use linkproto::app::{EXIT_UNKNOWN, RUN_ENDED, RUN_RUNNING, RUN_STOPPED};
    use linkproto::endpoint::{channel, code, kind};
    use linkproto::{Line, Service, Slave};
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    extern "C" { fn fcntl(fd: i32, cmd: i32, ...) -> i32; }

    /// A restart asked by REBOOT, one of its own that its kernel's lines begin, one silent until the next frame, or one
    /// that prints nothing and answers at once.
    #[derive(Clone, Copy, PartialEq)]
    pub enum Restart { Asked, Own, Silent, Quick }

    /// Each byte got with its time and stage, each text printed with its time, the boots, the restart to make, the POLLs
    /// answered, whether POLL gives the uptime, and each RUN and STOP with its boot.
    #[derive(Default)]
    pub struct Log { got: Vec<(u8, Instant, &'static str)>, said: Vec<(Instant, String)>, boots: u32, restart: Option<Restart>, stage: &'static str,
                     polls: u32, uptime: bool, asked: Vec<String> }

    pub struct Board { pub path: String, _held: File, log: Arc<Mutex<Log>> }

    impl Board {
        pub fn restart(&self, how: Restart) { self.log.lock().unwrap().restart = Some(how); }
        pub fn polls(&self) -> u32 { self.log.lock().unwrap().polls }
        /// The RUNs and STOPs it got, in order: "boot 2: STOP 1".
        pub fn asked(&self) -> Vec<String> { self.log.lock().unwrap().asked.clone() }
        /// When it last printed a text holding `text`.
        pub fn said(&self, text: &str) -> Option<Instant> { self.log.lock().unwrap().said.iter().rev().find(|(_, t)| t.contains(text)).map(|&(at, _)| at) }
        /// The bytes it got since `from`, but in `link` and in a reset's first moment, when nothing listens.
        pub fn heard(&self, from: Instant) -> Vec<(u8, &'static str)> {
            self.log.lock().unwrap().got.iter().filter(|&&(_, at, stage)| at >= from && stage != "link" && stage != "reset").map(|&(b, _, s)| (b, s)).collect()
        }
        /// When it next got a byte after `from`.
        pub fn heard_at(&self, from: Instant) -> Option<Instant> { self.log.lock().unwrap().got.iter().find(|&&(_, at, _)| at > from).map(|&(_, at, _)| at) }
        /// The times of the bytes it got in `stage`, since `from`.
        pub fn heard_in(&self, stage: &str, from: Instant) -> Vec<(u8, Instant)> {
            self.log.lock().unwrap().got.iter().filter(|&&(_, at, s)| at >= from && s == stage).map(|&(b, at, _)| (b, at)).collect()
        }
    }

    struct Pty { file: File, start: Instant, log: Arc<Mutex<Log>> }

    impl Line for Pty {
        fn write(&mut self, bytes: &[u8]) -> bool { self.file.write_all(bytes).is_ok() }
        fn read(&mut self, out: &mut [u8], timeout_ms: u32) -> usize {
            let end = Instant::now() + Duration::from_millis(timeout_ms as u64);
            loop {
                if let Ok(n @ 1..) = self.file.read(out) {
                    let mut log = self.log.lock().unwrap();
                    let (at, stage) = (Instant::now(), log.stage);
                    log.got.extend(out[..n].iter().map(|&b| (b, at, stage)));
                    return n;
                }
                if Instant::now() >= end { return 0; }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        fn now_ms(&mut self) -> u64 { self.start.elapsed().as_millis() as u64 }
    }

    impl Pty {
        fn say(&mut self, text: &str) {
            self.log.lock().unwrap().said.push((Instant::now(), text.to_string()));
            self.file.write_all(text.as_bytes()).unwrap();
        }
        fn stage(&mut self, stage: &'static str) { self.log.lock().unwrap().stage = stage; }
        /// What came in `ms` of `stage`.
        fn wait(&mut self, stage: &'static str, ms: u64) -> Vec<u8> {
            self.stage(stage);
            let (end, mut got, mut buf) = (Instant::now() + Duration::from_millis(ms), Vec::new(), [0u8; 256]);
            while let Some(left) = end.checked_duration_since(Instant::now()).filter(|l| !l.is_zero()) {
                let n = self.read(&mut buf, left.as_millis().max(1) as u32);
                got.extend_from_slice(&buf[..n]);
            }
            got
        }
    }

    /// The board's `link`: HELLO with the boot's number, POLL with the ms since the boot began, and REBOOT, which restarts
    /// it once its answer is out.
    struct Link { log: Arc<Mutex<Log>>, boot: u32, at: Instant, runs: Vec<Run>, shell: Option<Duration> }

    /// A program it started: its name, since when, and whether it was stopped.
    struct Run { name: String, at: Instant, stopped: bool }

    impl Link {
        fn run(&mut self, p: &[u8]) -> Option<&mut Run> {
            let id = u32::from_le_bytes(p.get(..4)?.try_into().ok()?);
            self.runs.get_mut(id.checked_sub(1)? as usize)
        }
    }

    impl Service for Link {
        fn handle(&mut self, ch: u8, k: u8, p: &[u8], reply: &mut [u8]) -> Result<usize, u8> {
            match (ch, k) {
                (channel::CONTROL, kind::HELLO) => {
                    let name = format!("stand-in board, boot {}", self.boot);
                    reply[..4].copy_from_slice(&[1, 1, 0, 4]);
                    reply[4..4 + name.len()].copy_from_slice(name.as_bytes());
                    Ok(4 + name.len())
                }
                (channel::CONTROL, kind::POLL) => {
                    let mut log = self.log.lock().unwrap();
                    log.polls += 1;
                    if !log.uptime { return Ok(0); }
                    reply[..8].copy_from_slice(&(self.at.elapsed().as_millis() as u64).to_le_bytes());
                    Ok(8)
                }
                (channel::CONTROL, kind::REBOOT) => { self.log.lock().unwrap().restart = Some(Restart::Asked); Ok(0) }
                // Its card is read-only, as the boards' are (100004-LNK-0053).
                (channel::FILES, kind::MKDIR) => Err(code::READ_ONLY),
                (channel::PROGRAMS, kind::RUN) => {
                    let name = String::from_utf8_lossy(&p[1..1 + p[0] as usize]).into_owned();
                    let id = self.runs.len() as u32 + 1;
                    self.log.lock().unwrap().asked.push(format!("boot {}: RUN {id} {name}", self.boot));
                    self.runs.push(Run { name, at: Instant::now(), stopped: false });
                    reply[..4].copy_from_slice(&id.to_le_bytes());
                    reply[4..12].copy_from_slice(&(id as u64 + 40).to_le_bytes());
                    Ok(12)
                }
                (channel::PROGRAMS, kind::COMMAND) => {
                    let line = String::from_utf8_lossy(p).into_owned();
                    let id = self.runs.len() as u32 + 1;
                    self.log.lock().unwrap().asked.push(format!("boot {}: COMMAND {id} {line}", self.boot));
                    self.shell = line.strip_prefix("wait ").map(|ms| Duration::from_millis(ms.parse().unwrap()));
                    self.runs.push(Run { name: if line.starts_with("work ") { line } else { "quick".into() }, at: Instant::now(), stopped: false });
                    reply[..4].copy_from_slice(&id.to_le_bytes());
                    Ok(4)
                }
                (channel::PROGRAMS, kind::OUTPUT) => {
                    let boot = self.boot;
                    let run = self.run(p).ok_or(code::NOT_FOUND)?;
                    let cursor = u64::from_le_bytes(p[4..12].try_into().unwrap());
                    let text = if run.name == "quick" { format!("ran in boot {boot}\n") } else { String::new() };
                    let left = &text.as_bytes()[(cursor as usize).min(text.len())..];
                    let lasts = run.name.strip_prefix("work ").map_or(Duration::from_secs(3), |ms| Duration::from_millis(ms.parse().unwrap()));
                    let ended = run.name == "quick" || (run.name != "sleeper" && run.at.elapsed() > lasts);
                    reply[0] = if run.stopped { RUN_STOPPED } else if ended { RUN_ENDED } else { RUN_RUNNING };
                    reply[1..5].copy_from_slice(&if ended { 0 } else { EXIT_UNKNOWN }.to_le_bytes());
                    reply[5..13].copy_from_slice(&cursor.to_le_bytes());
                    reply[13..13 + left.len()].copy_from_slice(left);
                    Ok(13 + left.len())
                }
                (channel::PROGRAMS, kind::STOP) => {
                    self.log.lock().unwrap().asked.push(format!("boot {}: STOP {}", self.boot, u32::from_le_bytes(p[..4].try_into().unwrap())));
                    let run = self.run(p).ok_or(code::NOT_FOUND)?;
                    match run.name.as_str() { "guarded" => Err(code::DENIED), "unstoppable" => Err(code::UNSUPPORTED), _ => { run.stopped = true; Ok(0) } }
                }
                _ => Err(code::UNSUPPORTED),
            }
        }
    }

    pub fn board(uptime: bool) -> Board {
        let (master, path, held) = super::uboot::pty();
        // F_SETFL O_NONBLOCK: a read gives what is there.
        unsafe { fcntl(master.as_raw_fd(), 4, fcntl(master.as_raw_fd(), 3) | 0o4000) };
        let log = Arc::new(Mutex::new(Log { stage: "link", uptime, ..Default::default() }));
        let mut pty = Pty { file: master, start: Instant::now(), log: log.clone() };
        let shared = log.clone();
        std::thread::spawn(move || loop {
            let boot = { let mut l = shared.lock().unwrap(); l.boots += 1; l.stage = "link"; l.boots };
            let mut slave = Slave::new(pty);
            let mut service = Link { log: shared.clone(), boot, at: Instant::now(), runs: Vec::new(), shell: None };
            let how = loop {
                if slave.serve(&mut service, 20).is_err() { return; }
                let quiet = service.shell.take().map(|t| Instant::now() + t);
                while quiet.is_some_and(|t| Instant::now() < t) && shared.lock().unwrap().restart.is_none() { std::thread::sleep(Duration::from_millis(5)); }
                if let Some(how) = shared.lock().unwrap().restart.take() { break how; }
            };
            pty = slave.line;
            if how != Restart::Quick { firmware(&mut pty, how); }
        });
        Board { path, _held: held, log }
    }

    /// A restart's lines: the kernel's (or, silent, none until the next frame and the SPL's while its answer is due),
    /// the SPL's, U-Boot's and its countdown (a prompt when `stop` was typed in it, until `boot`), the loader's window
    /// and the boot's last lines. Then `link` answers again.
    fn firmware(p: &mut Pty, how: Restart) {
        if how == Restart::Silent {
            p.stage("silent");
            let (end, mut buf) = (Instant::now() + Duration::from_secs(10), [0u8; 256]);
            while Instant::now() < end && p.read(&mut buf, 100) == 0 {}
            p.wait("silent", 300);
        } else {
            p.wait("reset", 200);
            p.say("MIND CORE KERNEL: init (PID 1) ASKED TO RESTART THE MACHINE\r\nMIND CORE KERNEL: REBOOT VIA PSCI SYSTEM_RESET\r\n");
            p.wait("firmware", 300);
        }
        p.say("\r\nU-Boot SPL 2026.10 (a stand-in)\r\nTrying to boot from MMC1\r\n");
        p.wait("firmware", 500);
        p.say("U-Boot 2026.10 (a stand-in)\r\nAutoboot in 2 s: type stop for the U-Boot prompt\r\n");
        let typed = p.wait("countdown", 2000);
        if typed.windows(4).any(|w| w == b"stop") {
            p.say("\r\n=> ");
            p.stage("prompt");
            let (end, mut line, mut buf) = (Instant::now() + Duration::from_secs(20), Vec::new(), [0u8; 64]);
            'prompt: while Instant::now() < end {
                let n = p.read(&mut buf, 100);
                for &b in &buf[..n] {
                    if b != b'\r' { line.push(b); p.say(&(b as char).to_string()); continue; }
                    if line == b"boot" { break 'prompt; }
                    p.say(&format!("\r\nUnknown command '{}'\r\n=> ", String::from_utf8_lossy(&line)));
                    line.clear();
                }
            }
            p.say("\r\nScanning mmc 0:1...\r\n");
        }
        p.say("MIND CORE BOOT: ESC OR S WITHIN 1 S: A SAFE START, data/services.txt IGNORED\r\n");
        p.wait("loader", 1000);
        p.say("MIND CORE KERNEL: INIT STARTED\r\n[INIT] usb_serial NOT STARTED: LINK.CONF SAYS `uart`\r\n");
    }
}

/// The endpoints' answer once it holds `want`, or after `secs`: whether it did, when, and the answer.
fn endpoints_until(at: &str, want: &str, secs: u64) -> (bool, std::time::Instant, String) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    loop {
        let body = raw(at, &format!("GET /api/v1/endpoints HTTP/1.1\r\nHost: {at}")).1;
        if body.contains(want) || std::time::Instant::now() > end { return (body.contains(want), std::time::Instant::now(), body); }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// When the console's text from `from` first held `want`, read every 20 ms for at most `secs`.
fn console_seen(at: &str, from: u64, want: &str, secs: u64) -> Option<std::time::Instant> {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    while std::time::Instant::now() < end {
        let body = raw(at, &format!("GET /api/v1/console?agent_id=link&from={from}&max_bytes=1048576 HTTP/1.1\r\nHost: {at}")).1;
        if body.contains(want) { return Some(std::time::Instant::now()); }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    None
}

/// Where the console's text ends now.
fn console_next(at: &str) -> u64 {
    let body = raw(at, &format!("GET /api/v1/console?agent_id=link&from={}&max_bytes=1 HTTP/1.1\r\nHost: {at}", u64::MAX)).1;
    body.split("\"next\":").nth(1).unwrap().split(',').next().unwrap().parse().unwrap()
}

// 100004-LNK-0052: a board whose console UART is the link's line restarts, asked, by itself with its kernel's lines, and
// silent until a frame comes. The daemon notices each at once, shows the firmware's lines as they come, sends nothing
// into the firmware but the one frame whose answer was due, and finds the board again by itself; `stop` typed in U-Boot's
// countdown reaches its prompt, and `boot` boots.
#[cfg(target_os = "linux")]
#[test]
fn a_board_that_restarts() {
    use std::time::{Duration, Instant};
    let d = std::env::temp_dir().join(format!("effector485-restart-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(d.join("state")).unwrap();
    let board = standin::board(true);
    // A try waits 3 s, so a line printed while an answer is due is seen to be shown before the try ends.
    let (_daemon, first) = start(EFFECTOR, &["daemon", &board.path, "--timeout", "3000", "--listen", "127.0.0.1:0", "--state", d.join("state").to_str().unwrap()]);
    let at = first.split_whitespace().nth(3).unwrap().trim_end_matches(',').to_string();
    assert!(endpoints_until(&at, "boot 1, protocol 1", 10).0);

    // Asked: offline at its answer; its countdown shown as it comes; nothing sent into its firmware; found by itself.
    let from = console_next(&at);
    let (code, out) = e485(&at, &["submit", "reboot", "--key", "restart-1", "--reason", "test: a reboot", "--wait"]);
    assert_eq!(code, 0, "{out}");
    let answered = Instant::now();
    let (off, _, ep) = endpoints_until(&at, "\"online\":false", 1);
    assert!(off && ep.contains("\"mode\":\"console\"") && ep.contains("restarts, as asked"), "{ep}");
    let seen = console_seen(&at, from, "type stop for the U-Boot prompt", 10).expect("no countdown");
    let said = board.said("Autoboot in 2 s").unwrap();
    assert!(seen.duration_since(said) < Duration::from_millis(500), "the countdown shown {:?} after it came", seen.duration_since(said));
    assert!(endpoints_until(&at, "boot 2, protocol 1", 15).0);
    let last = board.said("usb_serial NOT STARTED").unwrap();
    let hello = board.heard_at(last).unwrap();
    assert!(hello.duration_since(last) >= Duration::from_millis(2900), "a hello {:?} after the boot's last line", hello.duration_since(last));
    assert!(board.heard(answered).is_empty(), "sent into the firmware: {:?}", board.heard(answered));

    // Its own restart, its kernel's lines first: offline within a moment of them; nothing sent; found again.
    let from = console_next(&at);
    board.restart(standin::Restart::Own);
    let (off, when, ep) = endpoints_until(&at, "\"online\":false", 3);
    let lines = board.said("ASKED TO RESTART").unwrap();
    assert!(off && ep.contains("the line prints outside frames"), "{ep}");
    assert!(when.duration_since(lines) < Duration::from_millis(1000), "offline {:?} after the kernel's lines", when.duration_since(lines));
    assert!(console_seen(&at, from, "U-Boot SPL", 5).is_some());
    assert!(endpoints_until(&at, "boot 3, protocol 1", 15).0);
    assert!(board.heard(lines).is_empty(), "sent into the firmware: {:?}", board.heard(lines));

    // Silent until the next frame, a POLL, then the SPL's line while its answer is due: shown before the try ends, and the
    // POLL not sent again.
    let (from, quiet) = (console_next(&at), Instant::now());
    board.restart(standin::Restart::Silent);
    let seen = console_seen(&at, from, "U-Boot SPL", 10).expect("no SPL");
    let said = board.said("U-Boot SPL").unwrap();
    assert!(seen.duration_since(said) < Duration::from_millis(1000), "the SPL's line shown {:?} after it came", seen.duration_since(said));
    let (off, _, ep) = endpoints_until(&at, "\"online\":false", 5);
    assert!(off && ep.contains("where an answer was due"), "{ep}");
    let poll = board.heard_in("silent", quiet);
    assert!(poll.iter().filter(|&&(b, _)| b == 0).count() == 2 && poll.iter().all(|&(_, t)| t < said), "the silence heard {poll:?}");
    assert!(endpoints_until(&at, "boot 4, protocol 1", 15).0);
    assert!(board.heard(said).is_empty(), "sent into the firmware: {:?}", board.heard(said));

    // Asked again, and `stop` typed in the countdown: the prompt, then `boot`; the board got only what was typed.
    let from = console_next(&at);
    let (code, out) = e485(&at, &["submit", "reboot", "--key", "restart-2", "--reason", "test: to U-Boot's prompt", "--wait"]);
    assert_eq!(code, 0, "{out}");
    let answered = Instant::now();
    assert!(console_seen(&at, from, "type stop", 10).is_some());
    let input = "/api/v1/console/input";
    let (head, body) = post(&at, input, r#"{"seq":1,"text":"stop","pace_ms":20}"#);
    assert!(head.starts_with("HTTP/1.1 200") && body.contains("\"written\":true") && body.contains("\"mode\":\"console\""), "{head} {body}");
    assert!(console_seen(&at, from, "\\r\\n=> ", 5).is_some(), "no prompt");
    assert!(post(&at, input, r#"{"seq":2,"text":"boot\r","pace_ms":20}"#).1.contains("\"written\":true"));
    assert!(console_seen(&at, from, "INIT STARTED", 10).is_some());
    let typed: Vec<u8> = board.heard(answered).iter().map(|&(b, _)| b).collect();
    assert_eq!(typed, b"stopboot\r", "{:?}", String::from_utf8_lossy(&typed));
    std::fs::remove_dir_all(&d).ok();
}

/// A daemon whose log goes to `log`; its address.
fn logged_daemon(line: &str, state: &Path, log: &Path) -> (Kill, String) {
    let mut child = Command::new(EFFECTOR).args(["daemon", line, "--listen", "127.0.0.1:0", "--state", state.to_str().unwrap()])
        .stdout(Stdio::piped()).stderr(std::fs::File::create(log).unwrap()).spawn().unwrap();
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut first).unwrap();
    (Kill(child), first.split_whitespace().nth(3).unwrap().trim_end_matches(',').to_string())
}

// 100004-LNK-0052, the additions of 2026-11-29: a restart that prints nothing and answers at once, as a machine on RS-485
// may, is told by the uptime POLL gives. Lower than the last, the machine is taken as gone and said hello to again. A
// slave from before answers POLL empty: no restart is judged by it, and the machine stays online.
#[cfg(target_os = "linux")]
#[test]
fn a_restart_told_by_the_uptime() {
    use std::time::{Duration, Instant};
    let d = std::env::temp_dir().join(format!("effector485-uptime-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    for sub in ["new", "old"] { std::fs::create_dir_all(d.join(sub)).unwrap(); }
    let polls = |board: &standin::Board, n: u32| {
        let end = Instant::now() + Duration::from_secs(15);
        while board.polls() < n && Instant::now() < end { std::thread::sleep(Duration::from_millis(20)); }
        assert!(board.polls() >= n, "{} POLLs", board.polls());
    };

    let board = standin::board(true);
    let (_daemon, at) = logged_daemon(&board.path, &d.join("new"), &d.join("new.log"));
    assert!(endpoints_until(&at, "boot 1, protocol 1", 10).0);
    polls(&board, 2);
    board.restart(standin::Restart::Quick);
    assert!(endpoints_until(&at, "boot 2, protocol 1", 10).0, "not found again after its restart");
    let said = std::fs::read_to_string(d.join("new.log")).unwrap();
    assert!(said.contains("the other end restarted: its uptime went back from ") && said.matches("boot 2").count() == 1, "{said}");
    // The next POLLs, from the new boot's clock, are no restart.
    let seen = board.polls();
    polls(&board, seen + 2);
    assert_eq!(std::fs::read_to_string(d.join("new.log")).unwrap().matches("uptime went back").count(), 1);

    let old = standin::board(false);
    let (_daemon2, at2) = logged_daemon(&old.path, &d.join("old"), &d.join("old.log"));
    assert!(endpoints_until(&at2, "boot 1, protocol 1", 10).0);
    polls(&old, 2);
    old.restart(standin::Restart::Quick);
    let seen = old.polls();
    polls(&old, seen + 2);
    let (on, _, ep) = endpoints_until(&at2, "\"online\":true", 1);
    assert!(on && ep.contains("boot 1, protocol 1"), "{ep}");
    assert!(!std::fs::read_to_string(d.join("old.log")).unwrap().contains("restarted"));
    std::fs::remove_dir_all(&d).ok();
}

// 000-LNK-0065: runs whose machine restarted. A limit that ran out and a cancel asked while it was away make one STOP
// each, whose NOT_FOUND ends the run as lost, before the next program, which gets the number 1 again in the new boot. The
// line stays usable, the key keeps its result, a restarted daemon starts nothing again. A STOP that works, and one the
// other end refuses, are asked once.
#[cfg(target_os = "linux")]
#[test]
fn a_run_that_a_restart_ended() {
    use std::time::{Duration, Instant};
    let d = std::env::temp_dir().join(format!("effector485-lost-run-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(d.join("state")).unwrap();
    let board = standin::board(true);
    let run = |at: &str, name: &str, key: &str, limit: &str| {
        let (code, out) = e485(at, &["submit", "run", &format!("name={name}"), &format!("timeout_seconds={limit}"), "--key", key, "--reason", "test: a run"]);
        assert_eq!(code, 0, "{out}");
        field(&out, "id").to_string()
    };
    let cancel = |at: &str, id: &str| {
        let (code, out) = e485(at, &["cancel", id, "--key", &format!("cancel-{id}"), "--reason", "test: a cancel"]);
        assert_eq!(code, 0, "{out}");
    };
    // The operation's JSON once it holds `want`.
    let until = |at: &str, id: &str, want: &str, secs: u64| {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            let v = e485(at, &["status", id]).1;
            if v.contains(want) { return v; }
            assert!(Instant::now() < end, "{want} not reached: {v}, asked {:?}", board.asked());
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let (lost, unknown) = ("\"status\":\"lost\"", "no longer knows this run");
    let daemon = daemon(&board.path, &d.join("state"));
    let at = daemon.1.clone();
    assert!(endpoints_until(&at, "boot 1, protocol 1", 10).0);

    let late = run(&at, "sleeper", "late", "3");
    let dropped = run(&at, "sleeper", "dropped", "600");
    for id in [&late, &dropped] { until(&at, id, "\"run\":", 5); }
    board.restart(standin::Restart::Own);
    assert!(endpoints_until(&at, "\"online\":false", 3).0);
    cancel(&at, &dropped);
    let next = run(&at, "quick", "next", "600");
    until(&at, &next, "\"status\":\"completed\"", 20);
    for id in [&late, &dropped] { assert!(until(&at, id, lost, 5).contains(unknown)); }
    assert!(e485(&at, &["output", &next]).1.contains("ran in boot 2"));
    let asked = ["boot 1: RUN 1 sleeper", "boot 1: RUN 2 sleeper", "boot 2: STOP 1", "boot 2: STOP 2", "boot 2: RUN 1 quick"];
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(board.asked(), asked);
    assert!(endpoints_until(&at, "\"online\":true", 1).0);

    // A daemon started again on the same state: the results stay with their keys, and nothing runs again.
    drop(daemon);
    let (_daemon, at) = self::daemon(&board.path, &d.join("state"));
    assert!(endpoints_until(&at, "boot 2, protocol 1", 10).0);
    assert_eq!(run(&at, "sleeper", "late", "3"), late);
    assert_eq!(run(&at, "sleeper", "dropped", "600"), dropped);
    for id in [&late, &dropped] { assert!(until(&at, id, lost, 1).contains(unknown)); }
    assert_eq!(board.asked(), asked);

    // STOP as before: a limit and a cancel that stop, UNSUPPORTED and another refusal noted; each asked once.
    let stops = |n: u32| board.asked().iter().filter(|a| **a == format!("boot 2: STOP {n}")).count();
    let (limited, called) = (run(&at, "sleeper", "limited", "1"), run(&at, "sleeper", "called", "600"));
    until(&at, &called, "\"run\":", 5);
    cancel(&at, &called);
    assert!(until(&at, &limited, "\"status\":\"timeout\"", 5).contains("\"stopped_by\":\"timeout\""));
    assert!(until(&at, &called, "\"status\":\"cancelled\"", 5).contains("\"stopped_by\":\"cancel\""));
    let (old, kept) = (run(&at, "unstoppable", "old", "1"), run(&at, "guarded", "kept", "600"));
    until(&at, &kept, "\"run\":", 5);
    cancel(&at, &kept);
    assert!(until(&at, &old, "\"status\":\"timeout\"", 5).contains("cannot stop programs yet"));
    until(&at, &kept, "\"cancel_error\":\"stopping it was refused: not allowed", 5);
    assert!(until(&at, &kept, "\"status\":\"completed\"", 6).contains("cancel_error"), "it ended by itself");
    for n in 2..=5 { assert_eq!(stops(n), 1 + (n == 2) as usize, "STOP {n}: {:?}", board.asked()); }
    std::fs::remove_dir_all(&d).ok();
}

// 000-LNK-0066: a machine that answers nothing while its shell runs a line, for longer than an exchange lasts. It stays online
// and says busy; what is queued waits and is then done, the line is sent once, and the next call needs no new hello. One
// that answers meanwhile (000-LNK-0069) is read, and what changes it waits all the same. A restart meanwhile is still noticed by its lines, and a machine silent with no shell line is still lost.
#[cfg(target_os = "linux")]
#[test]
fn a_shell_line_that_takes_long() {
    use std::time::{Duration, Instant};
    let d = std::env::temp_dir().join(format!("effector485-shell-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(d.join("state")).unwrap();
    let board = standin::board(true);
    let log = d.join("daemon.log");
    // An exchange that nothing answers lasts 100 + 200 + 400 ms.
    let mut child = Command::new(EFFECTOR).args(["daemon", &board.path, "--timeout", "100", "--tries", "3", "--listen", "127.0.0.1:0", "--state", d.join("state").to_str().unwrap()])
        .stdout(Stdio::piped()).stderr(std::fs::File::create(&log).unwrap()).spawn().unwrap();
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut first).unwrap();
    let _daemon = Kill(child);
    let at = first.split_whitespace().nth(3).unwrap().trim_end_matches(',').to_string();
    assert!(endpoints_until(&at, "boot 1, protocol 1", 10).0);
    let submit = |kind: &str, param: &str, key: &str| {
        let words = ["submit", kind, param, "--key", key, "--reason", "test: a long shell line"];
        let (code, out) = e485(&at, &words.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>());
        assert_eq!(code, 0, "{out}");
        field(&out, "id").to_string()
    };
    let status = |id: &str| e485(&at, &["status", id]).1;

    let began = Instant::now();
    let line = submit("shell", "line=wait 6000", "shell-1");
    let (busy, _, ep) = endpoints_until(&at, "\"busy\":\"its shell runs a line", 4);
    assert!(busy && ep.contains("\"online\":true"), "{ep}");
    let next = submit("run", "name=quick", "run-1");
    while !status(&line).contains("\"status\":\"completed\"") {
        let ep = endpoints_until(&at, "", 0).2;
        assert!(ep.contains("\"online\":true") && ep.contains("\"error\":\"\""), "{ep}");
        assert!(status(&next).contains("\"status\":\"queued\"") || began.elapsed() > Duration::from_secs(5), "{}", status(&next));
        assert!(began.elapsed() < Duration::from_secs(12), "{}", status(&line));
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(began.elapsed() >= Duration::from_secs(6) && status(&line).contains("ran in boot 1"), "{}", status(&line));
    let end = Instant::now() + Duration::from_secs(5);
    while !status(&next).contains("\"status\":\"completed\"") { assert!(Instant::now() < end, "{}", status(&next)); std::thread::sleep(Duration::from_millis(50)); }
    assert!(endpoints_until(&at, "\"busy\":null", 2).0);
    assert_eq!(board.asked(), ["boot 1: COMMAND 1 wait 6000", "boot 1: RUN 2 quick"]);
    let said = std::fs::read_to_string(&log).unwrap();
    assert!(said.matches("stand-in board, boot 1").count() == 1 && !said.contains("no answer"), "{said}");

    // 000-LNK-0069: a machine that answers while its shell works is read meanwhile, and what changes it keeps its place.
    let began = Instant::now();
    let line = submit("shell", "line=work 4000", "shell-3");
    assert!(endpoints_until(&at, "\"busy\":\"its shell runs a line", 4).0);
    let next = submit("run", "name=quick", "run-2");
    let second = submit("shell", "line=work 100", "shell-4");
    let read = submit("hello", "", "hello-1");
    while !status(&read).contains("\"status\":\"completed\"") { assert!(began.elapsed() < Duration::from_secs(3), "{}", status(&read)); std::thread::sleep(Duration::from_millis(50)); }
    for id in [&next, &second] { assert!(status(id).contains("\"status\":\"queued\""), "{}", status(id)); }
    assert!(status(&line).contains("\"status\":\"running\"") && began.elapsed() < Duration::from_secs(4), "{}", status(&line));
    for id in [&line, &next, &second] {
        while !status(id).contains("\"status\":\"completed\"") { assert!(began.elapsed() < Duration::from_secs(12), "{}", status(id)); std::thread::sleep(Duration::from_millis(50)); }
    }
    assert!(endpoints_until(&at, "\"busy\":null", 2).0);
    assert_eq!(board.asked()[2..], ["boot 1: COMMAND 3 work 4000", "boot 1: RUN 4 quick", "boot 1: COMMAND 5 work 100"]);

    // A restart while the shell runs a line: noticed by its lines, and the line is lost with the boot.
    let line = submit("shell", "line=wait 20000", "shell-2");
    assert!(endpoints_until(&at, "\"busy\":\"its shell", 4).0);
    board.restart(standin::Restart::Own);
    let (off, _, ep) = endpoints_until(&at, "\"online\":false", 3);
    assert!(off && ep.contains("\"busy\":null"), "{ep}");
    assert!(endpoints_until(&at, "boot 2, protocol 1", 15).0);
    let end = Instant::now() + Duration::from_secs(5);
    while !status(&line).contains("\"status\":\"lost\"") { assert!(Instant::now() < end, "{}", status(&line)); std::thread::sleep(Duration::from_millis(50)); }

    // Silent with no shell line: lost, as before.
    board.restart(standin::Restart::Silent);
    let (off, _, ep) = endpoints_until(&at, "\"online\":false", 8);
    assert!(off && ep.contains("\"busy\":null"), "{ep}");
    std::fs::remove_dir_all(&d).ok();
}

// 100004-LNK-0053, the additions of 2026-11-29: a change refused READ_ONLY is said in words by mindlink and by effector485.
#[cfg(target_os = "linux")]
#[test]
fn a_read_only_volume_in_words() {
    let d = std::env::temp_dir().join(format!("effector485-readonly-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(d.join("state")).unwrap();
    let board = standin::board(true);
    let out = Command::new(MINDLINK).args(["--tries", "2", &board.path, "mkdir", "x"]).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && said.contains("the other end's volume is read-only (code 10)"), "{said}");
    let (_daemon, at) = daemon(&board.path, &d.join("state"));
    assert!(endpoints_until(&at, "boot 1, protocol 1", 10).0);
    let (code, out) = e485(&at, &["submit", "mkdir", "name=x", "--key", "ro-1", "--reason", "test: a read-only volume", "--wait"]);
    assert!(code == 1 && out.contains("refused: the other end's volume is read-only (code 10)"), "{out}");
    assert!(endpoints_until(&at, "\"online\":true", 1).0, "a refusal is no lost line");
    std::fs::remove_dir_all(&d).ok();
}

// 100004-LNK-0052: what a port gives the moment it opens, held by the adapter or the system from before, is dropped and
// said once in the log; the line counts as printing, so the first hello waits for 3 s of quiet.
#[test]
fn bytes_held_from_before_the_port_opened() {
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    let d = std::env::temp_dir().join(format!("effector485-stale-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(d.join("state")).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let line = listener.local_addr().unwrap().to_string();
    let heard: Arc<Mutex<(Option<Instant>, Vec<Instant>)>> = Arc::default();
    let h = heard.clone();
    std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        h.lock().unwrap().0 = Some(Instant::now());
        s.write_all("MIND CORE KERNEL: A LINE FROM AN HOUR AGO\r\n".repeat(20).as_bytes()).unwrap();
        let mut buf = [0u8; 256];
        while let Ok(n @ 1..) = s.read(&mut buf) { h.lock().unwrap().1.extend(std::iter::repeat_n(Instant::now(), n)); }
    });
    let log = d.join("daemon.log");
    let mut child = Command::new(EFFECTOR).args(["daemon", &format!("tcp:{line}"), "--listen", "127.0.0.1:0", "--state", d.join("state").to_str().unwrap()])
        .stdout(Stdio::piped()).stderr(std::fs::File::create(&log).unwrap()).spawn().unwrap();
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut first).unwrap();
    let _daemon = Kill(child);
    let at = first.split_whitespace().nth(3).unwrap().trim_end_matches(',').to_string();
    let wait = Instant::now() + Duration::from_secs(8);
    while heard.lock().unwrap().1.is_empty() && Instant::now() < wait { std::thread::sleep(Duration::from_millis(20)); }
    let (opened, got) = heard.lock().unwrap().clone();
    let hello = *got.first().expect("no hello");
    let after = hello.duration_since(opened.unwrap());
    assert!(after >= Duration::from_millis(2900) && after < Duration::from_millis(5000), "the first hello {after:?} after the port opened");
    let body = raw(&at, &format!("GET /api/v1/console?agent_id=link HTTP/1.1\r\nHost: {at}")).1;
    assert!(!body.contains("AN HOUR AGO") && body.contains("\"next\":0"), "{body}");
    let said = std::fs::read_to_string(&log).unwrap();
    assert_eq!(said.matches("860 bytes the port held from before it opened were dropped").count(), 1, "{said}");
    std::fs::remove_dir_all(&d).ok();
}
