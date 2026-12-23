//! Host tests of `wifi` (550-APP-0033): the rows a scan makes, the passphrase's rules, SSIDs as bytes, and the screen's
//! keys against the stand-in of idl/wifi.wit 1.0 (wifi/src/station.rs), as the QEMU test runs it with `--demo`; `wifi join`,
//! `status` and `leave` without a screen (wifi/src/headless.rs, 550-APP-0078); the country (wifi.wit 1.1, 550-APP-0082).
#![allow(dead_code)]
extern crate alloc;
#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/keys.rs"]
mod keys;
#[path = "../libmind/src/util.rs"]
mod util;
#[path = "../libmind/src/tui/mod.rs"]
mod tui;
#[path = "../wifi/src/station.rs"]
mod station;
#[path = "../wifi/src/view.rs"]
mod view;
#[path = "../wifi/src/headless.rs"]
mod headless;
#[path = "../wifi/src/countries.rs"]
mod countries;
use keys::Key;
use station::*;
use view::*;

fn key(code: u16) -> Key { Key(keys::event(code, 0, 0)) }
fn char_key(c: char) -> Key { Key(keys::event(0, c as u32, 0)) }
fn typed(w: &mut Wifi, s: &mut dyn Station, text: &str) { for c in text.chars() { w.key(char_key(c), s, |_| {}); } }

fn screen(w: &Wifi) -> Vec<String> {
    let mut cells = vec![tui::Cell::BLANK; 100 * 30];
    let mut grid = tui::Grid::new(&mut cells, 100, 30);
    w.draw(&mut grid, &tui::DARK);
    (0..30).map(|y| (0..100).map(|x| grid.get(x, y).ch).collect::<String>()).collect()
}

#[test]
fn a_scan_makes_a_row_a_name_the_strongest_first() {
    let found = Demo::new().scan().unwrap();
    let rows = rows(&found);
    let names: Vec<String> = rows.iter().map(|r| shown(&r.ssid)).collect();
    // MIND-Lab's two access points are one row with the stronger's signal; the hidden network last.
    assert_eq!(names, ["MIND-Lab", "Home", "Cafe guests", "Office", "Caf\\xE9 TKIP", "Old router", "Neighbour", "Far away", ""]);
    assert_eq!((rows[0].weakness, rows[0].channel, rows[0].points), (48, 6, 2));
    assert!(rows[1].remembered && !rows[0].remembered);
    assert_eq!([48, 60, 71, 80, 88, 92, 0].map(bars), [4, 3, 2, 1, 0, 0, 0], "0: unknown");
    // An unknown signal goes after every known one.
    let mut quiet = found.clone();
    quiet[0].weakness = 0;
    quiet[1].weakness = 0;
    assert_eq!(rows_names(&quiet).last().map(String::as_str), Some("MIND-Lab"));
}

fn rows_names(found: &[Network]) -> Vec<String> { rows(found).iter().filter(|r| !r.ssid.is_empty()).map(|r| shown(&r.ssid)).collect() }

#[test]
fn an_ssid_is_bytes_shown_exactly() {
    assert_eq!(shown(b"MIND-Lab"), "MIND-Lab");
    assert_eq!(shown("Кафе".as_bytes()), "Кафе", "UTF-8 as it is");
    assert_eq!(shown(b"Caf\xE9"), "Caf\\xE9", "Latin-1: the byte, not a guess");
    assert_eq!(shown(b"\xC4\xE3\xBA\xC3"), "\\xC4\\xE3\\xBA\\xC3", "GBK");
    assert_eq!(shown(b"a\nb\x00"), "a\\x0Ab\\x00", "control characters");
    assert_eq!(shown(b""), "");
    assert_eq!(mac(0x024D_494E_4401), "02:4D:49:4E:44:01");
    assert_eq!((rate(108), rate(11), rate(0)), ("54".into(), "5.5".into(), "0".into()));
}

#[test]
fn the_passphrase_follows_the_protection() {
    assert!(check(Security::Wpa2, "short").is_err());
    assert!(check(Security::Wpa2, "correct horse").is_ok());
    assert!(check(Security::Wpa2, &"a".repeat(63)).is_ok());
    assert!(check(Security::Wpa2, &"a".repeat(64)).is_ok(), "64 hexadecimal digits: the PSK itself");
    assert!(check(Security::Wpa2, &"g".repeat(64)).is_err());
    assert!(check(Security::Wpa2, "пароль-пароль").is_err(), "printable ASCII only");
    assert!(check(Security::Open, "").is_ok());
    // wifi.wit 1.0: the station joins open and WPA2 networks only.
    for other in [Security::Wep, Security::Wpa3, Security::Enterprise, Security::Other] { assert!(check(other, "anything at all").is_err(), "{:?}", other); }
    assert!(Refusal::NotFound.text().contains("r scans again"));
}

#[test]
fn a_window_is_not_titled_wifi_twice() {
    // wm's title bar names the program: in a window the frame names only the demo (the maintainer's report, 2026-10-21).
    let mut demo = Demo::new();
    let mut w = Wifi::new(false);
    w.refresh(&mut demo);
    assert!(screen(&w)[0].contains(" wifi "), "on a screen of its own");
    w.windowed = true;
    assert!(!screen(&w)[0].contains("wifi"), "{}", screen(&w)[0]);
    let mut shown = Wifi::new(true);
    shown.windowed = true;
    shown.refresh(&mut demo);
    assert!(screen(&shown)[0].contains("DEMO") && !screen(&shown)[0].contains("wifi"), "{}", screen(&shown)[0]);
}

#[test]
fn a_protected_network_is_joined_with_its_passphrase_unseen() {
    let mut demo = Demo::new();
    let mut w = Wifi::new(true);
    w.refresh(&mut demo);
    assert!(screen(&w)[0].contains("DEMO"));
    assert!(w.status().starts_with("MODE=LIST ROWS=9 AT=MIND-Lab LINK=OFF"), "{}", w.status());
    // Enter opens the masked field. The status line never includes its contents.
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    assert!(w.status().starts_with("MODE=PASSPHRASE MIND-Lab REMEMBER=true"), "{}", w.status());
    typed(&mut w, &mut demo, "short");
    w.key(key(abi::KEY_F1 + 1), &mut demo, |_| {});
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    assert!(matches!(w.mode, Mode::Passphrase { reveal: false, .. }));
    assert!(screen(&w).iter().any(|row| row.contains("8 to 63 characters")), "too short: said, still asking");
    for _ in 0..5 { w.key(key(abi::KEY_BACKSPACE), &mut demo, |_| {}); }
    typed(&mut w, &mut demo, DEMO_PASSPHRASE);
    let shown_now = screen(&w);
    assert!(shown_now.iter().any(|row| row.contains(&"•".repeat(DEMO_PASSPHRASE.len()))), "dots");
    assert!(!shown_now.iter().any(|row| row.contains(DEMO_PASSPHRASE)) && !w.status().contains("horse"));
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    assert!(w.status().contains("LINK=JOINING MIND-Lab"), "{}", w.status());
    w.poll(&mut demo);
    // Joined: the access point, the signal, the channel and the rate; the address is the network stack's.
    assert!(w.status().contains("LINK=JOINED MIND-Lab 02:4D:49:4E:44:01"), "{}", w.status());
    assert_eq!(w.notice, "Joined MIND-Lab");
    let shown_now = screen(&w);
    assert!(shown_now[1].contains("Joined MIND-Lab: -48 dBm, channel 6, 54 Mb/s, access point 02:4D:49:4E:44:01"), "{}", shown_now[1]);
    assert!(shown_now[2].contains("ip shows it"), "{}", shown_now[2]);
    // Remembered now: the row says so; forgetting it leaves the network.
    assert!(w.rows[0].remembered);
    w.key(char_key('f'), &mut demo, |_| {});
    assert!(w.notice.contains("MIND-Lab forgotten") && !w.rows[0].remembered && w.status().contains("LINK=OFF"), "{} / {}", w.notice, w.status());
}

#[test]
fn a_station_that_does_not_remember_joins_without_keeping_the_key() {
    // The station answers `remember` with unsupported when keystore cannot list its networks or keeps 16 others
    // (wifi.wit 1.5): wifi joins without it and says so.
    let mut demo = Demo::new();
    demo.remembers = false;
    let mut w = Wifi::new(true);
    w.refresh(&mut demo);
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    // Remember ticked by default: the box says the key is kept only once joined (100005-APP-0252).
    assert!(screen(&w).iter().any(|row| row.contains("Kept once joined; a wrong password keeps the old key")), "{:?}", screen(&w));
    typed(&mut w, &mut demo, DEMO_PASSPHRASE);
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    assert!(w.status().contains("LINK=JOINING MIND-Lab"), "{} / {}", w.status(), w.notice);
    w.poll(&mut demo);
    assert!(w.status().contains("LINK=JOINED MIND-Lab"), "{}", w.status());
    assert!(w.notice.contains("the passphrase was not kept, since keystore cannot list its networks or keeps 16 others"), "{}", w.notice);
    assert!(!w.rows[0].remembered);
}

#[test]
fn a_wrong_passphrase_an_open_network_and_the_refusals() {
    let mut demo = Demo::new();
    let mut w = Wifi::new(true);
    w.refresh(&mut demo);
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    w.key(key(abi::KEY_TAB), &mut demo, |_| {}); // not remembered
    typed(&mut w, &mut demo, "wrong horse");
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    w.poll(&mut demo);
    assert!(w.status().contains("LINK=FAILED MIND-Lab WrongPassphrase"), "{}", w.status());
    assert!(screen(&w).iter().any(|row| row.contains("the passphrase is wrong")));
    // A remembered network joins without a question; an open one too.
    w.key(key(abi::KEY_DOWN), &mut demo, |_| {});
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    w.poll(&mut demo);
    assert!(w.status().contains("LINK=JOINED Home 02:48:4F:4D:45:03"), "{}", w.status());
    w.key(key(abi::KEY_DOWN), &mut demo, |_| {});
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    w.poll(&mut demo);
    assert!(w.status().contains("LINK=JOINED Cafe guests 02:43:41:46:45:04"), "{}", w.status());
    assert!(screen(&w)[1].contains("5.5 Mb/s"));
    // Enterprise, TKIP, WEP, WPA3 and a hidden network say why they are not joined.
    for (downs, said) in [(1, "802.1X"), (1, "TKIP"), (1, "WEP is broken"), (1, "WPA3"), (2, "hidden network")] {
        for _ in 0..downs { w.key(key(abi::KEY_DOWN), &mut demo, |_| {}); }
        w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
        assert!(w.notice.contains(said), "{}", w.notice);
        assert!(w.status().starts_with("MODE=LIST"));
    }
    // A name that is not UTF-8 is listed by its bytes.
    assert!(screen(&w).iter().any(|row| row.contains("Caf\\xE9 TKIP")));
    // d leaves; Esc in the passphrase goes back to the list; q ends.
    w.key(char_key('d'), &mut demo, |_| {});
    assert!(w.status().contains("LINK=OFF"));
    for _ in 0..9 { w.key(key(abi::KEY_UP), &mut demo, |_| {}); }
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    typed(&mut w, &mut demo, "abc");
    assert!(matches!(w.key(key(abi::KEY_ESC), &mut demo, |_| {}), Flow::Continue) && w.status().starts_with("MODE=LIST"));
    assert!(matches!(w.key(char_key('q'), &mut demo, |_| {}), Flow::Quit));
}

#[test]
fn the_stand_in_answers_as_wifi_wit_says() {
    let mut demo = Demo::new();
    assert_eq!(demo.join(b"Nowhere", "", false), Err(Refusal::NotFound));
    assert_eq!(demo.join(b"Neighbour", "a password", false), Err(Refusal::Unsupported), "WPA3");
    assert_eq!(demo.join(b"MIND-Lab", "", false), Err(Refusal::Invalid), "WPA2 without a passphrase");
    assert_eq!(demo.join(b"MIND-Lab", "short", false), Err(Refusal::Invalid));
    assert_eq!(demo.join(b"Home", "", false), Ok(()), "remembered");
}

#[test]
fn without_a_station_the_screen_says_why() {
    let mut absent = Absent(String::from("no station here"));
    let mut w = Wifi::new(false);
    w.refresh(&mut absent);
    assert_eq!(w.problem.as_deref(), Some("no station here"));
    let shown_now = screen(&w);
    assert!(shown_now.iter().any(|row| row.contains("No Wi-Fi station")) && shown_now.iter().any(|row| row.contains("wifi --demo")));
    assert!(matches!(w.key(key(abi::KEY_ENTER), &mut absent, |_| {}), Flow::Quit));
}

// A clock that moves only when the join pauses.
fn join_with(station: &mut dyn Station, ssid: &[u8], passphrase: &str, remember: bool) -> (u32, String, u64) {
    let clock = std::cell::Cell::new(0u64);
    let (code, line) = headless::join(station, ssid, passphrase, remember, &mut || clock.get(), &mut |ms| clock.set(clock.get() + ms));
    (code, line, clock.get())
}

#[test]
fn the_command_line_without_a_screen() {
    use headless::{parse, Command};
    assert_eq!(parse(""), Ok(None));
    assert_eq!(parse("--demo"), Ok(None));
    assert_eq!(parse("status"), Ok(Some(Command::Status)));
    assert_eq!(parse("--demo leave"), Ok(Some(Command::Leave)));
    assert_eq!(parse("join MIND-TEST --passphrase-file /data/wifijoin.txt"),
               Ok(Some(Command::Join { ssid: b"MIND-TEST".to_vec(), file: Some("/data/wifijoin.txt".into()), remember: false })));
    assert_eq!(parse("join \"Cafe guests\" --remember"), Ok(Some(Command::Join { ssid: b"Cafe guests".to_vec(), file: None, remember: true })));
    assert_eq!(parse("scan"), Ok(Some(Command::Scan)));
    for wrong in ["join", "join --remember", "join A --passphrase-file", "join A --passphrase-file f --passphrase-file g", "join A B", "scan now", "status now"] {
        assert_eq!(parse(wrong), Err(headless::USAGE), "{wrong}");
    }
}

// 550-APP-0117 (for 550-DRV-0042, 0045): `wifi scan` as text, strongest first, the joined one marked, then the count.
#[test]
fn a_scan_without_a_screen_lists_the_networks_strongest_first() {
    let mut demo = Demo::new();
    let (code, text) = headless::networks(&mut demo);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(code, headless::JOINED);
    assert_eq!(lines.len(), 11, "{text}");
    assert_eq!(lines[0], "[WIFI] NETWORK \"MIND-Lab\" 02:4D:49:4E:44:01 CHANNEL 6 -48 DBM WPA2");
    assert_eq!(lines[3], "[WIFI] NETWORK \"Cafe guests\" 02:43:41:46:45:04 CHANNEL 1 -71 DBM OPEN");
    assert_eq!(lines[4], "[WIFI] NETWORK (hidden) 02:48:49:44:45:05 CHANNEL 6 -77 DBM WPA2");
    assert_eq!(lines[6], "[WIFI] NETWORK \"Caf\\xE9 TKIP\" 02:54:4B:49:50:07 CHANNEL 9 -84 DBM OTHER", "a byte that is not UTF-8 shown as join's names show it");
    assert_eq!(lines[10], "[WIFI] SCAN: 10 NETWORKS");
    let levels: Vec<u32> = lines[..10].iter().map(|l| l.split(" -").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap()).collect();
    assert!(levels.windows(2).all(|w| w[0] <= w[1]), "strongest first: {levels:?}");
    // Joined and remembered: marked on its own line, the other MIND-Lab not.
    let _ = join_with(&mut demo, b"MIND-Lab", DEMO_PASSPHRASE, true);
    let (_, text) = headless::networks(&mut demo);
    assert!(text.lines().next().unwrap().ends_with("-48 DBM WPA2 REMEMBERED JOINED"), "{text}");
    let other = text.lines().find(|l| l.contains("02:4D:49:4E:44:02")).unwrap();
    assert!(other.ends_with("-63 DBM WPA2 REMEMBERED"), "the other access point of the network: {other}");
    // No station: 3 and its reason.
    let (code, text) = headless::networks(&mut Absent(String::from("no station client")));
    assert_eq!((code, text.as_str()), (headless::NO_STATION, "[WIFI] NO STATION: no station client"));
}

#[test]
fn the_passphrase_file_names_its_network_first() {
    assert_eq!(headless::passphrase(b"MIND-TEST\nmind test passphrase\n", b"MIND-TEST").as_deref(), Ok("mind test passphrase"));
    assert_eq!(headless::passphrase(b"MIND-TEST\r\nmind test passphrase\r\n", b"MIND-TEST").as_deref(), Ok("mind test passphrase"));
    let other = headless::passphrase(b"Home\nsecret words\n", b"MIND-TEST");
    assert!(other.is_err() && !other.unwrap_err().contains("secret"), "the error never holds the file's lines");
    assert!(headless::passphrase(b"MIND-TEST\n", b"MIND-TEST").is_err());
    assert!(headless::passphrase(b"MIND-TEST\n\xFF\xFE\n", b"MIND-TEST").is_err());
}

#[test]
fn a_join_without_a_screen_reports_its_end_and_never_the_passphrase() {
    let mut demo = Demo::new();
    let (code, line, _) = join_with(&mut demo, b"MIND-Lab", DEMO_PASSPHRASE, false);
    assert_eq!((code, line.as_str()), (headless::JOINED, "[WIFI] JOINED MIND-Lab 02:4D:49:4E:44:01 CHANNEL 6 54 MB/S"));
    assert_eq!(headless::status(&mut demo), (headless::JOINED, String::from("[WIFI] STATUS JOINED MIND-Lab 02:4D:49:4E:44:01 CHANNEL 6 54 MB/S -48 DBM")));
    assert_eq!(headless::leave(&mut demo), (headless::JOINED, String::from("[WIFI] LEFT")));
    assert_eq!(headless::status(&mut demo).1, "[WIFI] STATUS OFF");

    let (code, line, _) = join_with(&mut Demo::new(), b"MIND-Lab", "wrong horse", false);
    assert_eq!(code, headless::REFUSED);
    assert!(line.starts_with("[WIFI] REFUSED MIND-Lab: the passphrase is wrong") && !line.contains("horse"), "{line}");
    // A network no scan hears: three scans, 3 s apart (550-APP-0251), then the refusal.
    let mut demo = Demo::new();
    let (code, line, waited) = join_with(&mut demo, b"Nowhere", DEMO_PASSPHRASE, false);
    assert_eq!((code, line.as_str()), (headless::REFUSED, "[WIFI] THE LAST SCAN DID NOT HEAR Nowhere: SCANNED, 10 ACCESS POINTS, NOT IT\n\
        [WIFI] NOT HEARD YET Nowhere: SCAN 2 OF 3, 10 ACCESS POINTS, NOT IT\n[WIFI] NOT HEARD YET Nowhere: SCAN 3 OF 3, 10 ACCESS POINTS, NOT IT\n\
        [WIFI] REFUSED Nowhere: no network of that name was heard"));
    assert_eq!((demo.scans, waited), (headless::SCANS, 2 * headless::SCAN_GAP_MS));
    // A station that cannot keep the key (wifi.wit 1.5: keystore cannot list its networks or keeps 16 others) is asked again without.
    let mut forgetful = Demo::new();
    forgetful.remembers = false;
    let (code, line, _) = join_with(&mut forgetful, b"MIND-Lab", DEMO_PASSPHRASE, true);
    assert_eq!(code, headless::JOINED);
    assert!(line.ends_with(", NOT REMEMBERED: KEYSTORE CANNOT LIST ITS NETWORKS OR KEEPS 16 OTHERS"), "{line}");
    // No station at all.
    let (code, line, _) = join_with(&mut Absent(String::from("no radio")), b"MIND-Lab", DEMO_PASSPHRASE, false);
    assert_eq!((code, line.as_str()), (headless::NO_STATION, "[WIFI] NO STATION: no radio"));
}

// A station that starts joining and never ends.
struct Stuck;
impl Station for Stuck {
    fn scan(&mut self) -> Result<Vec<Network>, Refusal> { Ok(Vec::new()) }
    fn join(&mut self, _: &[u8], _: &str, _: bool) -> Result<(), Refusal> { Ok(()) }
    fn status(&mut self) -> Result<Link, Refusal> { Ok(Link::Joining { ssid: b"Slow".to_vec() }) }
    fn leave(&mut self) -> Result<(), Refusal> { Ok(()) }
    fn forget(&mut self, _: &[u8]) -> Result<bool, Refusal> { Ok(false) }
}

// The station as it is after a boot (550-APP-0098): it joins only what its last scan heard, and nothing has scanned.
// `late`: it takes the join and fails it in `status`, as the MacBook Pro's did; else it refuses the join.
struct Unscanned { demo: Demo, scanned: bool, late: bool, failed: Option<Vec<u8>> }
impl Station for Unscanned {
    fn scan(&mut self) -> Result<Vec<Network>, Refusal> { self.scanned = true; self.demo.scan() }
    fn join(&mut self, ssid: &[u8], passphrase: &str, remember: bool) -> Result<(), Refusal> {
        if self.scanned { return self.demo.join(ssid, passphrase, remember); }
        if !self.late { return Err(Refusal::NotFound); }
        self.failed = Some(ssid.to_vec());
        Ok(())
    }
    fn status(&mut self) -> Result<Link, Refusal> {
        match &self.failed { Some(ssid) if !self.scanned => Ok(Link::Failed { ssid: ssid.clone(), reason: Reason::NotFound }), _ => self.demo.status() }
    }
    fn leave(&mut self) -> Result<(), Refusal> { self.demo.leave() }
    fn forget(&mut self, ssid: &[u8]) -> Result<bool, Refusal> { self.demo.forget(ssid) }
}

#[test]
fn a_join_before_any_scan_scans_once_then_joins() {
    for late in [false, true] {
        let mut station = Unscanned { demo: Demo::new(), scanned: false, late, failed: None };
        let (code, line, _) = join_with(&mut station, b"Home", "", false);
        assert_eq!((code, line.as_str()), (headless::JOINED, "[WIFI] THE LAST SCAN DID NOT HEAR Home: SCANNED, 10 ACCESS POINTS, IT AMONG THEM\n[WIFI] JOINED Home 02:48:4F:4D:45:03 CHANNEL 1 5.5 MB/S"), "late: {late}");
        assert_eq!(station.demo.scans, 1, "late: {late}");
    }
}

// 550-APP-0251 (MOB's request, 2026-12-19): a passive scan missed the network once or twice, as the A733's aic8800 did.
// `heard_at`: the scan that first hears it; `late`: the join is taken and fails in `status`, else it is refused at once.
struct Missed { demo: Demo, heard_at: usize, late: bool, failed: Option<Vec<u8>> }
impl Station for Missed {
    fn scan(&mut self) -> Result<Vec<Network>, Refusal> {
        let mut heard = self.demo.scan()?;
        if self.demo.scans < self.heard_at { heard.retain(|n| n.ssid != b"Home"); }
        Ok(heard)
    }
    fn join(&mut self, ssid: &[u8], passphrase: &str, remember: bool) -> Result<(), Refusal> {
        if self.demo.scans >= self.heard_at { self.failed = None; return self.demo.join(ssid, passphrase, remember); }
        if !self.late { return Err(Refusal::NotFound); }
        self.failed = Some(ssid.to_vec());
        Ok(())
    }
    fn status(&mut self) -> Result<Link, Refusal> {
        match &self.failed { Some(ssid) => Ok(Link::Failed { ssid: ssid.clone(), reason: Reason::NotFound }), None => self.demo.status() }
    }
    fn leave(&mut self) -> Result<(), Refusal> { self.demo.leave() }
    fn forget(&mut self, ssid: &[u8]) -> Result<bool, Refusal> { self.demo.forget(ssid) }
}

#[test]
fn a_join_scans_again_up_to_three_times_before_it_is_refused() {
    let all = Demo::new().scan().unwrap();
    let without = all.iter().filter(|n| n.ssid != b"Home").count();
    assert!(without < all.len());
    let lines = |n: usize, heard: usize| -> Vec<String> {
        (1..=n).map(|i| {
            let (count, among) = if i >= heard { (all.len(), "IT AMONG THEM") } else { (without, "NOT IT") };
            if i == 1 { format!("[WIFI] THE LAST SCAN DID NOT HEAR Home: SCANNED, {count} ACCESS POINTS, {among}") }
            else { format!("[WIFI] NOT HEARD YET Home: SCAN {i} OF 3, {count} ACCESS POINTS, {among}") }
        }).collect()
    };
    for late in [false, true] {
        for heard_at in 1..=3 {
            let mut station = Missed { demo: Demo::new(), heard_at, late, failed: None };
            let (code, line, waited) = join_with(&mut station, b"Home", "", false);
            let mut want = lines(heard_at, heard_at);
            want.push(String::from("[WIFI] JOINED Home 02:48:4F:4D:45:03 CHANNEL 1 5.5 MB/S"));
            assert_eq!((code, line.lines().collect::<Vec<_>>()), (headless::JOINED, want.iter().map(String::as_str).collect()), "late {late}, heard at {heard_at}");
            assert_eq!(station.demo.scans, heard_at, "late {late}, heard at {heard_at}");
            assert!(waited < headless::JOIN_MS, "within the join's minute: {waited}");
        }
        // Not heard by three scans: refused, never a fourth scan.
        let mut station = Missed { demo: Demo::new(), heard_at: 4, late, failed: None };
        let (code, line, _) = join_with(&mut station, b"Home", "", false);
        let mut want = lines(3, 4);
        want.push(String::from("[WIFI] REFUSED Home: no network of that name was heard"));
        assert_eq!(code, headless::REFUSED, "late {late}: {line}");
        assert!(line.lines().take(3).eq(want.iter().take(3).map(String::as_str)), "late {late}: {line}");
        assert!(line.lines().last().unwrap().starts_with("[WIFI] REFUSED Home: "), "late {late}: {line}");
        assert_eq!(station.demo.scans, 3, "late {late}");
    }
}

#[test]
fn a_join_that_never_ends_gives_no_answer_after_a_minute() {
    let (code, line, waited) = join_with(&mut Stuck, b"Slow", "", false);
    assert_eq!((code, line.as_str()), (headless::NO_ANSWER, "[WIFI] NO ANSWER Slow IN 60 S"));
    assert_eq!(waited, headless::JOIN_MS);
}

#[test]
fn the_country_is_asked_for_applied_and_read_back_by_its_code() {
    // 550-APP-0082 against the stand-in of wifi.wit 1.1: the command lines.
    use headless::{parse, Command};
    assert_eq!(parse("country"), Ok(Some(Command::Country(None))));
    assert_eq!(parse("country uz"), Ok(Some(Command::Country(Some("UZ".into())))));
    assert_eq!(parse("countries Uzb"), Ok(Some(Command::Countries(Some("uzb".into())))));
    assert_eq!(parse("channels 00"), Ok(Some(Command::Channels(Some("00".into())))));
    assert_eq!(parse("channels"), Ok(Some(Command::Channels(None))));
    for wrong in ["country usa", "country u", "country u z", "channels uz de"] { assert_eq!(parse(wrong), Err(headless::USAGE), "{}", wrong); }
    // `--countries` (wm's Settings, Network, Country): the screen, with nothing else.
    assert_eq!((parse("--countries"), parse("--demo --countries")), (Ok(None), Ok(None)));
    assert_eq!(parse("status --countries"), Err(headless::USAGE));
    // The names are the tool's: the catalogue has codes only.
    assert_eq!((countries::name("UZ"), countries::name("DE"), countries::name("00"), countries::name("ZZ")), (Some("Uzbekistan"), Some("Germany"), None, None));
    assert!(countries::NAMES.windows(2).all(|w| w[0].0 < w[1].0) && countries::NAMES.len() == 249);
    // 550-NET-0035 stage B (the maintainer, 2026-11-04): none yet before the first scan, then the country the access
    // points announce, each with why (wifi.wit 1.2); none is silence.
    let mut demo = Demo::new();
    let (code, line) = headless::country(&mut demo, None);
    assert_eq!((code, line.as_str()), (headless::JOINED, "[WIFI] COUNTRY NONE YET: THE STATION LISTENS FOR THE COUNTRY THE ACCESS POINTS ANNOUNCE, ELSE IT RUNS UNDER 00 (WIFI COUNTRY <CODE> CHOOSES ONE); CATALOGUE 0123456789abcdef"));
    demo.scan().unwrap();
    assert_eq!(headless::country(&mut demo, None).1, "[WIFI] COUNTRY UZ (Uzbekistan) APPLIED, THE RADIO CONFIRMED ITS LIMITS; NONE CHOSEN, ANNOUNCED BY 3 OF THE 4 ACCESS POINTS THAT NAMED A COUNTRY (WIFI COUNTRY <CODE> CHOOSES ONE); CATALOGUE 0123456789abcdef");
    // Asked for and applied, read back, kept; the radio confirmed its limits; a scan does not move a chosen country.
    let (code, line) = headless::country(&mut demo, Some("UZ"));
    assert_eq!((code, line.as_str()), (headless::JOINED, "[WIFI] COUNTRY UZ (Uzbekistan) APPLIED, THE RADIO CONFIRMED ITS LIMITS; CHOSEN BY THE USER, KEPT BY KEYSTORE; CATALOGUE 0123456789abcdef"));
    demo.scan().unwrap();
    assert_eq!(headless::country(&mut demo, None).1, line, "read back");
    // None announced, or none the catalogue has: the world's rules, said so.
    let mut quiet = Demo::new();
    quiet.beacons = false;
    quiet.scan().unwrap();
    assert_eq!(headless::country(&mut quiet, None).1, "[WIFI] COUNTRY 00 (the world domain) APPLIED, THE RADIO CONFIRMED ITS LIMITS; NONE CHOSEN, AND THE ACCESS POINTS ANNOUNCED NONE THE CATALOGUE HAS: THE RULES EVERY COUNTRY ALLOWS (WIFI COUNTRY <CODE> CHOOSES ONE); CATALOGUE 0123456789abcdef");
    // A station that has not said why: said so too.
    let unsaid = CountryStatus { applied: String::from("DE"), state: CountryState::Applied, radio: true, ..CountryStatus::none("0123456789abcdef") };
    assert!(headless::country_line(&unsaid).ends_with("DE (Germany) APPLIED, THE RADIO CONFIRMED ITS LIMITS; THE STATION HAS NOT SAID WHY YET; CATALOGUE 0123456789abcdef"));
    // A radio that refuses the limits: failed, nothing applied; not a country of the catalogue: refused.
    let (code, line) = headless::country(&mut demo, Some("XX"));
    assert_eq!((code, line.as_str()), (headless::REFUSED, "[WIFI] COUNTRY XX ASKED, FAILED: THE RADIO REFUSED ITS LIMITS, NONE APPLIED, NOT KEPT ACROSS RESTARTS; CATALOGUE 0123456789abcdef"));
    demo.scan().unwrap();
    assert_eq!(headless::country(&mut demo, None).1, line, "a refused choice is not replaced by the announced country");
    assert_eq!(headless::country(&mut demo, Some("ZZ")), (headless::REFUSED, String::from("[WIFI] COUNTRY ZZ NOT SET: NOT A COUNTRY OF THE CATALOGUE")));
    assert_eq!(headless::country(&mut demo, Some("00")).0, headless::REFUSED, "the world domain is never chosen");
    // Joined, a change leaves the network first.
    demo.join(b"Home", "", false).unwrap();
    demo.status().unwrap();
    demo.status().unwrap();
    assert!(matches!(demo.status().unwrap(), Link::Joined { .. }));
    headless::country(&mut demo, Some("DE"));
    assert_eq!(demo.status().unwrap(), Link::Off);
}

#[test]
fn the_catalogue_and_a_countrys_channels_are_listed() {
    let mut demo = Demo::new();
    let (code, text) = headless::countries(&mut demo, None);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!((code, lines.len(), *lines.last().unwrap()), (headless::JOINED, 6, "[WIFI] 5 OF 5 COUNTRIES"));
    assert!(lines[3].starts_with("UZ Uzbekistan") && lines[3].ends_with("SEND 14 LISTEN  1"), "{}", lines[3]);
    assert!(lines[4].starts_with("XX ") && lines[4].ends_with("SEND  0 LISTEN  0: NO CHANNEL OF THIS RADIO"), "{}", lines[4]);
    // Found by its name or its code, in any case.
    let (_, found) = headless::countries(&mut demo, Some("uzb"));
    assert_eq!(found.lines().count(), 2);
    assert!(found.ends_with("[WIFI] 1 OF 5 COUNTRIES HOLD \"uzb\""), "{found}");
    assert_eq!(headless::countries(&mut demo, Some("jp")).1.lines().next().unwrap().get(..8), Some("JP Japan"));
    // The channels under a country, under the one applied, or under the world domain when none is.
    let (_, world) = headless::channels(&mut demo, None);
    assert!(world.ends_with("[WIFI] 16 CHANNELS UNDER 00 (the world domain)") && world.contains("CHANNEL  12 2.4 GHZ LISTEN ONLY 20 DBM"), "{world}");
    headless::country(&mut demo, Some("US"));
    let (_, us) = headless::channels(&mut demo, None);
    assert!(us.ends_with("UNDER US (United States)") && us.contains("CHANNEL  14 2.4 GHZ BARRED\n") && us.contains("CHANNEL  36 5 GHZ SEND 23 DBM"), "{us}");
    assert!(headless::channels(&mut demo, Some("JP")).1.contains("CHANNEL  52 5 GHZ NOT THIS RADIO 20 DBM"));
    assert_eq!(headless::channels(&mut demo, Some("ZZ")).1, "[WIFI] CHANNELS OF ZZ: NOT A COUNTRY OF THE CATALOGUE");
}

#[test]
fn a_station_without_a_catalogue_or_without_the_change_badge_says_so() {
    let mut old = Demo::new();
    old.catalogue = false;
    assert_eq!(headless::country(&mut old, None), (headless::JOINED, String::from("[WIFI] COUNTRY: NO CATALOGUE IN THIS STATION (IT RUNS AS WIFI.WIT 1.0 DID)")));
    assert_eq!(headless::country(&mut old, Some("UZ")).1, "[WIFI] COUNTRY UZ NOT SET: NO CATALOGUE IN THIS STATION (IT RUNS AS WIFI.WIT 1.0 DID)");
    assert_eq!(headless::countries(&mut old, None), (headless::REFUSED, String::from("[WIFI] COUNTRIES: NO CATALOGUE IN THIS STATION (IT RUNS AS WIFI.WIT 1.0 DID)")));
    assert_eq!(headless::channels(&mut old, None).0, headless::REFUSED);
    // A test station of 1.0's calls alone answers as a station without a catalogue does.
    assert_eq!(headless::countries(&mut Stuck, None).0, headless::REFUSED);
    // A read-only client.
    struct ReadOnly(Demo);
    impl Station for ReadOnly {
        fn scan(&mut self) -> Result<Vec<Network>, Refusal> { self.0.scan() }
        fn join(&mut self, _: &[u8], _: &str, _: bool) -> Result<(), Refusal> { Err(Refusal::Denied) }
        fn status(&mut self) -> Result<Link, Refusal> { self.0.status() }
        fn leave(&mut self) -> Result<(), Refusal> { Err(Refusal::Denied) }
        fn forget(&mut self, _: &[u8]) -> Result<bool, Refusal> { Err(Refusal::Denied) }
        fn set_country(&mut self, _: &str) -> Result<CountryStatus, Refusal> { Err(Refusal::Denied) }
    }
    assert_eq!(headless::country(&mut ReadOnly(Demo::new()), Some("UZ")), (headless::REFUSED, String::from("[WIFI] COUNTRY UZ NOT SET: WIFI'S CLIENT OF THE STATION ONLY READS: THE COUNTRY NEEDS THE CHANGE BADGE")));
    assert_eq!(headless::country(&mut Absent(String::from("no radio")), None), (headless::NO_STATION, String::from("[WIFI] NO STATION: no radio")));
}

#[test]
fn the_screen_names_where_its_country_came_from_within_76_columns() {
    let base = CountryStatus::none("0123456789abcdef");
    let applied = |code: &str, origin| CountryStatus { applied: String::from(code), state: CountryState::Applied, radio: true, origin, ..base.clone() };
    let lines = [
        (base.clone(), "Country: none yet, listening for the access points' country (c: choose one)"),
        (applied("UZ", Origin::Detected { announced: 3, heard: 4 }), "Country: UZ (Uzbekistan), announced by 3 of 4 access points (c: choose one)"),
        (applied("00", Origin::World), "Country: 00, every country's rules: none chosen or announced (c: choose one)"),
        (CountryStatus { asked: String::from("US"), kept: true, ..applied("US", Origin::Chosen) }, "Country: US (United States), chosen, kept"),
        (CountryStatus { asked: String::from("US"), ..applied("US", Origin::Chosen) }, "Country: US (United States), chosen, not kept across restarts"),
        (CountryStatus { catalogue: String::new(), ..base.clone() }, "Country: no catalogue in this station"),
    ];
    for (status, line) in lines {
        assert_eq!(country_shown(&status), line);
        assert!(line.chars().count() <= 76, "{line}");
    }
}

#[test]
fn the_screens_country_list_finds_and_asks_for_a_country() {
    // 550-APP-0082: c opens the catalogue; typing finds by code or name; Enter asks for the one chosen; Esc goes back.
    // The first scan applies the country the access points announce, and the line says so (wifi.wit 1.2).
    let mut demo = Demo::new();
    let mut w = Wifi::new(true);
    w.refresh(&mut demo);
    assert!(w.status().ends_with(" COUNTRY=UZ ORIGIN=DETECTED"), "{}", w.status());
    assert!(screen(&w).iter().any(|r| r.contains("Country: UZ (Uzbekistan), announced by 3 of 4 access points (c: choose one)")), "{:?}", screen(&w));
    w.key(char_key('c'), &mut demo, |_| {});
    assert!(w.status().starts_with("MODE=COUNTRIES 5 OF 5 AT UZ"), "the cursor on the one applied: {}", w.status());
    let shown = screen(&w);
    assert!(shown.iter().any(|r| r.contains("The country: 5 of 5")) && shown.iter().any(|r| r.contains("XX ") && r.contains("none usable")), "{:?}", shown);
    typed(&mut w, &mut demo, "uzb");
    assert!(w.status().starts_with("MODE=COUNTRIES 1 OF 5 AT UZ"), "{}", w.status());
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    assert!(w.status().starts_with("MODE=LIST") && w.status().ends_with(" COUNTRY=UZ ORIGIN=CHOSEN"), "{}", w.status());
    assert_eq!(w.notice, "Country UZ (Uzbekistan): applied, kept");
    assert!(screen(&w).iter().any(|r| r.contains("Country: UZ (Uzbekistan), chosen, kept")));
    // Opened again, the cursor is on the one applied; a radio that refuses: failed, shown so.
    w.key(char_key('c'), &mut demo, |_| {});
    assert!(w.status().starts_with("MODE=COUNTRIES 5 OF 5 AT UZ"), "{}", w.status());
    w.key(key(abi::KEY_DOWN), &mut demo, |_| {});
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    assert!(w.status().ends_with(" COUNTRY=FAILED-XX ORIGIN=NONE") && w.notice.contains("refused its limits"), "{} {}", w.status(), w.notice);
    // Esc leaves it as it was; a station without a catalogue says so and stays in the list.
    w.key(char_key('c'), &mut demo, |_| {});
    w.key(key(abi::KEY_ESC), &mut demo, |_| {});
    assert!(w.status().starts_with("MODE=LIST") && w.notice == "The country stays as it was");
    let mut old = Demo::new();
    old.catalogue = false;
    let mut w = Wifi::new(true);
    w.refresh(&mut old);
    w.key(char_key('c'), &mut old, |_| {});
    assert!(w.status().starts_with("MODE=LIST") && w.status().contains(" COUNTRY=- "), "{}", w.status());
    assert!(w.notice.starts_with("No catalogue in this station"));
    assert!(screen(&w).iter().any(|r| r.contains("Country: no catalogue in this station")));
    // `wifi --countries` opens the list at start, as `c` does.
    let mut w = Wifi::new(true);
    w.refresh(&mut demo);
    w.open_countries(&mut demo);
    assert!(w.status().starts_with("MODE=COUNTRIES 5 OF 5"), "{}", w.status());
}

fn tap(w: &mut Wifi, s: &mut dyn Station, x: usize, y: usize) {
    for down in [true, false] { w.pointer(x, y, down, 0, (100, 30), s, |_| {}); }
}

#[test]
fn touch_and_keys_correct_one_secret_after_a_failed_saved_join_and_leave() {
    let mut demo = Demo::new();
    let mut w = Wifi::new(true);
    w.refresh(&mut demo);
    tap(&mut w, &mut demo, 4, 5);
    assert_eq!(w.selected, 1);
    assert!(w.rows[1].remembered);
    tap(&mut w, &mut demo, 10, 28);
    assert!(matches!(w.mode, Mode::Passphrase { ref line, reveal: false, .. } if line.is_empty()));
    typed(&mut w, &mut demo, "wrong horse");
    tap(&mut w, &mut demo, 23, 17);
    w.poll(&mut demo);
    assert!(matches!(w.link, Link::Failed { reason: Reason::WrongPassphrase, .. }));
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    assert!(matches!(w.mode, Mode::Passphrase { ref line, .. } if line.is_empty()));
    w.key(key(abi::KEY_ESC), &mut demo, |_| {});
    w.key(char_key('d'), &mut demo, |_| {});
    w.refresh(&mut demo);
    assert!(w.rows[1].remembered);
    tap(&mut w, &mut demo, 4, 5);
    assert!(matches!(w.mode, Mode::Passphrase { ref line, reveal: false, .. } if line.is_empty()));
    typed(&mut w, &mut demo, DEMO_PASSPHRASE);
    tap(&mut w, &mut demo, 23, 17);
    w.poll(&mut demo);
    assert!(w.status().contains("LINK=JOINED Home"));
}

#[test]
fn visibility_is_local_to_current_input_and_never_in_the_log() {
    let mut demo = Demo::new();
    let mut w = Wifi::new(true);
    w.refresh(&mut demo);
    let scans = demo.scans;
    tap(&mut w, &mut demo, 4, 4);
    typed(&mut w, &mut demo, "secret value");
    assert!(screen(&w)[13].contains("[ ] Show password"));
    for x in 22..35 { w.pointer(x, 13, true, 0, (100, 30), &mut demo, |_| {}); }
    assert!(screen(&w)[12].contains("secret value"));
    assert!(!w.status().contains("secret") && !w.notice.contains("secret"));
    w.pointer(22, 13, false, 0, (100, 30), &mut demo, |_| {});
    w.key(key(abi::KEY_F1 + 1), &mut demo, |_| {});
    assert!(!screen(&w)[12].contains("secret"));
    tap(&mut w, &mut demo, 25, 14);
    assert!(w.status().contains("REMEMBER=false"));
    tap(&mut w, &mut demo, 23, 13);
    tap(&mut w, &mut demo, 31, 17);
    assert!(screen(&w)[13].contains("[ ] Show password"));
    assert!(matches!(w.mode, Mode::Passphrase { ref line, .. } if line.is_empty()));
    typed(&mut w, &mut demo, "private");
    tap(&mut w, &mut demo, 23, 13);
    tap(&mut w, &mut demo, 41, 17);
    assert!(matches!(w.mode, Mode::List));
    w.key(char_key('p'), &mut demo, |_| {});
    assert!(screen(&w)[13].contains("[ ] Show password"));
    assert!(!screen(&w).iter().any(|s| s.contains("private")));
    assert_eq!(demo.scans, scans);
}

#[test]
fn narrow_password_shows_the_tail_and_cursor_and_clears_on_escape() {
    let mut d = Demo::new();
    let mut w = Wifi::new(true);
    w.refresh(&mut d);
    w.key(char_key('p'), &mut d, |_| {});
    typed(&mut w, &mut d, &("a".repeat(57) + "tail"));
    w.key(key(abi::KEY_F1 + 1), &mut d, |_| {});
    let mut cells = vec![tui::Cell::BLANK; 32 * 12];
    let mut grid = tui::Grid::new(&mut cells, 32, 12);
    assert_eq!(w.draw(&mut grid, &tui::DARK), Some((29, 3)));
    assert_eq!((25..29).map(|x| grid.get(x, 3).ch).collect::<String>(), "tail");
    w.pointer(25, 3, true, 0, (32, 12), &mut d, |_| {});
    w.key(key(abi::KEY_DELETE), &mut d, |_| {});
    assert!(matches!(w.mode, Mode::Passphrase { ref line, .. } if line.as_str().ends_with("aail")));
    w.key(key(abi::KEY_ESC), &mut d, |_| {});
    assert_eq!(w.draw(&mut grid, &tui::DARK), None);
    assert!(!(0..12).any(|y| (0..32).map(|x| grid.get(x, y).ch).collect::<String>().contains("aail")));
}

#[test]
fn pointer_country_scroll_and_apply_share_the_painted_rows() {
    let mut demo = Demo::new();
    let mut w = Wifi::new(true);
    w.refresh(&mut demo);
    tap(&mut w, &mut demo, 5, 26);
    w.pointer(30, 10, false, -10, (100, 30), &mut demo, |_| {});
    assert!(w.status().contains("AT DE"));
    tap(&mut w, &mut demo, 21, 9);
    assert!(w.status().contains("AT UZ"));
    tap(&mut w, &mut demo, 21, 24);
    assert!(w.status().ends_with("COUNTRY=UZ ORIGIN=CHOSEN"));
    assert_eq!(demo.scans, 2);
    assert!(!w.rows.is_empty());
}

#[test]
fn submit_removes_revealed_text_before_waiting_for_the_station() {
    for touch in [false, true] {
        let mut demo = Demo::new();
        let mut w = Wifi::new(true);
        w.refresh(&mut demo);
        w.key(char_key('p'), &mut demo, |_| {});
        typed(&mut w, &mut demo, DEMO_PASSPHRASE);
        w.key(key(abi::KEY_F1 + 1), &mut demo, |_| {});
        assert!(screen(&w)[12].contains(DEMO_PASSPHRASE));
        let mut called = false;
        let observe = |current: &Wifi| {
            called = true;
            assert!(matches!(current.mode, Mode::List));
            assert!(current.notice.starts_with("Joining"));
            assert!(screen(current).iter().all(|row| !row.contains(DEMO_PASSPHRASE)));
        };
        if touch { w.pointer(23, 17, true, 0, (100, 30), &mut demo, observe); }
        else { w.key(key(abi::KEY_ENTER), &mut demo, observe); }
        assert!(called);
        assert!(matches!(w.link, Link::Joining { .. }));
    }
}

#[test]
fn motion_and_changed_signal_do_not_start_a_new_survey() {
    let mut demo = Demo::new();
    let mut w = Wifi::new(true);
    w.refresh(&mut demo);
    w.key(key(abi::KEY_DOWN), &mut demo, |_| {});
    w.key(key(abi::KEY_ENTER), &mut demo, |_| {});
    w.poll(&mut demo);
    let scans = demo.scans;
    if let Link::Joined { ref mut weakness, .. } = w.link { *weakness = 99; } else { panic!() }
    w.poll(&mut demo);
    assert!(matches!(w.link, Link::Joined { weakness, .. } if weakness != 99));
    assert!(matches!(w.pointer(4, 4, false, 0, (100, 30), &mut demo, |_| {}), Flow::Motion));
    assert_eq!(demo.scans, scans);
}

#[test]
fn a_failed_forget_does_not_claim_either_success_or_missing_support() {
    struct Store(Refusal);
    impl Station for Store {
        fn scan(&mut self) -> Result<Vec<Network>, Refusal> { Demo::new().scan() }
        fn join(&mut self, _: &[u8], _: &str, _: bool) -> Result<(), Refusal> { unreachable!() }
        fn status(&mut self) -> Result<Link, Refusal> { Ok(Link::Off) }
        fn leave(&mut self) -> Result<(), Refusal> { unreachable!() }
        fn forget(&mut self, _: &[u8]) -> Result<bool, Refusal> { Err(self.0.clone()) }
    }
    for error in [Refusal::Busy, Refusal::Lost, Refusal::Unsupported, Refusal::Denied] {
        let mut store = Store(error.clone());
        let mut w = Wifi::new(false);
        w.refresh(&mut store);
        w.key(char_key('f'), &mut store, |_| {});
        match error {
            Refusal::Unsupported => assert!(w.notice.contains("does not remember networks")),
            Refusal::Denied => assert!(w.notice.contains("change badge")),
            _ => assert_eq!(w.notice, "Removal not confirmed: the key may be back after a restart"),
        }
    }
}
