//! Host tests of `improve`'s words on MIND Core (improve/app/src/words.rs, 100003-APP-0151): a command line split,
//! quoted words whole; the hub's configuration read and written back; addresses, hex and durations. The requests that
//! wait for the user, as improve keeps them for the shell and wm (improve/app/src/waiting.rs, 100003-APP-0153). Its
//! window: the list, a request's thread, the keys and the lines typed (improve/app/src/window.rs, 100003-APP-0163). A new
//! request typed there, checked as `improve new` checks it, and its draft (improve/app/src/newform.rs, 100003-APP-0202).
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
#[path = "../improve/app/src/newform.rs"]
mod newform;
// improve/proto's forms and bands, as the program reaches them (`crate::form`, `crate::trust`).
#[path = "../improve/proto/src/form.rs"]
mod form;
#[path = "../improve/proto/src/state.rs"]
mod state;
#[path = "../improve/proto/src/trust.rs"]
mod trust;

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
        assert_eq!(lines[9], " ↑↓ choose  Enter open  n new  g read again  Esc quit");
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
        // The keys for what waits on as many rows as they take, each whole (100003-APP-0202, item 3); the status above.
        assert_eq!(&lines[9..12], [" r comment  a answer #2  y accept #3", " c correct  d decline  g read again", " Esc back"]);
        // ↓ scrolls a line, End to the last page and no further, Home back.
        w.key(code(KEY_DOWN));
        assert_eq!(screen(&mut w, 40, 12).0[1], "");
        w.key(code(KEY_END));
        let last = screen(&mut w, 40, 12).0;
        assert_eq!(&last[6..8], [" #3 proposal, agent (waits for your answ", "   Lower the gain."]);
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

    // The cell where `text` begins on `line`, in characters.
    fn at(line: &str, text: &str) -> usize { line[..line.find(text).unwrap_or_else(|| panic!("{text:?} in {line:?}"))].chars().count() }
    fn tap(w: &mut Window, x: usize, y: usize) -> Option<Ask> { assert_eq!(w.pointer(x, y, true, 0), None, "a press alone asks nothing"); w.pointer(x, y, false, 0) }
    fn many(n: u64) -> Vec<Row> { (1..=n).map(|id| Row { id, state: "new".into(), title: format!("Request {id}"), waits: Waits::Nothing }).collect() }

    #[test]
    fn taps_open_a_request_and_press_the_keys_named() {
        let mut w = Window::new();
        w.listed(rows());
        let (lines, _) = screen(&mut w, 72, 10);
        // A tap on a row opens its request, chosen; on the status line or the empty rows, nothing.
        assert_eq!(tap(&mut w, 30, 2), Some(Ask::Open(3)));
        assert_eq!(w.selected, 1);
        assert_eq!(tap(&mut w, 30, 8), Some(Ask::Nothing));
        assert_eq!(tap(&mut w, 30, 6), Some(Ask::Nothing));
        // The keys the bottom row names: each pressed by a tap on it, its name or its words.
        let keys = &lines[9];
        assert_eq!(tap(&mut w, at(keys, "n new") + 3, 9), Some(Ask::Begin));
        assert_eq!(tap(&mut w, at(keys, "g read again"), 9), Some(Ask::List));
        assert_eq!(tap(&mut w, at(keys, "Enter open") + 6, 9), Some(Ask::Open(3)));
        // ↑ and ↓ are a key each; the word after them none.
        assert_eq!(tap(&mut w, at(keys, "↓"), 9), Some(Ask::Nothing));
        assert_eq!(w.selected, 2);
        tap(&mut w, at(keys, "↑"), 9);
        assert_eq!(w.selected, 1);
        assert_eq!((tap(&mut w, at(keys, "choose"), 9), w.selected), (Some(Ask::Nothing), 1));
        assert_eq!(tap(&mut w, at(keys, "Esc quit") + 5, 9), Some(Ask::Quit));
        // A request's keys, on the rows they take at 40 columns: a, Esc, y.
        w.opened(request(false));
        let lines = screen(&mut w, 40, 12).0;
        assert_eq!(tap(&mut w, at(&lines[9], "a answer #2"), 9), Some(Ask::Nothing));
        assert_eq!(w.mode, Mode::Typing { compose: Compose::Answer(2), line: String::new() });
        typed(&mut w, "The Ryzen");
        let lines = screen(&mut w, 40, 12).0;
        assert_eq!(lines[11], " Enter send  Esc drop  Backspace erase");
        assert_eq!(tap(&mut w, at(&lines[11], "Backspace"), 11), Some(Ask::Nothing));
        assert_eq!(tap(&mut w, at(&lines[11], "Enter send"), 11), Some(Ask::Send { id: 3, compose: Compose::Answer(2), text: "The Ryze".into() }));
        let lines = screen(&mut w, 40, 12).0;
        assert_eq!(tap(&mut w, at(&lines[9], "y accept #3"), 9), Some(Ask::Accept { id: 3, proposal: 3 }));
        assert_eq!(tap(&mut w, 2, 11), Some(Ask::List), "Esc back");
        // A right button's press is no tap; nor is a move with no button down.
        w.listed(rows());
        screen(&mut w, 72, 10);
        assert_eq!(w.pointer(30, 2, false, 0), None);
    }

    #[test]
    fn a_drag_or_the_wheel_scrolls_and_is_no_tap() {
        let mut w = Window::new();
        w.listed(many(30));
        let lines = screen(&mut w, 72, 10).0;
        assert!(lines[1].starts_with(" #1 "), "{:?}", lines[1]);
        // Up by three rows: the list follows the finger, the choice stays on the rows shown, and the release opens nothing.
        assert_eq!(w.pointer(10, 6, true, 0), None);
        assert_eq!(w.pointer(10, 3, true, 0), Some(Ask::Nothing));
        assert_eq!(w.pointer(10, 3, false, 0), None, "a drag is no tap");
        assert_eq!((w.top, w.selected), (3, 3));
        let lines = screen(&mut w, 72, 10).0;
        assert!(lines[1].starts_with(" #4 "), "{:?}", lines[1]);
        // A move within the row is still a tap; across a row it is a drag even back where it began.
        assert_eq!(w.pointer(10, 2, true, 0), None);
        assert_eq!(w.pointer(11, 2, true, 0), None);
        assert_eq!(w.pointer(11, 2, false, 0), Some(Ask::Open(5)));
        w.pointer(10, 2, true, 0);
        w.pointer(10, 3, true, 0);
        w.pointer(10, 2, true, 0);
        assert_eq!(w.pointer(10, 2, false, 0), None);
        assert_eq!(w.top, 3);
        // The wheel: three rows a step, within the list.
        assert_eq!(w.pointer(0, 0, false, 1), Some(Ask::Nothing));
        assert_eq!(w.top, 6);
        w.pointer(0, 0, false, 20);
        assert_eq!((w.top, w.selected), (23, 23), "the last seven rows shown");
        w.pointer(0, 0, false, -20);
        assert_eq!((w.top, w.selected), (0, 6));
        // A key that moves the choice off the rows shown brings them along.
        w.key(code(KEY_END));
        screen(&mut w, 72, 10);
        assert_eq!((w.top, w.selected), (23, 29));
        // A request's lines: a drag up of two rows shows the third line first; the wheel back to the top.
        w.opened(request(false));
        let before = screen(&mut w, 40, 12).0;
        w.pointer(5, 6, true, 0);
        w.pointer(5, 4, true, 0);
        w.pointer(5, 4, false, 0);
        assert_eq!(screen(&mut w, 40, 12).0[1], before[3]);
        w.pointer(0, 0, false, -1);
        assert_eq!(screen(&mut w, 40, 12).0[1], before[1]);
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

#[cfg(test)]
mod new_request_tests {
    use crate::abi::*;
    use crate::form::{Kind, Visibility};
    use crate::keys::{event, Key};
    use crate::newform::*;
    use crate::tui::{Cell, Grid, CLASSIC};
    use crate::window::*;

    const ID: &str = "0123456789abcdef01234567";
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
    fn field(w: &Window) -> Field { w.form.as_ref().unwrap().field }

    #[test]
    fn a_new_request_typed_checked_and_submitted() {
        let mut w = Window::new();
        w.listed(Vec::new());
        let (lines, _) = screen(&mut w, 72, 12);
        assert_eq!(lines[1], " No requests yet: n files one.");
        assert_eq!(lines[11], " ↑↓ choose  Enter open  n new  g read again  Esc quit");
        // n asks for a fresh form, which the program gives with a client's ID of its own.
        assert_eq!(w.key(chr('n')), Ask::Begin);
        w.begin(Form::new(ID.into()));
        let (lines, _) = screen(&mut w, 72, 14);
        assert_eq!(lines[0], " MIND Hub: a new request");
        assert_eq!(lines[1], " Kind        < fault >");
        assert_eq!(lines[13], " ←→ change  Tab next  Esc leave, kept");
        // The kind: Right, Space and Left go through fault, improvement and capability.
        w.key(code(KEY_RIGHT));
        w.key(chr(' '));
        assert_eq!(w.form.as_ref().unwrap().kind, Kind::Capability);
        w.key(code(KEY_LEFT));
        assert_eq!(w.form.as_ref().unwrap().kind, Kind::Improvement);
        // Enter goes on to the title; Up and Down, Tab and Shift+Tab go through the fields.
        w.key(code(KEY_ENTER));
        assert_eq!(field(&w), Field::Title);
        typed(&mut w, "  Quieter fann");
        w.key(code(KEY_BACKSPACE));
        w.key(code(KEY_UP));
        assert_eq!(field(&w), Field::Kind);
        w.key(code(KEY_DOWN));
        w.key(code(KEY_TAB));
        assert_eq!(field(&w), Field::Text);
        w.key(Key(event(KEY_TAB, 0, MOD_SHIFT)));
        assert_eq!(field(&w), Field::Title);
        // Submit with no text: the text is named and chosen, and nothing is sent.
        for _ in 0..3 { w.key(code(KEY_TAB)); }
        assert_eq!(field(&w), Field::Submit);
        assert_eq!(w.key(code(KEY_ENTER)), Ask::Nothing);
        assert_eq!((field(&w), w.status.as_str()), (Field::Text, "The text is empty: type it first"));
        // The text, its line end typed by Enter; the cursor after it.
        typed(&mut w, "At idle");
        w.key(code(KEY_ENTER));
        typed(&mut w, "it hums.");
        let (lines, cursor) = screen(&mut w, 72, 14);
        assert_eq!(lines[2], " Title         Quieter fan", "as typed; trimmed when sent");
        assert_eq!(lines[3], " Text        At idle");
        assert_eq!(lines[4], "             it hums.");
        assert_eq!(cursor, Some((21, 4)));
        assert_eq!(lines[13], " Enter new line  Tab next  Esc leave, kept");
        // Private by Space; Submit and Drop side by side, Right and Left between them.
        w.key(code(KEY_TAB));
        w.key(chr(' '));
        w.key(code(KEY_TAB));
        w.key(code(KEY_RIGHT));
        assert_eq!(field(&w), Field::Drop);
        w.key(code(KEY_LEFT));
        let (lines, cursor) = screen(&mut w, 72, 14);
        assert_eq!(lines[9], " Visibility  < private >");
        assert_eq!(lines[10], "             [ Submit ]  [ Drop ]");
        assert_eq!(cursor, None);
        // Sent only by Submit: the request as improve new would send it.
        assert_eq!(w.key(code(KEY_ENTER)), Ask::Submit);
        assert_eq!(w.status, "Sending the new request…");
        let request = w.form.as_ref().unwrap().check().unwrap();
        assert_eq!((request.client_id.as_str(), request.kind, request.title.as_str(), request.text.as_str(), request.visibility, request.security, request.named),
                   (ID, Kind::Improvement, "Quieter fan", "At idle\nit hums.", Visibility::Private, false, false));
    }

    #[test]
    fn each_field_checked_as_improve_new_checks_it() {
        let form = |title: &str, text: &str| Form { title: title.into(), text: text.into(), ..Form::new(ID.into()) };
        assert!(form("Fan", "Loud").check().is_ok());
        assert_eq!(form("  ", "Loud").check().unwrap_err(), (Field::Title, "The title is empty: type it first".into()));
        assert_eq!(form(&"t".repeat(121), "Loud").check().unwrap_err(), (Field::Title, "The title is longer than 120 characters".into()));
        assert!(form(&"т".repeat(120), "Loud").check().is_ok(), "120 characters, not bytes");
        assert_eq!(form("Fan\u{7}", "Loud").check().unwrap_err(), (Field::Title, "The title holds a control character".into()));
        assert_eq!(form("Fan", &"x".repeat(8193)).check().unwrap_err(), (Field::Text, "The text is longer than 8192 bytes".into()));
        assert!(form("Fan", "line\n\tindented").check().is_ok(), "a line end and a tab in a text");
        assert_eq!(form("Fan", "a\u{1b}b").check().unwrap_err(), (Field::Text, "The text holds a control character".into()));
        // A band's own bound (links) is the hub's to say: the window checks what every band shares.
        assert!(form("Fan", &"https://example.org ".repeat(5)).check().is_ok());
        assert_eq!(Form { client_id: "short".into(), ..form("Fan", "Loud") }.check().unwrap_err().0, Field::Submit);
        // Typing stops at the bounds.
        let mut w = Window::new();
        w.begin(Form::new(ID.into()));
        w.key(code(KEY_DOWN));
        typed(&mut w, &"a".repeat(130));
        assert_eq!(w.form.as_ref().unwrap().title.chars().count(), 120);
    }

    #[test]
    fn a_draft_kept_read_back_left_and_dropped() {
        let mut f = Form { kind: Kind::Capability, title: "Bluetooth".into(), text: "Pair a headset.\n\nIt asks twice.".into(), visibility: Visibility::Private, ..Form::new(ID.into()) };
        let text = f.draft();
        assert_eq!(text, format!("improve draft 1\nclient_id {ID}\nkind capability\nvisibility private\ntitle Bluetooth\n\nPair a headset.\n\nIt asks twice."));
        assert_eq!(Form::from_draft(&text).unwrap(), f, "read back whole, its blank line in the text kept");
        f.field = Field::Text;
        assert_eq!(Form::from_draft(&f.draft()).unwrap().field, Field::Kind, "a draft opens at its first field");
        assert_eq!(Form::from_draft(&text.replace("draft 1", "draft 2")).unwrap_err(), "\"improve draft 2\" is not a draft this improve reads (improve draft 1)");
        assert_eq!(Form::from_draft(&text.replace("kind capability", "kind wish")).unwrap_err(), "\"wish\" is not a kind");
        assert_eq!(Form::from_draft(&text.replace("title ", "name ")).unwrap_err(), "\"name\" is not a draft's field");
        assert!(Form::from_draft("improve draft 1\nkind fault").is_err(), "no text after its fields");
        // Esc leaves it, kept (the program writes the draft); n opens it again as it was; Drop drops it.
        let mut w = Window::new();
        w.begin(Form::from_draft(&text).unwrap());
        assert_eq!(w.key(code(KEY_ESC)), Ask::Keep);
        assert_eq!(w.mode, Mode::List);
        assert_eq!(w.key(chr('n')), Ask::Nothing);
        assert_eq!((w.mode.clone(), w.status.as_str()), (Mode::New, "Your new request, as you left it"));
        assert_eq!(w.form.as_ref().unwrap().title, "Bluetooth");
        w.key(Key(event(KEY_TAB, 0, MOD_SHIFT)));
        assert_eq!(field(&w), Field::Drop);
        assert_eq!(screen(&mut w, 72, 14).0[13], " Enter drop it  Tab next  Esc leave, kept");
        assert_eq!(w.key(code(KEY_ENTER)), Ask::Drop);
        assert_eq!((w.form.is_none(), w.mode.clone(), w.status.as_str()), (true, Mode::List, "The new request dropped, and its draft"));
        assert_eq!(w.key(chr('n')), Ask::Begin, "a fresh form next");
    }

    #[test]
    fn the_form_on_a_phones_grid_in_both_turns() {
        // 720 x 1650 and 1650 x 720 at 200 % (8 x 16 cells doubled), and 360 x 800 at 100 %: every field and Submit drawn.
        for (cols, rows) in [(45, 51), (103, 22), (45, 50), (30, 24)] {
            let mut w = Window::new();
            w.begin(Form { title: "Fan".into(), text: "word ".repeat(400), ..Form::new(ID.into()) });
            w.key(code(KEY_DOWN));
            w.key(code(KEY_DOWN));
            let (lines, cursor) = screen(&mut w, cols, rows);
            let (x, y) = cursor.unwrap();
            assert!(x < cols && y < rows - 2, "{cols}x{rows}: {cursor:?}");
            for label in ["Kind", "Title", "Text", "Visibility", "[ Submit ]"] {
                assert!(lines.iter().any(|l| l.contains(label)), "{cols}x{rows}: {label} in {lines:?}");
            }
            assert!(lines.iter().all(|l| l.chars().count() <= cols));
            // The text's last words shown, where the cursor is.
            assert!(lines[y].trim_end().ends_with("word"), "{cols}x{rows}: {:?}", lines[y]);
        }
        // Narrower than 40: labels above their values.
        let mut w = Window::new();
        w.begin(Form::new(ID.into()));
        let lines = screen(&mut w, 30, 24).0;
        assert_eq!((lines[1].as_str(), lines[2].as_str()), (" Kind", " < fault >"));
    }

    fn tap(w: &mut Window, x: usize, y: usize) -> Ask { assert_eq!(w.pointer(x, y, true, 0), None); w.pointer(x, y, false, 0).unwrap() }
    fn row_of(lines: &[String], text: &str) -> usize { lines.iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("{text:?} in {lines:?}")) }

    #[test]
    fn the_form_by_taps_at_both_widths() {
        for (cols, rows) in [(72, 14), (30, 24)] {
            let mut w = Window::new();
            w.begin(Form::new(ID.into()));
            let lines = screen(&mut w, cols, rows).0;
            // The kind's `<` turns it back, its value on; each on the field.
            let y = row_of(&lines, "< fault >");
            let x = lines[y].find('<').unwrap();
            assert_eq!(tap(&mut w, x, y), Ask::Nothing);
            assert_eq!(w.form.as_ref().unwrap().kind, Kind::Capability, "{cols}x{rows}");
            tap(&mut w, x + 4, y);
            tap(&mut w, x + 4, y);
            assert_eq!(w.form.as_ref().unwrap().kind, Kind::Improvement);
            // The title's label chooses it; what is typed goes there.
            tap(&mut w, 2, row_of(&lines, "Title"));
            assert_eq!(field(&w), Field::Title);
            typed(&mut w, "Quieter fan");
            // Submit with no text: refused, the text chosen to type it.
            let lines = screen(&mut w, cols, rows).0;
            let y = row_of(&lines, "[ Submit ]");
            assert_eq!(tap(&mut w, lines[y].find("[ Submit ]").unwrap() + 3, y), Ask::Nothing);
            assert_eq!((field(&w), w.status.as_str()), (Field::Text, "The text is empty: type it first"));
            typed(&mut w, "It hums");
            // The visibility's value turns it; a tap on the text's rows chooses the text again.
            let lines = screen(&mut w, cols, rows).0;
            let y = row_of(&lines, "< public >");
            tap(&mut w, lines[y].find('>').unwrap(), y);
            assert_eq!((w.form.as_ref().unwrap().visibility, field(&w)), (Visibility::Private, Field::Visibility));
            tap(&mut w, cols - 2, row_of(&lines, "It hums"));
            assert_eq!(field(&w), Field::Text);
            // The keys' row: Tab moves on, Esc leaves with the form kept.
            let lines = screen(&mut w, cols, rows).0;
            let keys = row_of(&lines, "Tab next");
            tap(&mut w, lines[keys].find("Tab").unwrap(), keys);
            assert_eq!(field(&w), Field::Visibility);
            // Submit sends it; Drop drops it.
            let lines = screen(&mut w, cols, rows).0;
            let y = row_of(&lines, "[ Submit ]");
            assert_eq!(tap(&mut w, lines[y].find("[ Submit ]").unwrap(), y), Ask::Submit, "{cols}x{rows}");
            w.mode = Mode::New;
            let lines = screen(&mut w, cols, rows).0;
            assert_eq!(tap(&mut w, lines[y].find("[ Drop ]").unwrap() + 7, y), Ask::Drop);
            assert_eq!((w.form.is_none(), &w.mode), (true, &Mode::List));
        }
    }
}
