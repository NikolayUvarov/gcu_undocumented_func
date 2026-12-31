//! Host tests of the console's line editor (265-NET-0113): each key's line, UTF-8, the history and the bounds; and
//! random keys against a plain model, the line drawn in a small terminal of random widths and read back from it, the
//! cursor's place included. Evidence of the executions it made, not a proof (MC-12.2).
#![cfg(feature = "server")]
use ssh::line::{Editor, Step, HISTORY, LINE_MAX};

// Feeds one message; the lines it entered.
fn feed(e: &mut Editor, message: &[u8], out: &mut Vec<u8>) -> Vec<Step> {
    let mut steps = Vec::new();
    for (i, &b) in message.iter().enumerate() {
        match e.feed(b, i + 1 == message.len(), out) { Step::Edited => {}, step => steps.push(step) }
    }
    steps
}

fn line(messages: &[&[u8]]) -> String {
    let (mut e, mut out) = (Editor::new(), Vec::new());
    e.terminal(80);
    for m in messages { assert_eq!(feed(&mut e, m, &mut out), [], "{m:?}"); }
    match &feed(&mut e, b"\r", &mut out)[..] { [Step::Line(line)] => line.clone(), other => panic!("{other:?}") }
}

const LEFT: &[u8] = b"\x1b[D";
const UP: &[u8] = b"\x1b[A";
const DOWN: &[u8] = b"\x1b[B";

#[test]
fn text_and_keys() {
    assert_eq!(line(&["ls Документы".as_bytes()]), "ls Документы");
    // A character in two messages, and one after an invalid sequence, which is dropped whole.
    assert_eq!(line(&[b"\xd0", b"\xb9", b"\xe2\x82", "й".as_bytes(), b"\xff\xc0\x80\xed\xa0\x80", b"a"]), "ййa");
    // Neither a control character of UTF-8's second block (U+009B, a CSI) nor an unknown sequence reaches the line.
    assert_eq!(line(&[b"a\xc2\x9b31mb", b"\x1b[200~", b"\x1b[?1;2c", b"\x1b[[A", b"\x1bOP", b"\x1b[24;5~", b"\tc"]), "a31mbc");
    assert_eq!(line(&["при".as_bytes(), LEFT, "а".as_bytes()]), "праи");
    assert_eq!(line(&[b"bcd", b"\x1b[H", b"a", b"\x1b[F", b"e", b"\x1bOH", b"0", b"\x1b[4~", b"f", b"\x1b[1~", b"\x1b[3~"]), "abcdef");
    // Words: xterm's Ctrl and Alt, rxvt's, and Alt+b and Alt+f.
    for (back, on) in [(&b"\x1b[1;5D"[..], &b"\x1b[1;5C"[..]), (b"\x1b[1;3D", b"\x1b[1;3C"), (b"\x1bOd", b"\x1bOc"), (b"\x1b[5D", b"\x1b[5C"), (b"\x1bb", b"\x1bf")] {
        assert_eq!(line(&["один два три".as_bytes(), back, back, b"+", back, back, on, b"-"]), "один -+два три", "{back:?}");
    }
    assert_eq!(line(&["один два".as_bytes(), b"\x17", b"x", b"\x01", b"\x0b", b"y z", b"\x1b\x7f", b"q", LEFT, b"\x15"]), "q");
    // Backspace takes a letter with its combining mark, as й typed on some systems.
    assert_eq!(line(&["и\u{306}".as_bytes(), b"\x7f", b"ok"]), "ok");
    // Esc alone in its message is the key; at a message's start with more after it, a sequence's.
    assert_eq!(line(&[b"gone", b"\x1b", b"kept"]), "kept");
}

#[test]
fn enter_interrupt_and_end() {
    let (mut e, mut out) = (Editor::new(), Vec::new());
    e.terminal(0);
    assert_eq!(feed(&mut e, b"a\r\nb\nc\x04\x03\x04", &mut out),
               [Step::Line("a".into()), Step::Line("b".into()), Step::Dropped, Step::End]);
    assert_eq!(out, b"a\r\nb\r\nc^C\r\n");
    // Without a terminal the same lines, and nothing drawn.
    let (mut e, mut out) = (Editor::new(), Vec::new());
    assert_eq!(feed(&mut e, "ps\nпривет\n".as_bytes(), &mut out), [Step::Line("ps".into()), Step::Line("привет".into())]);
    assert_eq!(out, b"");
}

#[test]
fn the_lines_before() {
    let (mut e, mut out) = (Editor::new(), Vec::new());
    e.terminal(80);
    feed(&mut e, "ls один\rps\rps\r\r".as_bytes(), &mut out);
    let entered = |e: &mut Editor, keys: &[&[u8]]| { let mut out = Vec::new(); for k in keys { feed(e, k, &mut out); } match &feed(e, b"\r", &mut out)[..] { [Step::Line(l)] => l.clone(), o => panic!("{o:?}") } };
    // A repeat and an empty line are not kept; past the oldest nothing changes.
    assert_eq!(entered(&mut e, &[UP, UP, UP]), "ls один");
    // The line being typed comes back after the newest.
    assert_eq!(entered(&mut e, &[b"dra", UP, UP, DOWN, DOWN, b"ft", DOWN]), "draft");
    // A line of the history edited is a new line, and the next ↑ starts at the newest again.
    assert_eq!(entered(&mut e, &[UP, b"!"]), "draft!");
    for i in 0..HISTORY + 8 { feed(&mut e, format!("n{i}\r").as_bytes(), &mut out); }
    assert_eq!(entered(&mut e, &vec![UP; HISTORY + 20]), "n8");
}

#[test]
fn a_line_at_its_bound_takes_no_more() {
    let long = "ж".repeat(LINE_MAX + 50);
    assert_eq!(line(&[long.as_bytes(), b"\x1b[H", b"x"]), "ж".repeat(LINE_MAX));
}

// A terminal of `cols` columns, as far as the editor uses one: rows without end, a full row's cursor kept in its last
// cell until the next character (as VT100s and xterm), CR, LF, BS, and CSI A, B, C, H, J and 2J.
struct Screen { cols: usize, rows: Vec<Vec<String>>, x: usize, y: usize, full: bool }

impl Screen {
    fn new(cols: usize) -> Self { Screen { cols, rows: vec![vec![String::new(); cols]], x: 0, y: 0, full: false } }
    fn next_row(&mut self) { self.y += 1; if self.y == self.rows.len() { self.rows.push(vec![String::new(); self.cols]); } }
    fn put(&mut self, c: char) {
        let w = cells(c);
        if w == 0 {
            // On the character before the cursor.
            let mut x = if self.full { self.x } else { self.x.checked_sub(1).expect("a mark at a row's start") };
            while self.rows[self.y][x] == "\0" { x -= 1; }
            self.rows[self.y][x].push(c);
            return;
        }
        if self.full || self.x + w > self.cols { self.next_row(); self.x = 0; self.full = false; }
        self.rows[self.y][self.x] = c.to_string();
        if w == 2 { self.rows[self.y][self.x + 1] = "\0".into(); }
        self.x += w;
        if self.x == self.cols { self.x -= 1; self.full = true; }
    }
    fn feed(&mut self, bytes: &[u8]) {
        let text = std::str::from_utf8(bytes).expect("UTF-8 to the terminal");
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            match c {
                '\r' => { self.x = 0; self.full = false; }
                '\n' => { self.next_row(); self.full = false; }
                '\x08' => { self.x = self.x.saturating_sub(1); self.full = false; }
                '\x1b' => {
                    assert_eq!(chars.next(), Some('['));
                    let mut n = 0usize;
                    let end = loop { match chars.next().expect("a whole sequence") { d @ '0'..='9' => n = n * 10 + d as usize - 48, end => break end } };
                    self.full = false;
                    match end {
                        'A' => self.y = self.y.checked_sub(n).expect("above the first row"),
                        'B' => { self.y += n; assert!(self.y < self.rows.len(), "below the last row"); }
                        'C' => { self.x += n; assert!(self.x < self.cols, "past the last column"); }
                        'H' => { assert_eq!(n, 0); (self.x, self.y) = (0, 0); }
                        'J' if n == 2 => for row in &mut self.rows { row.fill(String::new()); },
                        'J' => { let x = self.x; self.rows[self.y][x..].fill(String::new()); for row in &mut self.rows[self.y + 1..] { row.fill(String::new()); } }
                        _ => panic!("ESC [ {n} {end}"),
                    }
                }
                c => { assert!(!c.is_control(), "{c:?} to the terminal"); self.put(c); }
            }
        }
    }
    // The text from row `y` on, an empty cell as a space, the ends of rows and wide characters' second cells left out.
    fn text(&self, y: usize) -> String { self.rows[y..].iter().flatten().map(|c| match c.as_str() { "" => " ", "\0" => "", c => c }).collect() }
}

fn cells(c: char) -> usize { match c { '\u{306}' => 0, '漢' | '🐟' => 2, _ => 1 } }

struct Rng(u64);
impl Rng { fn below(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 % n as u64) as usize } }

#[test]
fn random_keys_drawn_and_read_back() {
    let seed = std::env::var("MIND_FUZZ_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(0x6d69_6e64_6c69_6e65u64) | 1;
    let mut rng = Rng(seed);
    let mut entered = 0;
    for run in 0..400 {
        let cols = [7, 10, 24, 80, 132][rng.below(5)];
        let letters: &[char] = [&['a', 'b', ' ', 'я', 'ё', ' ', '\u{306}'][..], &['a', ' ', 'ж'], &['a', ' ', '漢', '🐟', 'ю', '\u{306}']][run % 3];
        let (mut e, mut screen, mut out) = (Editor::new(), Screen::new(cols), Vec::new());
        e.terminal(cols as u32);
        e.prompt("mind$ ", &mut out);
        // The model: the line and the cursor, by characters.
        let (mut model, mut at): (Vec<char>, usize) = (Vec::new(), 0);
        let mut before: Vec<String> = Vec::new();
        let mut top = 0;
        for _ in 0..300 {
            let left = |m: &[char], at: usize| { let mut a = at.saturating_sub(1); while a > 0 && cells(m[a]) == 0 { a -= 1; } a };
            let right = |m: &[char], at: usize| { let mut a = (at + 1).min(m.len()); while a < m.len() && cells(m[a]) == 0 { a += 1; } a };
            let mut message = Vec::new();
            match rng.below(20) {
                0..=9 => for _ in 0..1 + rng.below(12) {
                    let c = letters[rng.below(letters.len())];
                    if cells(c) == 0 && (at == 0 || model[at - 1] == ' ') { continue; }
                    message.extend_from_slice(c.to_string().as_bytes());
                    model.insert(at, c);
                    at += 1;
                },
                10 => { message.extend_from_slice(LEFT); at = left(&model, at); }
                11 => { message.extend_from_slice(b"\x1b[C"); at = right(&model, at); }
                12 => { message.push(0x7F); let from = left(&model, at); model.drain(from..at); at = from; }
                13 => { message.extend_from_slice(b"\x1b[3~"); let to = right(&model, at); model.drain(at..to); }
                14 => { message.extend_from_slice(b"\x1b[H"); at = 0; }
                15 => { message.extend_from_slice(b"\x1b[F"); at = model.len(); }
                16 => { message.extend_from_slice(b"\x1b[1;5D"); while at > 0 && model[at - 1] == ' ' { at -= 1; } while at > 0 && model[at - 1] != ' ' { at -= 1; } }
                17 => { message.push(0x0B); model.truncate(at); }
                18 => { message.push(0x0C); top = 0; }
                _ => {
                    message.push(b'\r');
                    let line: String = model.drain(..).collect();
                    at = 0;
                    assert_eq!(feed(&mut e, &message, &mut out), [Step::Line(line.trim().into())], "run {run} of seed {seed:#x}");
                    screen.feed(&std::mem::take(&mut out));
                    assert_eq!(screen.x, 0, "Enter ends at a row's start");
                    top = screen.y;
                    e.prompt("mind$ ", &mut out);
                    if !line.trim().is_empty() { before.push(line.trim().into()); entered += 1; }
                    message.clear();
                }
            }
            assert_eq!(feed(&mut e, &message, &mut out), []);
            screen.feed(&std::mem::take(&mut out));
            // As a terminal lays it out: a wide character that does not fit a row's last cell leaves it empty.
            let (mut want, mut cell, mut cursor) = (String::new(), 0, 0);
            for (i, c) in "mind$ ".chars().chain(model.iter().copied()).enumerate() {
                if i == 6 + at { cursor = cell; }
                if cells(c) == 2 && cell % cols == cols - 1 { want.push(' '); cell += 1; }
                want.push(c);
                cell += cells(c);
            }
            if at == model.len() { cursor = cell; }
            assert_eq!(screen.text(top).trim_end(), want.trim_end(), "run {run} of seed {seed:#x}, {cols} columns, after {message:?}");
            assert_eq!((screen.y - top) * cols + screen.x, cursor, "the cursor, run {run} of seed {seed:#x}, {cols} columns, after {message:?}");
        }
        // The last lines come back with ↑, the newest first, repeats once.
        before.dedup();
        feed(&mut e, b"\x15\x0b", &mut out);
        let kept = before.len().min(HISTORY);
        for n in 0..kept {
            let mut keys = UP.repeat(n + 1);
            keys.push(b'\r');
            // Each entered again becomes the newest, so the next asked for is one further.
            let want = before[before.len() - 1 - n].clone();
            assert_eq!(feed(&mut e, &keys, &mut out), [Step::Line(want.clone())]);
            if before.last() != Some(&want) { before.push(want); }
        }
    }
    assert!(entered > 1000, "{entered} lines entered");
}
