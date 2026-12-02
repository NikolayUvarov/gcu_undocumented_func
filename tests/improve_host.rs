//! Host tests of `improve`'s words on MIND Core (improve/app/src/words.rs, 100003-APP-0151): a command line split,
//! quoted words whole; the hub's configuration read and written back; addresses, hex and durations. The requests that
//! wait for the user, as improve keeps them for the shell and wm (improve/app/src/waiting.rs, 100003-APP-0153). Its
//! window: the list, a request's thread, the keys and the lines typed (improve/app/src/window.rs, 100003-APP-0163).
#![allow(dead_code)]
extern crate alloc;
#[path = "../improve/app/src/words.rs"]
mod words;
#[path = "../improve/app/src/waiting.rs"]
mod waiting;
#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/keys.rs"]
mod keys;
#[path = "../libmind/src/util.rs"]
mod util;
#[path = "../libmind/src/tui/mod.rs"]
mod tui;
#[path = "../improve/app/src/window.rs"]
mod window;

use words::*;

#[test]
fn a_command_line_into_words() {
    assert_eq!(split(r#"new fault "Fan noise" "It is \"loud\" at idle""#).unwrap(), ["new", "fault", "Fan noise", "It is \"loud\" at idle"]);
    assert_eq!(split("  list  ").unwrap(), ["list"]);
    assert_eq!(split(r#"reply 3 "a\\b" --answer 2"#).unwrap(), ["reply", "3", "a\\b", "--answer", "2"]);
    assert_eq!(split(r#""""#).unwrap(), [""]);
    assert_eq!(split("Тише вентилятор").unwrap(), ["Тише", "вентилятор"]);
    assert_eq!(split(r#"new fault 'It said "hi"' 'a\b'"#).unwrap(), ["new", "fault", "It said \"hi\"", "a\\b"], "single quotes keep the text as written");
    assert!(split("'open").is_err());
    assert!(split(r#"new "open"#).is_err(), "an open quote");
    assert!(split(r#""a"b"#).is_err(), "a quote run into a word");
}

#[test]
fn the_hubs_configuration() {
    let pin = "ab".repeat(32);
    let c = config(&format!("# comment\nhub hub.example.org 203.0.113.5 8443\npin {pin}\n")).unwrap();
    assert_eq!((c.name.as_str(), c.address, c.port, c.pins.len()), ("hub.example.org", Some(0xCB00_7105), 8443, 1));
    assert_eq!(config(&config_text(&c)).unwrap(), c, "written back as read");
    let dns = config(&format!("hub hub.example.org dns 443\npin {pin}\npin {}\n", "cd".repeat(32))).unwrap();
    assert_eq!((dns.address, dns.pins.len()), (None, 2));
    assert!(config_text(&dns).contains("hub hub.example.org dns 443"));
    for wrong in [format!("hub h 1.2.3 443\npin {pin}"), format!("hub h 1.2.3.4 0\npin {pin}"), "hub h 1.2.3.4 443\n".into(), format!("hub h_x 1.2.3.4 443\npin {pin}"),
                  format!("hub h 1.2.3.4 443\npin {}", "AB".repeat(32)), format!("hub h 1.2.3.4 443\npin {pin}\npin {pin}\npin {pin}"), "other line".into()] {
        assert!(config(&wrong).is_err(), "{wrong}");
    }
}

#[test]
fn addresses_hex_and_durations() {
    assert_eq!(ipv4("10.0.2.2"), Some(0x0A00_0202));
    assert_eq!(ipv4_text(0x0A00_0202), "10.0.2.2");
    assert_eq!(ipv4("10.0.2"), None);
    assert_eq!(ipv4("10.0.2.256"), None);
    assert_eq!(hex32(&"0f".repeat(32)), Some([0x0f; 32]));
    assert_eq!(hex32(&"0F".repeat(32)), None, "lower case alone");
    assert_eq!(hex32("0f"), None);
    assert_eq!((duration(5), duration(61), duration(7322)), ("5 s".into(), "2 min".into(), "2 h 2 min".into()));
}

#[test]
fn the_requests_that_wait_for_the_user() {
    use waiting::Waiting;
    let w = |change, ids: &[u64]| Some(Waiting { change, ids: ids.to_vec() });
    assert_eq!(waiting::read(&waiting::text(3, &[1, 4])), w(3, &[1, 4]), "read back as written");
    assert_eq!(waiting::read(&waiting::text(4, &[])), w(4, &[]));
    assert!(waiting::text(4, &[]).contains("\nchange 4\n"), "{}", waiting::text(4, &[]));
    assert_eq!(waiting::read("# a comment\n7 3 3\n"), w(0, &[3, 7]), "ascending, each once; no change line is change 0");
    assert_eq!(waiting::read(""), w(0, &[]));
    assert_eq!(waiting::read("1 two"), None);
    assert_eq!(waiting::read("0"), None, "no request 0");
    assert_eq!(waiting::read("change x\n1"), None, "a change that is not a count");
    assert_eq!(waiting::read(&(1..100).map(|n| n.to_string()).collect::<Vec<_>>().join(" ")).unwrap().ids.len(), waiting::MAX);
    assert!(waiting::text(u64::MAX, &(1..100).collect::<Vec<_>>()).len() < waiting::BYTES, "its text fits what the readers read");
    // The same set gone and back between two looks reads as another change (round 167's failure on a fast machine).
    assert_ne!(waiting::read(&waiting::text(5, &[1])), waiting::read(&waiting::text(7, &[1])));
    assert_eq!(waiting::notice(&[]), None);
    assert_eq!(waiting::notice(&[1]).unwrap(), "IMPROVE: REQUEST #1 WAITS FOR YOU (improve show 1)");
    assert_eq!(waiting::notice(&[1, 4]).unwrap(), "IMPROVE: 2 REQUESTS WAIT FOR YOU: #1 #4 (improve list)");
    assert!(waiting::notice(&(1..=9).collect::<Vec<_>>()).unwrap().ends_with("#8 … (improve list)"));
    assert_eq!((waiting::mark(&[]), waiting::mark(&[2, 5]).unwrap()), (None, String::from(" HUB 2 ")));
    assert_eq!(waiting::said(&[2]), "MIND Hub: a request waits for you (#2): improve window in the shell's window");
}

mod window_tests {
    use crate::abi::*;
    use crate::keys::{event, Key};
    use crate::tui::{Cell, Grid, CLASSIC};
    use crate::window::*;

    fn chr(c: char) -> Key { Key(event(0, c as u32, 0)) }
    fn code(c: u16) -> Key { Key(event(c, 0, 0)) }
    fn typed(w: &mut Window, text: &str) { for c in text.chars() { assert_eq!(w.key(chr(c)), Ask::Nothing); } }
    fn row(grid: &Grid, y: usize) -> String { (0..grid.cols).map(|x| grid.get(x, y).ch).collect::<String>().trim_end().to_string() }
    fn screen(w: &mut Window, cols: usize, rows: usize) -> (Vec<String>, Option<(usize, usize)>) {
        let mut cells = vec![Cell::BLANK; cols * rows];
        let mut grid = Grid::new(&mut cells, cols, rows);
        let cursor = w.draw(&mut grid, &CLASSIC);
        ((0..rows).map(|y| row(&grid, y)).collect(), cursor)
    }
    fn rows() -> Vec<Row> {
        vec![Row { id: 1, state: "verified".into(), title: "Fan noise".into(), waits: Waits::Nothing },
             Row { id: 3, state: "needs-info".into(), title: "Sound crackles".into(), waits: Waits::Question },
             Row { id: 7, state: "awaiting-check".into(), title: "Wi-Fi drops".into(), waits: Waits::Check }]
    }
    fn request(check: bool) -> Request {
        Request { id: 3, title: "Sound crackles".into(), head: "fault public, needs-info, DRV 551-DRV-0010".into(),
                  text: "The speakers crackle when the volume is above eighty percent, at every boot.".into(), note: None, check,
                  thread: vec![Post { n: 1, said: "comment".into(), author: "agent".into(), text: "Taken.".into(), open: Waits::Nothing },
                               Post { n: 2, said: "question".into(), author: "agent".into(), text: "Which machine?".into(), open: Waits::Question },
                               Post { n: 3, said: "proposal".into(), author: "agent".into(), text: "Lower the gain.".into(), open: Waits::Proposal }] }
    }

    #[test]
    fn the_list_drawn_and_chosen() {
        let mut w = Window::new();
        w.listed(rows());
        let (lines, cursor) = screen(&mut w, 72, 10);
        assert_eq!(lines[0], " MIND Hub: your requests (3)");
        assert!(lines[1].starts_with(" #1     verified        Fan noise"), "{:?}", lines[1]);
        assert!(lines[2].ends_with("Sound crackles  [a question for you]"), "{:?}", lines[2]);
        assert!(lines[3].ends_with("[your check]"), "{:?}", lines[3]);
        assert_eq!(lines[9], " ↑↓ choose  Enter open  g read again  Esc quit");
        assert_eq!(cursor, None);
        // ↓ to the last row and no further; Enter opens the one chosen.
        for _ in 0..5 { w.key(code(KEY_DOWN)); }
        assert_eq!(w.selected, 2);
        w.key(code(KEY_UP));
        assert_eq!(w.key(code(KEY_ENTER)), Ask::Open(3));
        assert_eq!((w.key(code(KEY_HOME)), w.selected), (Ask::Nothing, 0));
        assert_eq!((w.key(code(KEY_END)), w.selected), (Ask::Nothing, 2));
        assert_eq!(w.key(chr('g')), Ask::List);
        assert_eq!(w.key(code(KEY_F1 + 4)), Ask::List, "F5");
        // Read again with another order: the same request stays chosen.
        w.listed(vec![rows()[2].clone(), rows()[0].clone()]);
        assert_eq!(w.rows[w.selected].id, 7);
        assert_eq!(w.key(code(KEY_ESC)), Ask::Quit);
        // None yet.
        let mut empty = Window::new();
        assert_eq!(empty.key(code(KEY_ENTER)), Ask::Nothing);
        assert!(screen(&mut empty, 72, 10).0[1].contains("No requests yet"));
    }

    #[test]
    fn a_request_wrapped_scrolled_and_answered() {
        let mut w = Window::new();
        w.listed(rows());
        w.opened(request(false));
        let (lines, _) = screen(&mut w, 40, 12);
        assert_eq!(lines[0], " MIND Hub: #3 Sound crackles");
        assert_eq!(lines[1], " fault public, needs-info, DRV 551-DRV-0");
        // Wrapped a column short of the window's width.
        assert_eq!(&lines[3..7], [" The speakers crackle when the volume", " is above eighty percent, at every", " boot.", ""]);
        assert_eq!(lines[7], " #1 comment, agent");
        assert_eq!(lines[11], " r comment  a answer #2  y accept #3  c", "the keys for what waits, cut at the width");
        // ↓ scrolls a line, End to the last page and no further, Home back.
        w.key(code(KEY_DOWN));
        assert_eq!(screen(&mut w, 40, 12).0[1], "");
        w.key(code(KEY_END));
        let last = screen(&mut w, 40, 12).0;
        assert_eq!(&last[8..10], [" #3 proposal, agent (waits for your answ", "   Lower the gain."]);
        w.key(code(KEY_HOME));
        assert_eq!(w.scroll, 0);
        // a: the answer to question 2, typed, a character erased, sent.
        w.key(chr('a'));
        typed(&mut w, "The Ryzenn");
        w.key(code(KEY_BACKSPACE));
        let (lines, cursor) = screen(&mut w, 40, 12);
        assert_eq!(lines[10], " Answer to #2: The Ryzen");
        assert_eq!(cursor, Some((24, 10)));
        assert_eq!(lines[11], " Enter send  Esc drop  Backspace erase");
        assert_eq!(w.key(code(KEY_ENTER)), Ask::Send { id: 3, compose: Compose::Answer(2), text: "The Ryzen".into() });
        assert_eq!(w.mode, Mode::Request);
        // r and Esc: nothing sent; an empty line is not sent.
        w.key(chr('r'));
        assert_eq!(w.key(code(KEY_ENTER)), Ask::Nothing);
        assert_eq!(w.status, "Type the text first, or Esc");
        typed(&mut w, "later");
        assert_eq!((w.key(code(KEY_ESC)), &w.mode, w.status.as_str()), (Ask::Nothing, &Mode::Request, "Not sent"));
        // The proposal: y accepts it at once, c and d take a line.
        assert_eq!(w.key(chr('y')), Ask::Accept { id: 3, proposal: 3 });
        w.key(chr('c'));
        typed(&mut w, "Lower it to 70");
        assert_eq!(w.key(code(KEY_ENTER)), Ask::Send { id: 3, compose: Compose::Correct(3), text: "Lower it to 70".into() });
        w.key(chr('d'));
        typed(&mut w, " Not this way ");
        assert_eq!(w.key(code(KEY_ENTER)), Ask::Send { id: 3, compose: Compose::Decline(3), text: "Not this way".into() });
        // No check waits: 1 says so.
        assert_eq!(w.key(chr('1')), Ask::Nothing);
        assert!(w.status.starts_with("Its check does not wait"), "{}", w.status);
        // Esc: the list again, read anew.
        assert_eq!(w.key(code(KEY_ESC)), Ask::List);
        assert_eq!((&w.mode, w.request.is_none()), (&Mode::List, true));
    }

    #[test]
    fn a_check_and_what_is_answered_already() {
        let mut w = Window::new();
        let mut r = request(true);
        r.thread.truncate(1);
        r.note = Some("release 202611250006 is on this machine: check it, 1, 2 or 3 here".into());
        w.opened(r);
        let (lines, _) = screen(&mut w, 80, 12);
        assert!(lines.iter().any(|l| l.contains("check it, 1, 2 or 3 here")), "{lines:?}");
        assert_eq!(lines[11], " r comment  1 works  2 partly  3 does not work  g read again  Esc back");
        // Nothing waits for an answer: a, y, c and d say so.
        assert_eq!(w.key(chr('a')), Ask::Nothing);
        assert_eq!(w.status, "No question of the agents waits for your answer");
        assert_eq!(w.key(chr('y')), Ask::Nothing);
        assert_eq!(w.status, "No proposal of the agents waits for your answer");
        // 2: partly, with what was seen.
        w.key(chr('2'));
        assert_eq!(screen(&mut w, 80, 12).0[10], " It partly works: what you saw:");
        typed(&mut w, "Quieter, still once a day");
        assert_eq!(w.key(code(KEY_ENTER)), Ask::Send { id: 3, compose: Compose::Verdict(Verdict::Partly), text: "Quieter, still once a day".into() });
        assert_eq!(w.key(code(KEY_F1 + 4)), Ask::Open(3), "F5 reads it again");
        assert_eq!(w.key(chr('g')), Ask::Open(3));
    }

    #[test]
    fn text_wrapped_at_spaces_and_long_words_cut() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("abcdefghij kl", 4), ["abcd", "efgh", "ij", "kl"]);
        assert_eq!(wrap("first\n\nthird", 10), ["first", "", "third"]);
        assert_eq!(wrap("Тише вентилятор", 5), ["Тише", "венти", "лятор"], "characters counted, not bytes");
        assert_eq!(wrap("", 5), [""]);
        // A tiny window draws nothing past its edges.
        let mut w = Window::new();
        w.listed(rows());
        let mut cells = vec![Cell::BLANK; 3 * 3];
        let mut grid = Grid::new(&mut cells, 3, 3);
        assert_eq!(w.draw(&mut grid, &CLASSIC), None);
    }
}
