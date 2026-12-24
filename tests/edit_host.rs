//! Host tests of the editor (edit/src): the piece table against a plain byte vector, undo/redo groups, search and
//! replace, the editor's keys and dialogs, and drawing on small and large grids.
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
#[path = "../libmind/src/fs/volumes.rs"]
mod fs;
#[path = "../libmind/src/chooser.rs"]
mod chooser;
#[path = "../edit/src/buffer.rs"]
mod buffer;
#[path = "../edit/src/document.rs"]
mod document;
#[path = "../edit/src/editor.rs"]
mod editor;
#[path = "../edit/src/across.rs"]
mod across;
#[path = "../libmind/src/mask.rs"]
mod mask;
#[path = "../libmind/src/pattern.rs"]
mod pattern;
#[path = "../edit/src/find.rs"]
mod find;
#[path = "../libmind/src/regex.rs"]
mod regex;

use abi::*;
use buffer::{Buffer, Refused};
use chooser::Entry;
use editor::{Editor, Outcome, Split};
use keys::{event, Key};
use tui::{Cell, Grid, CLASSIC};

fn chr(ch: char) -> Key { Key(event(0, ch as u32, 0)) }
fn code(code: u16) -> Key { Key(event(code, 0, 0)) }
fn shift(code: u16) -> Key { Key(event(code, 0, MOD_SHIFT)) }
fn ctrl_code(code: u16) -> Key { Key(event(code, 0, MOD_CTRL)) }
fn f(n: u16) -> Key { code(KEY_F1 + n - 1) }
fn fmod(n: u16, mods: u8) -> Key { Key(event(KEY_F1 + n - 1, 0, mods)) }
fn ctrl(ch: char) -> Key { Key(event(0, ch as u32, MOD_CTRL)) }
fn enter() -> Key { Key(event(KEY_ENTER, '\n' as u32, 0)) }

fn typed(editor: &mut Editor, text: &str) { for c in text.chars() { if c == '\n' { editor.key(enter()); } else { editor.key(chr(c)); } } }
fn text(editor: &Editor) -> String { String::from_utf8_lossy(&editor.file().buffer.text()).into_owned() }

fn draw(editor: &mut Editor, cols: usize, rows: usize) -> (Vec<String>, Vec<Cell>, Option<(usize, usize)>) {
    let mut cells = vec![Cell::BLANK; cols * rows];
    let cursor = { let mut grid = Grid::new(&mut cells, cols, rows); editor.draw(&mut grid, &CLASSIC) };
    let lines = cells.chunks(cols).map(|row| row.iter().map(|c| c.ch).collect()).collect();
    (lines, cells, cursor)
}
fn screen_has(screen: &[String], text: &str) -> bool { screen.iter().any(|l| l.contains(text)) }

// Line starts recomputed from the text.
fn lines_of(text: &[u8]) -> Vec<usize> { let mut v = vec![0]; v.extend(text.iter().enumerate().filter(|(_, &b)| b == b'\n').map(|(i, _)| i + 1)); v }
fn check_lines(buffer: &Buffer) {
    let text = buffer.text();
    let starts = lines_of(&text);
    assert_eq!(buffer.line_count(), starts.len());
    for (i, &start) in starts.iter().enumerate() { assert_eq!(buffer.line_start(i), start, "line {}", i); }
    for at in 0..=text.len() { assert_eq!(buffer.line_of(at), starts.partition_point(|&s| s <= at) - 1); }
}

#[test]
fn piece_table_keeps_bytes_and_lines() {
    let original = b"one\r\ntwo\r\n\xFFbad\xC3\r\nlast".to_vec();
    let mut b = Buffer::new(original.clone());
    assert_eq!(b.text(), original);
    assert!(b.crlf());
    assert_eq!(b.line_count(), 4);
    assert_eq!((b.line_start(1), b.line_end(1)), (5, 8)); // "two" without CR LF
    assert_eq!(b.line_end(3), b.len());
    // Invalid bytes are characters of their own.
    assert_eq!(b.char_at(10), Some(('\u{FFFD}', 1)));
    assert_eq!(b.next(10), 11);
    assert_eq!(b.previous(11), 10);
    b.insert(3, "-три".as_bytes(), false).unwrap();
    assert_eq!(b.text(), "one-три\r\ntwo\r\n\u{FFFD}".bytes().take(0).chain(b"one-\xD1\x82\xD1\x80\xD0\xB8\r\ntwo\r\n\xFFbad\xC3\r\nlast".iter().copied()).collect::<Vec<u8>>());
    check_lines(&b);
    // Cyrillic steps by characters.
    assert_eq!(b.next(4), 6);
    assert_eq!(b.previous(6), 4);
    b.delete(0, 10, false).unwrap();
    check_lines(&b);
    assert_eq!(&b.text()[..3], b"\r\nt");
    // Undo brings everything back byte for byte.
    b.undo(); b.undo();
    assert_eq!(b.text(), original);
    assert!(!b.modified());
    check_lines(&b);
}

#[test]
fn random_edits_match_a_byte_vector() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n.max(1) as u64) as usize };
    let alphabet: [&[u8]; 6] = [b"a", b"\n", b"\r\n", "ж".as_bytes(), b"xyz", b"\xFF"];
    let mut b = Buffer::new(b"start\nof the\ntext\n".to_vec());
    let mut model = b.text();
    let mut history: Vec<Vec<u8>> = vec![model.clone()];
    let mut future: Vec<Vec<u8>> = Vec::new();
    for step in 0..3000 {
        match random(10) {
            0..=4 => {
                let at = random(model.len() + 1);
                let mut data = Vec::new();
                for _ in 0..1 + random(3) { data.extend_from_slice(alphabet[random(alphabet.len())]); }
                b.insert(at, &data, false).unwrap();
                model.splice(at..at, data.iter().copied());
                history.push(model.clone()); future.clear();
            }
            5..=7 if !model.is_empty() => {
                let start = random(model.len());
                let end = (start + 1 + random(6)).min(model.len());
                b.delete(start, end, false).unwrap();
                model.drain(start..end);
                history.push(model.clone()); future.clear();
            }
            8 if history.len() > 1 => { b.undo().unwrap(); future.push(history.pop().unwrap()); model = history.last().unwrap().clone(); }
            9 if !future.is_empty() => { b.redo().unwrap(); model = future.pop().unwrap(); history.push(model.clone()); }
            _ => {}
        }
        assert_eq!(b.len(), model.len(), "step {}", step);
        if step % 50 == 0 { assert_eq!(b.text(), model, "step {}", step); check_lines(&b); }
    }
    assert_eq!(b.text(), model);
    check_lines(&b);
    let mut out = vec![0u8; 7];
    let n = b.read(model.len() / 2, &mut out);
    assert_eq!(&out[..n], &model[model.len() / 2..(model.len() / 2 + 7).min(model.len())]);
}

#[test]
fn undo_groups_and_the_save_point() {
    let mut e = Editor::new(Vec::new(), "ram:a.txt", false);
    typed(&mut e, "hello world");
    assert!(e.file().buffer.modified());
    // Typing is one group: one undo removes it all.
    e.key(ctrl('u'));
    assert_eq!(text(&e), "");
    assert!(!e.file().buffer.modified());
    e.key(ctrl('y'));
    assert_eq!(text(&e), "hello world");
    assert_eq!(e.file().cursor, 11);
    // A newline ends the group; moving the cursor too.
    typed(&mut e, "\nsecond");
    e.key(code(KEY_LEFT));
    typed(&mut e, "!");
    assert_eq!(text(&e), "hello world\nsecon!d");
    e.key(ctrl('u'));
    assert_eq!(text(&e), "hello world\nsecond");
    e.key(Key(event(KEY_BACKSPACE, 8, MOD_ALT))); // Alt+Backspace undoes too
    assert_eq!(text(&e), "hello world\n");
    e.key(ctrl('u'));
    assert_eq!(text(&e), "hello world");
    // The save point: saved, changed, undone back to it.
    e.saved("ram:a.txt", Ok(11));
    assert!(!e.file().buffer.modified());
    typed(&mut e, "X");
    assert!(e.file().buffer.modified());
    e.key(ctrl('u'));
    assert!(!e.file().buffer.modified());
    // Undo past the save point, then a new change: the saved text cannot come back by redo.
    e.key(ctrl('u'));
    assert!(e.file().buffer.modified());
    typed(&mut e, "Z");
    e.key(ctrl('u'));
    assert!(e.file().buffer.modified());
    assert!(e.status().contains("MODIFIED=1"));
}

// 257-APP-0286: many places replaced as one change, each byte and mark where a plain vector has it.
#[test]
fn replacing_all_matches_a_byte_vector() {
    let mut seed = 0x51_7CC1_B727_220Au64;
    let mut random = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n.max(1) as u64) as usize };
    let mut most = 0;
    for round in 0..300 {
        let line = |n: usize| ["жук", "a\n", "\r\n", "xyz ", "-"][n];
        let original: String = (0..random(if round % 10 == 0 { 9000 } else { 60 })).map(|_| line(random(5))).collect();
        let mut b = Buffer::new(original.clone().into_bytes());
        // A few edits first, so that the text is in pieces.
        for _ in 0..random(4) { let at = b.previous(random(b.len() + 1)); let at = b.previous(b.next(at)); b.insert(at, b"+\n", false).unwrap(); }
        let text = String::from_utf8_lossy(&b.text()).into_owned().into_bytes();
        if text != b.text() { continue; }
        // The places: some characters each, none, or some of nothing; what comes there is often the same.
        let boundary = |at: usize| at == text.len() || text[at] & 0xC0 != 0x80;
        let (mut places, mut at) = (Vec::new(), 0);
        while at < text.len() {
            at += random(8);
            while at < text.len() && !boundary(at) { at += 1; }
            let mut end = (at + random(4)).min(text.len());
            while !boundary(end.min(text.len())) { end += 1; }
            if at > text.len() || random(if round % 10 == 0 { 9000 } else { 20 }) == 0 { break; }
            places.push((at, end, ["", "2", "2", "дом", "\r\n\n"][random(5)]));
            at = end + 1;
            while at < text.len() && !boundary(at) { at += 1; }
        }
        let mut model = Vec::new();
        let mut moved = std::collections::BTreeMap::new(); // where each place of the text is afterwards
        let mut last = 0;
        for &(start, end, new) in &places {
            for at in last..=start { moved.entry(at).or_insert(model.len() + at - last); }
            model.extend_from_slice(&text[last..start]);
            for at in start + 1..end { moved.entry(at).or_insert(model.len()); }
            model.extend_from_slice(new.as_bytes());
            last = end;
        }
        for at in last..=text.len() { moved.entry(at).or_insert(model.len() + at - last); }
        model.extend_from_slice(&text[last..]);
        b.marks = (0..5).map(|_| random(text.len() + 1)).filter(|&at| boundary(at)).collect();
        let want: Vec<usize> = b.marks.iter().map(|at| moved[at]).collect();
        let mut next = places.iter();
        let count = b.replace_all(&text, &mut |out| Ok(next.next().map(|&(start, end, new)| { out.extend_from_slice(new.as_bytes()); (start, end) }))).unwrap();
        assert_eq!((count, b.text()), (places.len(), model.clone()), "round {round}");
        most = most.max(count);
        assert_eq!(b.marks, want, "round {round}: {places:?}");
        if model.len() < 2000 { check_lines(&b); } else { assert_eq!(b.line_count(), lines_of(&model).len()); }
        if count == 0 { continue; }
        assert!(b.undo().is_some());
        assert_eq!(b.text(), text);
        assert!(b.marks.iter().all(|&at| boundary(at)));
        assert!(b.redo().is_some());
        assert_eq!(b.text(), model);
        assert!(b.forget() && b.modified() && b.undo().is_none());
        assert_eq!((b.text(), b.history()), (model, 0));
        assert_eq!(b.line_count(), lines_of(&b.text()).len());
    }
    assert!(most > 1000, "past the number for which each place is a piece: {most}");
    // Nothing left of what there was.
    let mut b = Buffer::new(vec![b'a'; 1000]);
    let mut at = 0;
    assert_eq!(b.replace_all(&vec![b'a'; 1000], &mut |_| { at += 1; Ok((at <= 1000).then_some((at - 1, at))) }), Ok(1000));
    assert_eq!((b.text(), b.line_count(), b.byte(0)), (Vec::new(), 1, None));
    b.insert(0, b"x", false).unwrap();
    b.undo(); b.undo();
    assert_eq!(b.len(), 1000);
}

#[test]
fn what_is_refused_changes_nothing() {
    let text = "ab\n".repeat(1000).into_bytes();
    let mut b = Buffer::new(text.clone());
    // Stopped after some of them; and one that would make it too large, at once or by all of them together.
    let mut left = 700;
    assert_eq!(b.replace_all(&text, &mut |out| { left -= 1; out.push(b'x'); if left == 0 { Err(Refused::Stopped) } else { Ok(Some((3 * (700 - left), 3 * (700 - left) + 1))) } }), Err(Refused::Stopped));
    let mut at = 0;
    assert_eq!(b.replace_all(&text, &mut |out| { at += 3; out.resize(100_000, b'x'); Ok((at < 3000).then_some((at, at + 1))) }), Err(Refused::TooLarge));
    assert_eq!(b.insert(0, &vec![b'x'; buffer::LIMIT], false), Err(Refused::TooLarge));
    assert_eq!((b.text(), b.modified(), b.undo(), b.history()), (text.clone(), false, None, b.history()));
    // It grows on the way over the limit and ends below it.
    let mut long = vec![b'a'; buffer::LIMIT - 100];
    long[0] = b'b';
    let mut b = Buffer::new(long.clone());
    let mut turn = 0;
    let grown = b.replace_all(&long, &mut |out| { turn += 1; match turn { 1 => { out.resize(200, b'c'); Ok(Some((0, 1))) } 2 => Ok(Some((1000, 2000))), _ => Ok(None) } });
    assert_eq!((grown, b.len()), (Ok(2), buffer::LIMIT - 100 - 801));
    // The saved text comes back by undo, even after the rest was forgotten.
    let mut b = Buffer::new(b"one".to_vec());
    b.insert(3, b" two", false).unwrap();
    b.mark_saved();
    assert!(b.forget() && !b.modified());
    b.insert(0, b"0 ", false).unwrap();
    assert!(b.modified());
    b.undo();
    assert_eq!((b.text(), b.modified(), b.undo()), (b"one two".to_vec(), false, None));
}

#[test]
fn editing_keys() {
    let mut e = Editor::new(b"    indented line\nsecond\n".to_vec(), "data/t.txt", false);
    // Home goes to the indentation, then to the line start.
    e.key(code(KEY_END));
    assert_eq!(e.file().cursor, 17);
    e.key(code(KEY_HOME));
    assert_eq!(e.file().cursor, 4);
    e.key(code(KEY_HOME));
    assert_eq!(e.file().cursor, 0);
    e.key(code(KEY_HOME));
    assert_eq!(e.file().cursor, 4);
    // Enter keeps the indentation.
    e.key(code(KEY_END));
    typed(&mut e, "\nnext");
    assert_eq!(text(&e), "    indented line\n    next\nsecond\n");
    // Words.
    e.key(ctrl_code(KEY_HOME));
    e.key(ctrl_code(KEY_RIGHT));
    assert_eq!(e.file().cursor, 4); // the next word's start
    e.key(ctrl_code(KEY_RIGHT));
    assert_eq!(e.file().cursor, 13);
    e.key(ctrl_code(KEY_LEFT));
    assert_eq!(e.file().cursor, 4);
    // Shift selects; Ctrl+C / Ctrl+V; typing replaces the selection.
    for _ in 0..8 { e.key(shift(KEY_RIGHT)); }
    assert_eq!(e.file().selection(), Some((4, 12)));
    e.key(ctrl('c'));
    e.key(ctrl_code(KEY_END));
    e.key(ctrl('v'));
    assert!(text(&e).ends_with("second\nindented"));
    e.key(ctrl('a'));
    typed(&mut e, "Ж");
    assert_eq!(text(&e), "Ж");
    e.key(ctrl('u'));
    assert!(text(&e).starts_with("    indented"));
    // Ctrl+X cuts.
    e.key(ctrl_code(KEY_HOME));
    for _ in 0..4 { e.key(shift(KEY_RIGHT)); }
    e.key(ctrl('x'));
    assert!(text(&e).starts_with("indented line"));
    // Up/Down keep the column; Cyrillic counts as one column.
    let mut e = Editor::new("абвгд\nx\nабвгд".as_bytes().to_vec(), "", false);
    e.key(code(KEY_RIGHT)); e.key(code(KEY_RIGHT)); e.key(code(KEY_RIGHT));
    assert_eq!(e.file().cursor, 6);
    e.key(code(KEY_DOWN));
    assert_eq!(e.file().buffer.line_of(e.file().cursor), 1);
    e.key(code(KEY_DOWN));
    assert_eq!(e.file().cursor, "абвгд\nx\nабв".len());
    assert!(e.status().starts_with("LINE=3 COL=4"));
    // Backspace and Delete take a CRLF as one; a new line in a CRLF file is CRLF.
    let mut e = Editor::new(b"a\r\nb\r\n".to_vec(), "", false);
    e.key(code(KEY_DOWN));
    e.key(code(KEY_BACKSPACE));
    assert_eq!(e.file().buffer.text(), b"ab\r\n");
    e.key(code(KEY_LEFT));
    e.key(code(KEY_END));
    e.key(code(KEY_DELETE));
    assert_eq!(e.file().buffer.text(), b"ab");
    e.key(enter());
    assert_eq!(e.file().buffer.text(), b"ab\n"); // no line ending left to follow: LF
    let mut e = Editor::new(b"a\r\nb".to_vec(), "", false);
    e.key(code(KEY_END));
    e.key(enter());
    assert_eq!(e.file().buffer.text(), b"a\r\n\r\nb");
    // Left and Right step over a CR LF at once.
    e.key(ctrl_code(KEY_HOME));
    e.key(code(KEY_END));
    e.key(code(KEY_RIGHT));
    assert_eq!(e.file().cursor, 3);
    e.key(code(KEY_LEFT));
    assert_eq!(e.file().cursor, 1);
    // Overwrite replaces characters but not the line end.
    let mut e = Editor::new("abc\nd".as_bytes().to_vec(), "", false);
    e.key(code(KEY_INSERT));
    typed(&mut e, "XYZW");
    assert_eq!(text(&e), "XYZW\nd");
    // Tab, PgDn, Ctrl+End.
    let long: String = (1..=100).map(|n| format!("line {}\n", n)).collect();
    let mut e = Editor::new(long.into_bytes(), "", false);
    draw(&mut e, 80, 25);
    e.key(code(KEY_PAGE_DOWN));
    assert_eq!(e.file().line(), 22);
    e.key(ctrl_code(KEY_END));
    assert_eq!(e.file().line(), 100);
    e.key(code(KEY_TAB));
    assert!(text(&e).ends_with("line 100\n\t"));
}

#[test]
fn key_bar_follows_the_modifiers() {
    let mut e = Editor::new(b"text".to_vec(), "ram:a.txt", false);
    let bar = |e: &mut Editor, modifiers: u8| { e.modifiers = modifiers; draw(e, 100, 10).0[9].clone() };
    assert!(bar(&mut e, 0).starts_with("1Help     2Save     3"), "{}", bar(&mut e, 0));
    let shifted = bar(&mut e, MOD_SHIFT);
    assert!(shifted.contains("2Save as") && shifted.contains("7Next") && !shifted.contains("Help"), "{}", shifted);
    assert!(bar(&mut e, MOD_CTRL).contains("7Replace"));
    assert!(bar(&mut e, MOD_ALT).contains("8Go to"));
    assert!(bar(&mut e, MOD_CTRL | MOD_SHIFT).starts_with("1Help"), "two modifiers: the plain bar");
}

#[test]
fn read_only_refuses_changes() {
    let mut e = Editor::new(b"boot file".to_vec(), "kernel.elf", true);
    // It says so at once, and READ-ONLY stays in the status line.
    let (screen, _, _) = draw(&mut e, 100, 10);
    assert!(screen[9].starts_with("READ-ONLY: this file cannot be changed here"), "{}", screen[9]);
    typed(&mut e, "x");
    e.key(code(KEY_DELETE));
    e.key(ctrl('v'));
    assert_eq!(text(&e), "boot file");
    assert!(e.notice.as_deref().unwrap().contains("READ-ONLY"));
    let (screen, cells, _) = draw(&mut e, 100, 10);
    let at = screen[0][..screen[0].find("READ-ONLY").expect("READ-ONLY in the status line")].chars().count();
    assert_eq!(cells[at].style, CLASSIC.error, "it stands out");
    // Save as elsewhere is allowed.
    e.key(fmod(2, MOD_SHIFT));
    assert!(e.status().contains("DIALOG=SAVEAS"));
    for _ in 0..20 { e.key(code(KEY_BACKSPACE)); }
    typed(&mut e, "ram:copy.elf");
    assert_eq!(e.key(enter()), Outcome::Save(String::from("ram:copy.elf")));
    e.saved("ram:copy.elf", Ok(9));
    assert!(!e.file().read_only);
    assert_eq!(e.file().path, "ram:copy.elf");
    typed(&mut e, "!");
    assert_eq!(text(&e), "!boot file");
}

// 000-APP-0063: the line under the text is green for what was done (saved, replaced), red for a problem.
#[test]
fn a_save_is_green_and_a_failure_red() {
    let mut e = Editor::new(Vec::new(), "ram:new.txt", false);
    typed(&mut e, "text");
    e.saved("ram:new.txt", Err(String::from("the disk is full")));
    let (screen, cells, _) = draw(&mut e, 80, 25);
    assert!(screen[24].starts_with("Not saved") && cells[24 * 80].style == CLASSIC.error, "{}", screen[24]);
    e.saved("ram:new.txt", Ok(4));
    let (screen, cells, _) = draw(&mut e, 80, 25);
    assert!(screen[24].starts_with("Saved 4 bytes") && cells[24 * 80].style == CLASSIC.ok, "{}", screen[24]);
    assert_ne!(CLASSIC.ok, CLASSIC.error);
    e.key(f(7));
    typed(&mut e, "нет");
    e.key(enter());
    let (screen, cells, _) = draw(&mut e, 80, 25);
    assert!(screen[24].starts_with("Not found") && cells[24 * 80].style == CLASSIC.error, "{}", screen[24]);
}

#[test]
fn saving_quitting_and_dialogs() {
    let mut e = Editor::new(Vec::new(), "", false);
    // Quit with nothing changed.
    assert_eq!(e.key(f(10)), Outcome::Quit);
    typed(&mut e, "Привет");
    // F2 on a new text asks for a name.
    assert_eq!(e.key(f(2)), Outcome::Redraw);
    assert!(e.status().contains("DIALOG=SAVEAS"));
    typed(&mut e, "ram:new.txt");
    assert_eq!(e.key(enter()), Outcome::Save(String::from("ram:new.txt")));
    e.saved("ram:new.txt", Err(String::from("the disk is full")));
    assert!(e.file().buffer.modified());
    assert!(e.notice.as_deref().unwrap().contains("Not saved"));
    // F10 with changes: Save / Don't save / Cancel; Save without a name asks for one first.
    assert_eq!(e.key(f(10)), Outcome::Redraw);
    assert!(e.status().contains("DIALOG=UNSAVED"));
    assert_eq!(e.key(enter()), Outcome::Redraw);
    assert!(e.status().contains("DIALOG=SAVEAS"));
    typed(&mut e, "ram:new.txt");
    assert_eq!(e.key(enter()), Outcome::Save(String::from("ram:new.txt")));
    assert_eq!(e.saved("ram:new.txt", Err(String::from("denied"))), Outcome::Redraw, "the program stays when the save fails");
    assert!(e.status().contains("DIALOG=NONE"));
    e.key(f(10));
    e.key(code(KEY_RIGHT));
    assert_eq!(e.key(enter()), Outcome::Quit);
    let mut e = Editor::new(Vec::new(), "", false);
    typed(&mut e, "Привет");
    e.key(f(10));
    e.key(code(KEY_RIGHT)); e.key(code(KEY_RIGHT));
    assert_eq!(e.key(enter()), Outcome::Redraw);
    assert!(e.status().contains("DIALOG=NONE"));
    e.key(code(KEY_ESC)); // Esc quits like F10: the dialog again, Esc there cancels
    assert!(e.status().contains("DIALOG=UNSAVED"));
    e.key(code(KEY_ESC));
    assert!(e.status().contains("DIALOG=NONE"));
    // Saved from that dialog, the editor ends.
    let mut leaving = Editor::new(b"a".to_vec(), "ram:a.txt", false);
    typed(&mut leaving, "b");
    leaving.key(f(10));
    assert_eq!(leaving.key(enter()), Outcome::Save(String::from("ram:a.txt")));
    assert_eq!(leaving.saved("ram:a.txt", Ok(2)), Outcome::Quit);
    // Once saved under a name, F2 saves directly.
    e.key(f(2));
    typed(&mut e, "ram:new.txt");
    assert_eq!(e.key(enter()), Outcome::Save(String::from("ram:new.txt")));
    e.saved("ram:new.txt", Ok(12));
    assert!(!e.file().buffer.modified());
    typed(&mut e, "!");
    assert_eq!(e.key(f(2)), Outcome::Save(String::from("ram:new.txt")));
    e.saved("ram:new.txt", Ok(13));
    assert_eq!(e.key(f(10)), Outcome::Quit);
}

#[test]
fn find_replace_goto_and_menu() {
    let mut e = Editor::new("alpha beta\nГамма beta\nend".as_bytes().to_vec(), "x.txt", false);
    e.key(f(7));
    typed(&mut e, "BETA");
    e.key(enter());
    assert_eq!(e.file().selection(), Some((6, 10)));
    e.key(fmod(7, MOD_SHIFT));
    let at = "alpha beta\nГамма ".len();
    assert_eq!(e.file().selection(), Some((at, at + 4)));
    e.key(fmod(7, MOD_SHIFT));
    assert_eq!(e.file().selection(), Some((6, 10))); // wrapped
    e.key(f(7));
    for _ in 0..10 { e.key(code(KEY_BACKSPACE)); }
    typed(&mut e, "нет");
    e.key(enter());
    assert!(e.notice.as_deref().unwrap().contains("Not found"));
    // Ctrl+F7: replace all, one undo step.
    e.key(fmod(7, MOD_CTRL));
    for _ in 0..10 { e.key(code(KEY_BACKSPACE)); }
    typed(&mut e, "гамма");
    e.key(enter());
    typed(&mut e, "delta");
    e.key(enter());
    assert_eq!(text(&e), "alpha beta\ndelta beta\nend");
    assert!(e.notice.as_deref().unwrap().contains("Replaced 1"));
    e.key(ctrl('u'));
    assert_eq!(text(&e), "alpha beta\nГамма beta\nend");
    // Alt+F8: go to line.
    e.key(fmod(8, MOD_ALT));
    typed(&mut e, "3");
    e.key(enter());
    assert_eq!(e.file().line(), 2);
    e.key(fmod(8, MOD_ALT));
    typed(&mut e, "x");
    e.key(enter());
    assert!(e.notice.is_some());
    // F9: Edit → Select all, then Options → overwrite.
    e.key(f(9));
    assert!(e.status().contains("MENU=1"));
    e.key(code(KEY_RIGHT));
    for _ in 0..5 { e.key(code(KEY_DOWN)); }
    e.key(enter());
    assert_eq!(e.file().selection(), Some((0, e.file().buffer.len())));
    e.key(f(9));
    e.key(code(KEY_LEFT));
    e.key(code(KEY_DOWN));
    e.key(enter());
    assert!(e.overwrite);
    // F1: the keys.
    e.key(f(1));
    assert!(e.status().contains("DIALOG=HELP"));
    e.key(code(KEY_ESC));
    assert!(e.status().contains("DIALOG=NONE"));
}

#[test]
fn draws_text_status_and_dialogs() {
    let mut bytes = "Привет\tмир\nline ".as_bytes().to_vec();
    bytes.extend_from_slice(b"\xFFtwo\n"); // an invalid byte in the middle of the second line
    let mut e = Editor::new(bytes, "ram:hello.txt", false);
    let (screen, cells, cursor) = draw(&mut e, 80, 25);
    assert!(screen[0].contains("ram:hello.txt"));
    assert!(screen[0].contains("Ln 1 Col 1"));
    assert!(screen[0].contains("LF"));
    assert!(screen[1].starts_with("Привет  мир")); // the tab expands to column 8
    assert!(screen[2].starts_with("line \u{FFFD}"));
    assert_eq!(cells[2 * 80 + 5].style, CLASSIC.error);
    assert!(screen[24].contains("Save") && screen[24].contains("Quit"));
    assert_eq!(cursor, Some((0, 1)));
    // A selection is drawn selected.
    e.key(shift(KEY_RIGHT)); e.key(shift(KEY_RIGHT));
    let (_, cells, _) = draw(&mut e, 80, 25);
    assert_eq!(cells[80].style, CLASSIC.selected);
    assert_eq!(cells[81].style, CLASSIC.selected);
    assert_ne!(cells[82].style, CLASSIC.selected);
    // Modified, overwrite and read-only show in the status line.
    typed(&mut e, "Й");
    e.key(code(KEY_INSERT));
    let (screen, _, cursor) = draw(&mut e, 80, 25);
    assert!(screen[0].contains("*") && screen[0].contains("OVR"));
    assert_eq!(cursor, Some((1, 1)));
    // A long line scrolls horizontally to keep the cursor visible.
    let long = "x".repeat(200);
    let mut e = Editor::new(long.into_bytes(), "", false);
    e.key(code(KEY_END));
    let (screen, _, cursor) = draw(&mut e, 40, 10);
    assert_eq!(cursor, Some((39, 1)));
    assert!(screen[0].contains("(new)"));
    // Many lines scroll vertically.
    let many: String = (1..=50).map(|n| format!("row {}\n", n)).collect();
    let mut e = Editor::new(many.into_bytes(), "", false);
    e.key(ctrl_code(KEY_END));
    let (screen, _, cursor) = draw(&mut e, 40, 10);
    assert_eq!(cursor, Some((0, 8)));
    assert!(screen[7].starts_with("row 50"));
    // Every dialog and the menu draw on small and large grids.
    for (cols, rows) in [(20, 6), (40, 12), (80, 25), (160, 50)] {
        let mut e = Editor::new("text\n".as_bytes().to_vec(), "f.txt", false);
        typed(&mut e, "a");
        for keys in [vec![f(1)], vec![f(7)], vec![fmod(7, MOD_CTRL)], vec![fmod(8, MOD_ALT)],
                     vec![fmod(2, MOD_SHIFT)], vec![f(10)], vec![f(9), code(KEY_RIGHT), code(KEY_DOWN)]] {
            for key in keys { e.key(key); }
            let (screen, _, _) = draw(&mut e, cols, rows);
            assert_eq!(screen.len(), rows);
            e.dialog = None; e.menu.open = false;
        }
    }
    let mut e = Editor::new(Vec::new(), "", false);
    e.key(f(10));
    typed(&mut e, "q");
    e.key(f(10));
    let (screen, _, _) = draw(&mut e, 80, 25);
    assert!(screen_has(&screen, "Don't save"));
}

#[test]
fn quit_from_the_menu_and_the_key_bar() {
    // Issue u013: File > Quit (Enter or a click), F10 with the menu open, and a click on the key bar's "10 Quit" all
    // do what F10 does: an unchanged file ends the editor, a changed one asks first.
    let fresh = || { let mut e = Editor::new(b"one\ntwo\n\tthree\n".to_vec(), "ram:a.txt", false); draw(&mut e, 80, 25); e };
    let mut editor = fresh();
    editor.key(f(9));
    editor.key(code(KEY_UP));
    assert_eq!(editor.key(enter()), Outcome::Quit, "File > Quit with Enter");
    let mut editor = fresh();
    editor.key(f(9));
    assert_eq!(editor.key(f(10)), Outcome::Quit, "F10 while the menu is open, as the item says");
    let mut editor = fresh();
    editor.key(f(9));
    let (screen, _, _) = draw(&mut editor, 80, 25);
    let row = screen.iter().position(|l| l.contains("Quit  F10")).expect("the File menu is drawn");
    let column = screen[row].find("Quit").map(|byte| screen[row][..byte].chars().count()).unwrap();
    assert_eq!(editor.pointer(column, row, 0, 0), Outcome::Redraw, "the mouse over Quit highlights it");
    assert_eq!(editor.menu.item, 5);
    assert_eq!(editor.pointer(column + 1, row, 0, 0), Outcome::Ignored, "moving over the same item changes nothing");
    assert_eq!(editor.pointer(column, row, POINTER_LEFT as u8, 0), Outcome::Quit, "File > Quit clicked");
    let mut editor = fresh();
    assert_eq!(editor.pointer(75, 24, POINTER_LEFT as u8, 0), Outcome::Quit, "10 Quit clicked on the key bar");
    let mut editor = fresh();
    typed(&mut editor, "x");
    assert_eq!(editor.pointer(75, 24, POINTER_LEFT as u8, 0), Outcome::Redraw, "a changed text asks first");
    assert!(editor.dialog.is_some());
    // A click on a menu title opens it, elsewhere closes it; a click in the text puts the cursor there; the wheel.
    let mut editor = fresh();
    editor.key(f(9));
    editor.pointer(0, 0, 0, 0);
    let (screen, _, _) = draw(&mut editor, 80, 25);
    let edit_title = screen[0].find("Edit").map(|byte| screen[0][..byte].chars().count()).unwrap();
    assert_eq!(editor.pointer(edit_title, 0, POINTER_LEFT as u8, 0), Outcome::Redraw);
    assert!(editor.menu.open && editor.menu.menu == 1, "the Edit menu");
    editor.pointer(edit_title, 0, 0, 0);
    assert_eq!(editor.pointer(60, 20, POINTER_LEFT as u8, 0), Outcome::Redraw);
    assert!(!editor.menu.open, "closed by a click outside it");
    editor.pointer(60, 20, 0, 0);
    editor.pointer(6, 3, POINTER_LEFT as u8, 0);
    assert_eq!(editor.file().cursor, b"one\ntwo\n\tth".len(), "row 3 is the third line; column 6 is inside \"three\" after the tab");
    editor.pointer(6, 3, 0, 0);
    editor.pointer(0, 1, POINTER_LEFT as u8, 0);
    assert_eq!(editor.file().cursor, 0);
    editor.pointer(0, 1, 0, 0);
    assert_eq!(editor.pointer(0, 1, 0, 1), Outcome::Redraw);
    assert_eq!(editor.file().line(), 3, "one wheel step: three lines down (the last, empty line after the final newline)");
}

#[test]
fn syntax_colours() {
    // T4: a file in its language's colours; a comment opened on one line colours the next until an edit closes it.
    use tui::syntax::{style, Kind};
    let (keyword, comment) = (style(&CLASSIC, Kind::Keyword), style(&CLASSIC, Kind::Comment));
    let mut e = Editor::new(b"fn a() {}\n/* c\nfn b() {}\n".to_vec(), "ram:x.rs", false);
    let (screen, cells, _) = draw(&mut e, 80, 25);
    assert!(screen[0].contains("Rust"), "{}", screen[0]);
    assert_eq!(cells[80].style, keyword);
    assert_eq!(cells[2 * 80].style, comment);
    assert_eq!(cells[3 * 80].style, comment);
    e.key(code(KEY_DOWN)); e.key(code(KEY_END));
    typed(&mut e, " */");
    let (_, cells, _) = draw(&mut e, 80, 25);
    assert_eq!(cells[2 * 80 + 6].style, comment);
    assert_eq!(cells[3 * 80].style, keyword);
    e.key(ctrl('u'));
    let (_, cells, _) = draw(&mut e, 80, 25);
    assert_eq!(cells[3 * 80].style, comment);
    // The selection still shows over the colours.
    e.key(code(KEY_HOME)); e.key(shift(KEY_RIGHT));
    let (_, cells, _) = draw(&mut e, 80, 25);
    assert_eq!(cells[2 * 80].style, CLASSIC.selected);
    // F9 Options → syntax colours: off, then on again.
    let toggle = |e: &mut Editor| { e.key(f(9)); e.key(code(KEY_LEFT)); e.key(code(KEY_DOWN)); e.key(code(KEY_DOWN)); e.key(enter()); };
    toggle(&mut e);
    let (screen, cells, _) = draw(&mut e, 80, 25);
    assert!(!e.colours && !screen[0].contains("Rust"));
    assert_eq!(cells[80].style, CLASSIC.panel);
    toggle(&mut e);
    assert!(e.colours);
    // Every line deleted: the states left are dropped.
    e.key(ctrl('a')); e.key(code(KEY_DELETE));
    let (_, cells, _) = draw(&mut e, 80, 25);
    assert_eq!(cells[80].style, CLASSIC.panel);
    typed(&mut e, "let x = 1;");
    let (_, cells, _) = draw(&mut e, 80, 25);
    assert_eq!(cells[80].style, keyword);
    // Saved as a text file: no language.
    e.saved("ram:x.txt", Ok(10));
    let (screen, cells, _) = draw(&mut e, 80, 25);
    assert!(e.file().syntax.is_none() && !screen[0].contains("Rust"));
    assert_eq!(cells[80].style, CLASSIC.panel);
}

#[test]
fn copy_and_paste_go_through_the_system_clipboard_when_the_program_holds_it() {
    // 000-APP-0032: without the system clipboard Ctrl+C, X and V keep the editor's own copy, as before; with it, copy and
    // cut give the text to the program (and keep it), and paste asks the program, which gives a text or falls back.
    let mut own = Editor::new(b"alpha beta".to_vec(), "ram:a.txt", false);
    own.key(ctrl('a'));
    assert_eq!(own.key(ctrl('c')), Outcome::Redraw);
    own.key(code(KEY_END));
    assert_eq!(own.key(ctrl('v')), Outcome::Redraw);
    assert_eq!(own.file().buffer.text(), b"alpha betaalpha beta");
    let mut e = Editor::new(b"alpha beta".to_vec(), "ram:a.txt", false);
    e.system = true;
    e.key(ctrl('a'));
    assert_eq!(e.key(ctrl('c')), Outcome::Copy(b"alpha beta".to_vec()));
    assert_eq!(e.key(ctrl('x')), Outcome::Copy(b"alpha beta".to_vec()));
    assert_eq!(e.file().buffer.text(), b"", "cut");
    assert_eq!(e.key(ctrl('v')), Outcome::Paste);
    e.paste_text("Жук".as_bytes());
    assert_eq!(e.file().buffer.text(), "Жук".as_bytes());
    // The clipboard did not answer: the editor's own copy, which the last copy and paste kept.
    assert_eq!(e.key(ctrl('v')), Outcome::Paste);
    e.paste();
    assert_eq!(e.file().buffer.text(), "ЖукЖук".as_bytes());
    // Nothing selected: no copy is asked; a read-only file pastes nothing.
    assert_eq!(e.key(ctrl('c')), Outcome::Redraw);
    let mut ro = Editor::new(b"x".to_vec(), "a.txt", true);
    ro.system = true;
    assert_eq!(ro.key(ctrl('v')), Outcome::Redraw);
    ro.paste_text(b"y");
    assert_eq!(ro.file().buffer.text(), b"x");
}

// 257-APP-0285: several files at once, in one pane or two.

fn names(names: &[(&str, bool)]) -> Vec<Entry> { names.iter().map(|&(name, dir)| Entry { name: String::from(name), dir }).collect() }
fn three() -> Editor {
    let mut e = Editor::new(b"alpha\n".to_vec(), "data/a.txt", false);
    e.open(b"beta\n".to_vec(), "data/b.rs", false);
    e.open(b"gamma\n".to_vec(), "data/sub/c.txt", true);
    e
}

#[test]
fn several_files_are_open_at_once() {
    let mut e = three();
    assert_eq!((e.files().len(), e.file().path.as_str()), (3, "data/sub/c.txt"));
    assert!(e.status().ends_with("FILE=3/3"), "{}", e.status());
    assert!(e.notice.as_deref().unwrap().contains("READ-ONLY"));
    // Each keeps its text, its place, its undo and whether it was changed.
    e.key(ctrl_code(KEY_PAGE_DOWN));
    assert_eq!(e.file().path, "data/a.txt", "the first after the last");
    typed(&mut e, "1");
    e.key(ctrl_code(KEY_PAGE_DOWN));
    e.key(code(KEY_END));
    typed(&mut e, "2");
    e.key(ctrl_code(KEY_PAGE_UP));
    assert_eq!((text(&e).as_str(), e.file().cursor), ("1alpha\n", 1));
    e.key(ctrl('u'));
    assert_eq!((text(&e).as_str(), e.file().buffer.modified()), ("alpha\n", false));
    e.key(ctrl_code(KEY_PAGE_DOWN));
    assert_eq!((text(&e).as_str(), e.file().cursor, e.file().buffer.modified()), ("beta2\n", 5, true));
    // The tabs: names, the changed one marked, the active one in the colour of a selection, each taken with the mouse.
    let (screen, cells, cursor) = draw(&mut e, 80, 25);
    assert!(screen[1].starts_with(" a.txt   b.rs*   c.txt "), "{}", screen[1]);
    assert!(screen[0].contains("data/b.rs") && screen[0].contains("Rust") && screen[2].starts_with("beta2"));
    assert_eq!((cells[80 + 9].style == CLASSIC.selected, cells[80 + 1].style == CLASSIC.selected, cursor), (true, false, Some((5, 2))));
    assert_eq!(e.pointer(18, 1, POINTER_LEFT as u8, 0), Outcome::Redraw);
    assert_eq!(e.file().path, "data/sub/c.txt");
    e.pointer(18, 1, 0, 0);
    // One copied is pasted into another.
    e.key(ctrl('a')); e.key(ctrl('c'));
    e.key(ctrl_code(KEY_PAGE_DOWN));
    e.key(ctrl('v'));
    assert_eq!(text(&e), "gamma\nalpha\n");
    // More tabs than there is room for: the active one is among them.
    for n in 0..20 { e.open(b"x".to_vec(), &format!("data/file{n:02}.txt"), false); }
    for shown in [22, 11, 0] {
        while !e.status().contains(&format!("FILE={}/", shown + 1)) { e.key(ctrl_code(KEY_PAGE_UP)); }
        let own = e.file().name().to_string();
        let (screen, _, _) = draw(&mut e, 60, 12);
        assert!(screen[1].contains(&own), "{own} in {}", screen[1]);
    }
}

#[test]
fn a_file_is_open_once_and_an_untouched_text_makes_way() {
    let mut e = Editor::new(Vec::new(), "", false);
    e.open(b"one".to_vec(), "ram:one.txt", false);
    assert_eq!((e.files().len(), e.file().path.as_str()), (1, "ram:one.txt"), "in place of the empty text");
    e.open(b"two".to_vec(), "ram:two.txt", false);
    typed(&mut e, "!");
    // Opened again under a name of other letters' cases: shown as it is here, not read anew.
    e.key(ctrl_code(KEY_PAGE_UP));
    e.open(b"two".to_vec(), "ram:TWO.txt", false);
    assert_eq!((e.files().len(), text(&e).as_str()), (2, "!two"));
    // Not saved over a file that is open too.
    e.key(fmod(2, MOD_SHIFT));
    for _ in 0..20 { e.key(code(KEY_BACKSPACE)); }
    typed(&mut e, "ram:One.txt");
    assert_eq!(e.key(enter()), Outcome::Redraw);
    assert!(e.notice.as_deref().unwrap().contains("is open here too"));
    assert!(e.file().buffer.modified() && e.file().path == "ram:two.txt");
    // The store's volumes tell the cases apart: two files there.
    let mut store = Editor::new(b"a".to_vec(), "notes:docs/a.txt", false);
    store.open(b"A".to_vec(), "NOTES:/docs/A.txt", false);
    assert_eq!(store.files().len(), 2);
    store.open(b"?".to_vec(), "Notes:docs/a.txt", false);
    assert_eq!((store.files().len(), store.file().path.as_str()), (2, "notes:docs/a.txt"));
    store.listed("notes:docs", names(&[("A.TXT", false), ("a.txt", false)]));
    typed(&mut store, "a.txt");
    store.key(enter());
    assert_eq!((store.files().len(), store.file().path.as_str()), (2, "notes:docs/a.txt"));
    // The files together are kept within a bound: lines count four bytes each.
    let newlines = vec![b'\n'; 6 << 20];
    e.open(newlines.clone(), "ram:lines.txt", false);
    assert_eq!((e.files().len(), e.file().buffer.line_count()), (3, (6 << 20) + 1));
    e.open(newlines, "ram:more.txt", false);
    assert_eq!(e.files().len(), 3);
    assert!(e.notice.as_deref().unwrap().contains("more than 32 MiB together"), "{:?}", e.notice);
}

#[test]
fn files_are_closed_and_left_one_by_one() {
    let mut e = three();
    // An unchanged one closes at once, and the one before it is shown.
    assert_eq!(e.key(f(8)), Outcome::Redraw);
    assert_eq!((e.files().len(), e.file().path.as_str()), (2, "data/b.rs"));
    typed(&mut e, "x");
    assert_eq!(e.key(f(8)), Outcome::Redraw);
    assert!(e.status().contains("DIALOG=UNSAVED"));
    e.key(code(KEY_ESC));
    assert_eq!(e.files().len(), 2);
    e.key(f(8));
    assert_eq!(e.key(enter()), Outcome::Save(String::from("data/b.rs")));
    assert_eq!(e.saved("data/b.rs", Ok(6)), Outcome::Redraw);
    assert_eq!((e.files().len(), e.file().path.as_str()), (1, "data/a.txt"));
    // The last one closes the editor; its changes may be given up.
    typed(&mut e, "x");
    e.key(f(8));
    e.key(code(KEY_RIGHT));
    assert_eq!(e.key(enter()), Outcome::Quit);
    // Quitting asks for each changed file, whichever is shown.
    let changed = || { let mut e = three(); for _ in 0..2 { e.key(ctrl_code(KEY_PAGE_UP)); typed(&mut e, "x"); } e.key(ctrl_code(KEY_PAGE_UP)); e };
    let mut e = changed();
    assert_eq!(e.file().path, "data/sub/c.txt");
    assert_eq!(e.key(f(10)), Outcome::Redraw);
    assert_eq!((e.file().path.as_str(), e.status().contains("DIALOG=UNSAVED")), ("data/a.txt", true));
    assert_eq!(e.key(enter()), Outcome::Save(String::from("data/a.txt")));
    assert_eq!(e.saved("data/a.txt", Ok(7)), Outcome::Redraw);
    assert_eq!((e.file().path.as_str(), e.status().contains("DIALOG=UNSAVED")), ("data/b.rs", true));
    e.key(code(KEY_RIGHT));
    assert_eq!(e.key(enter()), Outcome::Quit);
    // Cancelled at the second: what was given up at the first is asked again.
    let mut e = changed();
    e.key(f(10)); e.key(code(KEY_RIGHT)); e.key(enter());
    assert_eq!(e.file().path, "data/b.rs");
    e.key(code(KEY_ESC));
    assert_eq!((e.files().len(), e.files().iter().filter(|file| file.buffer.modified()).count()), (3, 2));
    e.key(f(10));
    assert!(e.status().contains("DIALOG=UNSAVED"));
    e.key(code(KEY_RIGHT)); e.key(enter());
    assert!(e.status().contains("DIALOG=UNSAVED") && e.file().path == "data/a.txt");
    // A save that failed stops it as well.
    let mut e = changed();
    e.key(f(10)); e.key(enter());
    assert_eq!(e.saved("data/a.txt", Err(String::from("the disk is full"))), Outcome::Redraw);
    assert!(e.status().contains("DIALOG=NONE") && e.notice.as_deref().unwrap().contains("the disk is full"));
}

#[test]
fn a_file_is_chosen_from_its_directory() {
    let mut e = Editor::new(b"a".to_vec(), "data/notes/a.txt", false);
    assert_eq!(e.root, "data/notes");
    e.root = String::from("data");
    assert_eq!(e.key(f(3)), Outcome::List(String::from("data/notes")));
    let inside = [("Beta.txt", false), ("alphabet.txt", false), ("old", true), ("be.txt", false), ("Ёлка.txt", false)];
    e.listed("data/notes", names(&inside));
    let (screen, _, cursor) = draw(&mut e, 80, 25);
    let row = |screen: &[String], text: &str| screen.iter().rposition(|l| l.contains(text)).unwrap_or_else(|| panic!("{text} in {screen:#?}"));
    let top = row(&screen, " ../");
    assert_eq!([" old/", " alphabet.txt", " be.txt", " Beta.txt", " Ёлка.txt"].map(|name| row(&screen, name) - top), [1, 2, 3, 4, 5]);
    assert!(screen_has(&screen, "Open: data/notes") && cursor.is_some());
    // The parent, and there the way up ends where the program may go.
    assert_eq!(e.key(enter()), Outcome::List(String::from("data")));
    e.listed("data", names(&[("notes", true)]));
    let (screen, _, _) = draw(&mut e, 80, 25);
    assert!(!screen_has(&screen, "../") && screen_has(&screen, " notes/"));
    assert_eq!(e.key(enter()), Outcome::List(String::from("data/notes")));
    // What is typed narrows the list: names that begin with it first, then those that hold it, then a new file's name.
    e.listed("data/notes", names(&inside));
    typed(&mut e, "bE");
    let (screen, _, _) = draw(&mut e, 80, 25);
    let top = row(&screen, " be.txt");
    assert_eq!([" Beta.txt", " alphabet.txt", " bE   (as typed)"].map(|name| row(&screen, name) - top), [1, 2, 3]);
    e.key(code(KEY_DOWN));
    assert_eq!(e.key(enter()), Outcome::Open(String::from("data/notes/Beta.txt")));
    // Its very name comes first, and is no new one.
    e.listed("data/notes", names(&[("a.txt.old", false), ("b.txt", false), ("a.txt", false), ("aa.txt", false)]));
    typed(&mut e, "b.TXT");
    let (screen, _, _) = draw(&mut e, 80, 25);
    assert!(!screen_has(&screen, "(as typed)"));
    assert_eq!(e.key(enter()), Outcome::Open(String::from("data/notes/b.txt")));
    // A new name, a path below, a path from the root, a directory typed, the parent typed.
    for (typing, outcome) in [("new.txt", Outcome::Open("data/notes/new.txt".into())), ("old/x.txt", Outcome::Open("data/notes/old/x.txt".into())), ("Data/x.txt", Outcome::Open("Data/x.txt".into())),
                              ("ram:x.txt", Outcome::Open("ram:x.txt".into())), ("old/", Outcome::List("data/notes/old".into())), ("..", Outcome::List("data".into()))] {
        e.listed("data/notes", names(&[]));
        typed(&mut e, typing);
        assert_eq!(e.key(enter()), outcome, "{typing}");
    }
    // One that is open is shown; the mouse takes a row, the wheel moves along the list.
    e.open(b"b".to_vec(), "data/notes/b.txt", false);
    let many: Vec<String> = (0..60).map(|n| format!("n{n:02}.txt")).collect();
    e.listed("data/notes", many.iter().map(|name| Entry { name: name.clone(), dir: false }).chain(names(&[("a.txt", false)])).collect());
    let (screen, _, _) = draw(&mut e, 80, 25);
    let at = row(&screen, " a.txt");
    assert_eq!(e.pointer(20, at, POINTER_LEFT as u8, 0), Outcome::Redraw);
    assert_eq!((e.file().path.as_str(), e.files().len(), e.dialog.is_none()), ("data/notes/a.txt", 2, true));
    e.pointer(20, at, 0, 0);
    e.listed("data/notes", many.iter().map(|name| Entry { name: name.clone(), dir: false }).collect());
    draw(&mut e, 80, 25);
    for _ in 0..30 { e.pointer(20, at, 0, 1); }
    let (screen, _, _) = draw(&mut e, 80, 25);
    assert!(screen_has(&screen, " n59.txt"));
    assert_eq!(e.key(enter()), Outcome::Open(String::from("data/notes/n59.txt")));
    // A directory that could not be listed.
    e.refused(String::from("data/x: denied"));
    assert!(e.notice.as_deref().unwrap().contains("denied") && !e.done);
}

#[test]
fn the_open_files_are_chosen_from_a_list() {
    let mut e = three();
    e.key(f(4));
    let (screen, _, _) = draw(&mut e, 80, 25);
    let row = screen.iter().position(|l| l.contains("data/a.txt")).unwrap();
    assert!(screen[row + 1].contains("data/b.rs") && screen[row + 2].contains("data/sub/c.txt"));
    e.key(code(KEY_UP));
    e.key(enter());
    assert_eq!(e.file().path, "data/b.rs");
    e.key(f(4));
    draw(&mut e, 80, 25);
    assert_eq!(e.pointer(30, row, POINTER_LEFT as u8, 0), Outcome::Redraw);
    assert_eq!((e.file().path.as_str(), e.dialog.is_none()), ("data/a.txt", true));
}

#[test]
fn two_panes_show_one_file_or_two() {
    let long: String = (1..=100).map(|n| format!("line {n}\n")).collect();
    let mut e = Editor::new(long.into_bytes(), "data/long.txt", false);
    draw(&mut e, 81, 25);
    e.key(f(5));
    assert_eq!(e.split, Split::Beside);
    e.key(ctrl_code(KEY_END));
    let (screen, _, cursor) = draw(&mut e, 81, 25);
    // The left pane at the end, the right one at the start of the same file; a line above each says where.
    assert!(screen[1].contains(" 101:1 long.txt ") && screen[1].chars().skip(41).collect::<String>().contains(" 1:1 long.txt "), "{}", screen[1]);
    let column = |screen: &[String], y: usize, from: usize| screen[y].chars().skip(from).take(40).collect::<String>().trim_end().to_string();
    assert_eq!((column(&screen, 2, 0).as_str(), column(&screen, 2, 41).as_str(), cursor), ("line 80", "line 1", Some((0, 23))));
    assert!(screen[2..24].iter().all(|l| l.chars().nth(40) == Some('│')));
    // What is typed in one pane shows in the other, whose place stays with its text.
    e.key(f(6));
    assert_eq!(e.file().cursor, 0);
    for _ in 0..4 { e.key(code(KEY_DOWN)); }
    e.key(f(6));
    e.key(ctrl_code(KEY_HOME));
    draw(&mut e, 81, 25);
    typed(&mut e, "new\nlines\n");
    let (screen, _, _) = draw(&mut e, 81, 25);
    assert_eq!((column(&screen, 2, 0).as_str(), column(&screen, 4, 0).as_str()), ("new", "line 1"));
    assert!(screen[1].contains(" 7:1 long.txt* "), "{}", screen[1]);
    e.key(f(6));
    assert_eq!((e.file().line(), e.file().buffer.byte(e.file().cursor)), (6, Some(b'l')));
    typed(&mut e, ">");
    assert!(text(&e).contains("\n>line 5\n"));
    // Below: the same two places, one under the other.
    e.key(f(5));
    assert_eq!(e.split, Split::Below);
    let (screen, _, _) = draw(&mut e, 80, 25);
    assert!(screen[1].contains(" 3:1 long.txt* ─") && screen[13].contains(" 7:2 long.txt* ─"), "{screen:#?}");
    // The mouse: a press gives a pane the keys, the wheel moves the pane under it and leaves the keys where they are.
    e.pointer(2, 3, POINTER_LEFT as u8, 0);
    assert!(e.status().contains("LINE=2 COL=3") && e.status().ends_with("PANE=1 BELOW"), "{}", e.status());
    e.pointer(2, 3, 0, 0);
    e.pointer(2, 15, 0, 1);
    assert!(e.status().contains("LINE=2 COL=3") && e.status().ends_with("PANE=1 BELOW"), "{}", e.status());
    e.key(f(6));
    assert!(e.status().contains("LINE=10 "), "{}", e.status());
    // Another file in this pane; the first pane goes on with its own place, and each has its undo.
    e.open(b"other\n".to_vec(), "data/other.txt", false);
    typed(&mut e, "an");
    let (screen, _, _) = draw(&mut e, 80, 25);
    assert!(screen[1].starts_with(" long.txt*   other.txt* ") && screen[2].contains(" 2:3 long.txt* ") && screen[14].starts_with("another") | screen[15].starts_with("another"), "{screen:#?}");
    e.key(f(6));
    assert!(e.status().contains("LINE=2 COL=3") && e.status().contains("FILE=1/2"));
    // The same file in both again, from the place the other pane has.
    e.key(ctrl_code(KEY_PAGE_DOWN));
    assert_eq!((e.file().path.as_str(), e.file().cursor), ("data/other.txt", 2));
    e.key(ctrl_code(KEY_HOME));
    e.key(f(6));
    assert_eq!(e.file().cursor, 2);
    // Closed there: the whole screen for the file that is left.
    e.key(ctrl('u'));
    e.key(f(8));
    assert_eq!((e.split, e.files().len(), e.file().path.as_str()), (Split::None, 1, "data/long.txt"));
    assert!(e.status().contains("LINE=2 COL=3"), "{}", e.status());
    // F5 a third time: one pane, where the keys were.
    e.key(f(5)); e.key(f(6)); e.key(ctrl_code(KEY_END)); e.key(f(5)); e.key(f(5));
    assert_eq!((e.split, e.file().cursor), (Split::None, e.file().buffer.len()));
}

// Random keys in random panes and files against a plain model of each text; nothing panics, the places stay in the text.
#[test]
fn random_keys_in_two_panes_keep_every_place_in_its_text() {
    let mut seed = 0x2570_2850u64;
    let mut random = |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 20) as usize % n };
    for round in 0..40 {
        let mut e = Editor::new("Привет\r\nмир\r\n\r\nend".as_bytes().to_vec(), "ram:0.rs", false);
        for step in 0..400 {
            let mods = [0, 0, 0, MOD_SHIFT, MOD_CTRL][random(5)];
            match random(12) {
                0..=3 => { e.key(chr(['a', 'Ж', ' ', '\t'][random(4)])); }
                4 => { e.key(enter()); }
                5 => { e.key(code([KEY_BACKSPACE, KEY_DELETE][random(2)])); }
                6 | 7 => { e.key(Key(event([KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_HOME, KEY_END, KEY_PAGE_UP, KEY_PAGE_DOWN][random(8)], 0, mods))); }
                8 => { e.key(f([5, 6][random(2)])); }
                9 => { e.key(ctrl(['u', 'y', 'x', 'v', 'c', 'a'][random(6)])); }
                10 => if random(6) == 0 && e.files().len() < 4 { e.open(b"one\ntwo\n".to_vec(), &format!("ram:{step}.txt"), random(4) == 0); },
                _ => { let (x, y) = (random(50), random(14)); e.pointer(x, y, random(2) as u8 * POINTER_LEFT as u8, random(3) as i32 - 1); }
            }
            // No dialog stays: what it would ask is given up.
            if e.dialog.is_some() { e.key(code(KEY_ESC)); e.dialog = None; }
            e.menu.open = false;
            draw(&mut e, 20 + random(60), 4 + random(20));
            for file in e.files() {
                let text = file.buffer.text();
                let boundary = |at: usize| at <= text.len() && (at == text.len() || text[at] & 0xC0 != 0x80);
                assert!(boundary(file.cursor) && file.anchor.is_none_or(boundary) && file.buffer.marks.iter().all(|&at| boundary(at)), "round {round} step {step}");
                assert_eq!(file.buffer.line_count(), 1 + text.iter().filter(|&&b| b == b'\n').count());
            }
        }
    }
}

#[test]
fn a_drag_selects() {
    let mut e = Editor::new(b"one two\nthree\n".to_vec(), "ram:a.txt", false);
    draw(&mut e, 80, 25);
    e.pointer(4, 1, POINTER_LEFT as u8, 0);
    assert_eq!(e.pointer(4, 1, POINTER_LEFT as u8, 0), Outcome::Ignored);
    assert_eq!(e.pointer(3, 2, POINTER_LEFT as u8, 0), Outcome::Redraw);
    assert_eq!(e.file().selection(), Some((4, 11)));
    // Past the text's edges it goes as far as the pane does.
    e.pointer(0, 0, POINTER_LEFT as u8, 0);
    assert_eq!(e.file().selection(), Some((0, 4)));
    e.pointer(0, 0, 0, 0);
    assert_eq!(e.pointer(5, 2, 0, 0), Outcome::Ignored, "the button is up");
    assert_eq!(e.file().selection(), Some((0, 4)));
}

// 257-APP-0286: expressions, options, replacements that ask, and what they say.

fn labels(e: &mut Editor) -> Vec<String> { draw(e, 80, 25).0 }
fn cleared(e: &mut Editor, text: &str) { e.key(code(KEY_END)); for _ in 0..80 { e.key(code(KEY_BACKSPACE)); } typed(e, text); }
// Turns on the option whose line in the dialog has `name`, with the mouse.
fn option(e: &mut Editor, name: &str) {
    let screen = labels(e);
    let row = screen.iter().position(|line| line.contains(name)).unwrap_or_else(|| panic!("no {name} in {screen:#?}"));
    let column = screen[row][..screen[row].find(name).unwrap()].chars().count();
    let was = screen[row].contains("[x]");
    assert_eq!(e.pointer(column, row, POINTER_LEFT as u8, 0), Outcome::Redraw);
    e.pointer(column, row, 0, 0);
    assert_ne!(labels(e)[row].contains("[x]"), was, "{name}");
}

#[test]
fn an_expression_finds_and_replaces() {
    let mut e = Editor::new("let a = 1;\nlet bc = 22;\nконец\n".as_bytes().to_vec(), "ram:a.txt", false);
    e.key(f(7));
    typed(&mut e, "\\d+");
    // As a text it is not there.
    e.key(enter());
    assert!(e.notice.as_deref().unwrap().starts_with("Not found"));
    // The dialog has the last search; Tab and Space turn the third option on.
    e.key(f(7));
    for _ in 0..3 { e.key(code(KEY_TAB)); }
    e.key(chr(' '));
    let screen = labels(&mut e);
    assert!(screen_has(&screen, "Expression:") && screen_has(&screen, "[x] Regular expression") && screen_has(&screen, "\\d+"), "{screen:#?}");
    e.key(enter());
    assert_eq!(e.file().selection(), Some((8, 9)));
    e.key(fmod(7, MOD_SHIFT));
    assert_eq!(e.file().selection(), Some((20, 22)));
    // Before it, and round the start of the text.
    e.key(fmod(7, MOD_ALT));
    assert_eq!((e.file().selection(), e.notice.is_none()), (Some((8, 9)), true));
    e.key(fmod(7, MOD_ALT));
    assert_eq!(e.file().selection(), Some((20, 22)));
    assert!(e.notice.as_deref().unwrap().contains("from the end"));
    e.key(fmod(7, MOD_SHIFT));
    assert!(e.notice.as_deref().unwrap().contains("from the start"));
    // Replaced with its groups; one step for undo; the place in the text stays.
    e.key(ctrl_code(KEY_END));
    e.key(code(KEY_UP));
    e.key(fmod(7, MOD_CTRL));
    cleared(&mut e, "let (\\w+) = (\\d+);");
    e.key(enter());
    typed(&mut e, "$2 -> $1\\n");
    e.key(enter());
    assert_eq!(text(&e), "1 -> a\n\n22 -> bc\n\nконец\n");
    assert!(e.notice.as_deref().unwrap().contains("Replaced 2"));
    assert_eq!(e.file().line(), 4);
    e.key(ctrl('u'));
    assert_eq!(text(&e), "let a = 1;\nlet bc = 22;\nконец\n");
}

#[test]
fn what_cannot_be_understood_stays_in_the_dialog() {
    let mut e = Editor::new(b"abc".to_vec(), "ram:a.txt", false);
    e.key(fmod(7, MOD_CTRL));
    typed(&mut e, "a(b");
    option(&mut e, "Regular expression");
    // Enter on an option begins; the cursor goes to what is wrong.
    e.key(enter());
    assert!(e.status().contains("DIALOG=REPLACE"));
    let (screen, _, cursor) = draw(&mut e, 80, 25);
    let (x, y) = cursor.unwrap();
    assert!(screen_has(&screen, "a ( without its )"), "{screen:#?}");
    assert_eq!(screen[y].chars().skip(x).take(2).collect::<String>(), "(b");
    e.key(code(KEY_DELETE));
    assert!(!screen_has(&labels(&mut e), "without its"));
    e.key(enter());
    typed(&mut e, "x$1");
    e.key(enter());
    let (screen, _, cursor) = draw(&mut e, 80, 25);
    let (x, y) = cursor.unwrap();
    assert!(screen_has(&screen, "there is no such group") && screen[y].chars().skip(x).take(2).collect::<String>() == "$1", "{screen:#?}");
    assert_eq!(text(&e), "abc");
    for _ in 0..2 { e.key(code(KEY_DELETE)); }
    e.key(enter());
    assert_eq!(text(&e), "xc");
    // The searches made come back with their options.
    e.key(f(7));
    cleared(&mut e, "c");
    option(&mut e, "Regular expression");
    option(&mut e, "Whole words only");
    e.key(enter());
    e.key(f(7));
    assert!(screen_has(&labels(&mut e), "[x] Whole words only"));
    e.key(code(KEY_UP));
    let screen = labels(&mut e);
    assert!(screen_has(&screen, "[ ] Whole words only") && screen_has(&screen, "[x] Regular expression") && screen_has(&screen, "ab"), "{screen:#?}");
    // Past the last one a new one, which stays as it was typed.
    for _ in 0..3 { e.key(code(KEY_DOWN)); }
    typed(&mut e, "new");
    e.key(code(KEY_UP));
    assert!(!screen_has(&labels(&mut e), "new"));
    e.key(code(KEY_DOWN));
    assert!(screen_has(&labels(&mut e), "new"));
    e.key(code(KEY_ESC));
    // Whole words of a text, capitals that differ.
    let mut e = Editor::new(b"cat Cat concat cat".to_vec(), "ram:a.txt", false);
    e.key(fmod(7, MOD_CTRL));
    typed(&mut e, "cat");
    option(&mut e, "Whole words only");
    option(&mut e, "letters differ");
    for _ in 0..6 { e.key(code(KEY_UP)); } // to the first line; with no search made, Up does nothing there
    assert!(!screen_has(&labels(&mut e), "Only in the selection"), "nothing is selected");
    e.key(enter());
    typed(&mut e, "$1\\n");
    e.key(enter());
    assert_eq!(text(&e), "$1\\n Cat concat $1\\n", "without an expression it is put as it is written");
}

#[test]
fn a_replacement_asks_at_each_place_and_stays_in_the_selection() {
    let fresh = || Editor::new("aa aa aa\naa aa\naa".as_bytes().to_vec(), "ram:a.txt", false);
    let begin = |e: &mut Editor, find: &str, with: &str, options: &[&str]| {
        e.key(fmod(7, MOD_CTRL));
        cleared(e, find);
        e.key(enter());
        cleared(e, with);
        for name in options { option(e, name); }
        e.key(enter());
    };
    let mut e = fresh();
    e.key(code(KEY_RIGHT)); e.key(code(KEY_RIGHT));
    // From the cursor on: yes, no, all.
    begin(&mut e, "aa", "aab", &["Ask at each place"]);
    let (screen, cells, _) = draw(&mut e, 80, 25);
    assert!(screen[24].starts_with(" Replace this? [ Yes ] [ No ] [ All ] [ Stop ]"), "{}", screen[24]);
    assert_ne!(cells[24 * 80 + 17].style, cells[24 * 80 + 25].style, "the answer Enter gives stands out");
    assert!(e.status().contains("DIALOG=ASK"));
    assert_eq!(e.file().selection(), Some((3, 5)));
    e.key(chr('y'));
    assert_eq!((e.file().selection(), text(&e).as_str()), (Some((7, 9)), "aa aab aa\naa aa\naa"));
    e.key(chr('Т'));
    assert_eq!((e.file().line(), text(&e).as_str()), (1, "aa aab aa\naa aa\naa"));
    e.key(chr('a'));
    assert_eq!(text(&e), "aa aab aa\naab aab\naab");
    assert!(e.dialog.is_none() && e.notice.as_deref().unwrap().contains("Replaced 4"));
    // With the mouse and with Enter; Esc stops and keeps what was done.
    let mut e = fresh();
    begin(&mut e, "a", "", &["Ask at each place"]);
    labels(&mut e);
    assert_eq!(e.pointer(17, 24, POINTER_LEFT as u8, 0), Outcome::Redraw);
    e.pointer(17, 24, 0, 0);
    e.key(enter());
    e.key(code(KEY_RIGHT)); e.key(enter());
    e.key(code(KEY_ESC));
    assert_eq!(text(&e), " aa aa\naa aa\naa");
    assert!(e.notice.as_deref().unwrap().contains("Replaced 2") && e.file().selection().is_none());
    e.key(ctrl('u'));
    assert_eq!(text(&e), "a aa aa\naa aa\naa");
    // An empty match goes on; the last place ends it.
    let mut e = Editor::new(b"a\nb".to_vec(), "ram:a.txt", false);
    begin(&mut e, "^", "> ", &["Regular expression", "Ask at each place"]);
    e.key(chr('y'));
    e.key(chr('y'));
    assert_eq!((text(&e).as_str(), e.dialog.is_none()), ("> a\n> b", true));
    // A selection of two lines: only there, unless told otherwise; not at the start of the line after it.
    let mut e = Editor::new(b"a\nb\nc\n".to_vec(), "ram:a.txt", false);
    e.key(shift(KEY_DOWN)); e.key(shift(KEY_DOWN));
    e.key(fmod(7, MOD_CTRL));
    assert!(screen_has(&labels(&mut e), "[x] Only in the selection"));
    e.key(code(KEY_ESC));
    begin(&mut e, "^", "- ", &["Regular expression"]);
    assert_eq!(text(&e), "- a\n- b\nc\n");
    e.key(ctrl('u'));
    e.key(ctrl('a'));
    begin(&mut e, "^(.)$", "$1!", &["Only in the selection"]);
    assert_eq!(text(&e), "a!\nb!\nc!\n");
    // A place that ends after the selection is not in it.
    let mut e = fresh();
    e.key(ctrl_code(KEY_HOME));
    e.key(shift(KEY_DOWN)); e.key(shift(KEY_RIGHT));
    begin(&mut e, "aa", "b", &[]);
    assert_eq!(text(&e), "b b b\naa aa\naa");
    // A read-only file is refused before anything is asked.
    let mut e = Editor::new(b"aa".to_vec(), "ram:a.txt", true);
    begin(&mut e, "aa", "b", &["Ask at each place"]);
    assert!(e.dialog.is_none() && e.notice.as_deref().unwrap().contains("READ-ONLY") && text(&e) == "aa");
}

#[test]
fn a_long_search_is_stopped_and_memory_is_bounded() {
    let mut e = Editor::new("ab".repeat(1 << 20).into_bytes(), "ram:a.txt", false);
    e.stop = || true;
    e.key(f(7));
    typed(&mut e, "abc");
    e.key(enter());
    assert!(e.notice.as_deref().unwrap().contains("stopped"));
    e.key(fmod(7, MOD_CTRL));
    e.key(enter());
    e.key(enter());
    assert!(e.notice.as_deref().unwrap().contains("nothing was changed") && !e.file().buffer.modified());
    // Every change of the whole text keeps the one before; past the bound the earlier ones are given up, and it is said.
    e.stop = || false;
    let mut told = 0;
    for turn in 0..40 {
        e.key(ctrl('a'));
        let text = vec![if turn % 2 == 0 { b'x' } else { b'\n' }; 4 << 20];
        e.paste_text(&text);
        assert_eq!(e.file().buffer.len(), 4 << 20, "turn {turn}: {:?}", e.notice);
        told += e.notice.as_deref().is_some_and(|notice| notice.contains("no longer be undone")) as usize;
        assert!(e.files().iter().map(|file| file.buffer.memory()).sum::<usize>() <= 70 << 20);
    }
    assert!(told >= 2, "{told}");
    e.key(ctrl('u'));
    assert_eq!(e.file().buffer.bytes(0, 1), b"x", "the last one is still undone");
}

// ---- a search across files (257-APP-0287) ----

/// Files by their paths; a directory is the start of a path. `huge` files have a size and no text.
#[derive(Default)]
struct Tree { files: Vec<(String, Vec<u8>)>, huge: Vec<String>, closed: Vec<String>, cut: Vec<String>, opened: Vec<String> }
struct Piece(Vec<u8>, u64);
impl tui::viewer::Source for Piece {
    fn size(&self) -> u64 { self.1 }
    fn read(&mut self, offset: u64, out: &mut [u8]) -> usize {
        assert!(out.len() <= 256 << 10, "a step reads a part only");
        let from = (offset as usize).min(self.0.len());
        let n = out.len().min(self.0.len() - from);
        out[..n].copy_from_slice(&self.0[from..from + n]);
        n
    }
}
impl across::Files for Tree {
    fn list(&mut self, dir: &str) -> Result<Vec<Entry>, String> {
        if self.closed.iter().any(|closed| closed == dir) { return Err(format!("{}: denied", dir)); }
        let head = chooser::join(dir, "");
        let mut entries: Vec<Entry> = Vec::new();
        for path in self.files.iter().map(|(path, _)| path).chain(&self.huge).chain(&self.closed) {
            let Some(rest) = path.strip_prefix(&head) else { continue };
            let (name, dir) = match rest.split_once('/') { Some((name, _)) => (name, true), None => (rest, self.closed.contains(path)) };
            if !entries.iter().any(|entry| entry.name == name) { entries.push(Entry { name: name.into(), dir }); }
        }
        if entries.is_empty() { return Err("no such directory".into()); }
        entries.push(Entry { name: "..".into(), dir: true });
        Ok(entries)
    }
    fn open(&mut self, path: &str) -> Result<Box<dyn tui::viewer::Source>, String> {
        self.opened.push(path.into());
        if self.huge.iter().any(|huge| huge == path) { return Ok(Box::new(Piece(Vec::new(), buffer::LIMIT as u64 + 1))); }
        let text = self.files.iter().find(|(name, _)| name == path).map(|(_, text)| text.clone()).ok_or("cannot be opened")?;
        let size = text.len() as u64 + self.cut.iter().any(|cut| cut == path) as u64;
        Ok(Box::new(Piece(text, size)))
    }
}
fn tree(files: &[(&str, &str)]) -> Tree { Tree { files: files.iter().map(|(path, text)| (path.to_string(), text.as_bytes().to_vec())).collect(), ..Tree::default() } }
fn query(text: &str, regular: bool) -> find::Query { find::Query { text: text.into(), regular, ..find::Query::default() } }
fn searched(disk: &mut Tree, query: find::Query, masks: &str, root: &str) -> across::Across {
    let mut across = across::Across::new(query, masks, root).unwrap();
    for _ in 0..100_000 { if across.state != across::State::Running { return across; } across.step(disk, &[], &mut || false); }
    panic!("the search does not end")
}
fn places(across: &across::Across) -> Vec<String> {
    across.places.iter().map(|place| { let found: String = place.text.chars().skip(place.found.0).take(place.found.1 - place.found.0).collect(); format!("{}:{}: {} <{}>", across.paths[place.file], place.line + 1, place.text, found) }).collect()
}

#[test]
fn files_searched_in_the_order_of_their_names() {
    let mut disk = tree(&[("data/b.txt", "one\n  two Жук\nthree\r\nжуки, жук"), ("data/A.md", "жук"), ("data/sub/deep/c.txt", "\nЖУК\n"), ("data/sub/a.rs", "жук"), ("other/x.txt", "жук"), ("data/z.bin", "жук\0жук"), ("data/empty.txt", "")]);
    disk.huge.push("data/huge.txt".into());
    disk.closed.push("data/closed".into());
    let found = searched(&mut disk, query("жук", false), "", "data");
    assert_eq!(places(&found), ["data/A.md:1: жук <жук>", "data/b.txt:2: two Жук <Жук>", "data/b.txt:4: жуки, жук <жук>", "data/sub/a.rs:1: жук <жук>", "data/sub/deep/c.txt:2: ЖУК <ЖУК>"]);
    assert_eq!(found.told(), "5 lines in 4 of 5 files; 1 too large; 1 not text; 1 not read (data/closed: denied)");
    // Names, the letters' case ignored; a directory's own names do not matter.
    let found = searched(&mut disk, query("жук", false), "*.TXT, *.rs", "data/sub");
    assert_eq!(places(&found), ["data/sub/a.rs:1: жук <жук>", "data/sub/deep/c.txt:2: ЖУК <ЖУК>"]);
    // The whole disk, a directory that is not there, a file shorter than it says.
    assert_eq!(searched(&mut disk, query("жук", false), "x.*", "").paths, ["other/x.txt"]);
    assert_eq!(searched(&mut disk, query("жук", false), "", "none").told(), "0 lines in 0 of 0 files; 1 not read (none: no such directory)");
    disk.cut.push("data/A.md".into());
    let found = searched(&mut disk, query("жук", false), "*.md", "data");
    assert_eq!((found.places.len(), found.unread, found.why.as_deref()), (1, 2, Some("data/A.md: not read to its end")));
}

#[test]
fn expressions_across_files() {
    let mut disk = tree(&[("d/a", "one\r\n\r\ntwo\r\nthree\r\n"), ("d/b", "fn go() {\n}\nfn stay() {\n    x\n}"), ("d/c", "")]);
    let mut lines = |text: &str| places(&searched(&mut disk, query(text, true), "", "d"));
    assert_eq!(lines("^$"), ["d/a:2:  <>"], "after the last line's end there is no line, and none in an empty file");
    assert_eq!(lines("e$"), ["d/a:1: one <e>", "d/a:4: three <e>"]);
    // A match over a line's end is shown in the line it begins in; the lines in it are not found again.
    assert_eq!(lines(r"\{\n\}"), ["d/b:1: fn go() { <{>"]);
    assert_eq!(lines(r"(\w+)\(\)"), ["d/b:1: fn go() { <go()>", "d/b:3: fn stay() { <stay()>"]);
    // A long line is shown from shortly before the place; signs of control as spaces.
    let mut disk = Tree { files: vec![("d/long".into(), format!("\t{}\tneedle{}", "ж".repeat(5000), "z".repeat(5000)).into_bytes())], ..Tree::default() };
    let found = searched(&mut disk, query("needle", false), "", "d");
    let place = &found.places[0];
    assert_eq!((place.text.chars().count(), place.found), (200 + 1, (41, 47)));
    assert!(place.text.starts_with("…жжж") && place.text.contains("ж needlezzz"), "{}", place.text);
}

#[test]
fn random_files_against_their_lines() {
    let mut seed = 257_287u64;
    let mut random = move |n: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % n };
    for _ in 0..400 {
        let mut disk = Tree::default();
        for n in 0..1 + random(6) {
            let dir = ["r", "r/a", "r/a/b", "r/c"][random(4) as usize];
            let text: String = (0..random(60)).map(|_| ["a", "b", "B", "Ж", "ж", "\n", "\r\n", " "][random(8) as usize]).collect();
            disk.files.push((format!("{}/f{}", dir, n), text.into_bytes()));
        }
        let wanted: String = (0..1 + random(3)).map(|_| ["a", "b", "ж"][random(3) as usize]).collect();
        let found = searched(&mut disk, query(&wanted, false), "", "r");
        let mut got: Vec<(String, usize)> = found.places.iter().map(|place| (found.paths[place.file].clone(), place.line)).collect();
        got.sort();
        let mut expected = Vec::new();
        for (path, text) in &disk.files { for (line, text) in std::str::from_utf8(text).unwrap().split('\n').enumerate() { if text.to_lowercase().contains(&wanted) { expected.push((path.clone(), line)); } } }
        expected.sort();
        assert_eq!(got, expected, "{:?} in {:?}", wanted, disk.files);
        assert_eq!(found.searched, disk.files.len());
    }
}

#[test]
fn a_search_across_files_ends_at_its_bounds() {
    let mut disk = tree(&[("d/a", &"x\n".repeat(across::PLACES + 10)), ("d/b", "x")]);
    let found = searched(&mut disk, query("x", false), "", "d");
    assert_eq!((found.places.len(), found.state, found.paths.len()), (across::PLACES, across::State::Full, 1));
    let mut disk = tree(&[("d/a", &"x\n".repeat(across::PLACES))]);
    assert_eq!(searched(&mut disk, query("x", false), "", "d").state, across::State::Done, "as many as are kept");
    // Directories in one another without an end.
    struct Endless(usize);
    impl across::Files for Endless {
        fn list(&mut self, _: &str) -> Result<Vec<Entry>, String> { self.0 += 1; Ok(vec![Entry { name: "d".into(), dir: true }]) }
        fn open(&mut self, _: &str) -> Result<Box<dyn tui::viewer::Source>, String> { Err("no".into()) }
    }
    let (mut disk, mut across) = (Endless(0), across::Across::new(query("x", false), "", "").unwrap());
    while across.state == across::State::Running { across.step(&mut disk, &[], &mut || false); }
    assert_eq!((disk.0, across.unread), (33, 1));
    assert!(across.why.unwrap().ends_with(": too deep"));
    // Told to stop within a long text: what was found stays.
    let mut disk = tree(&[("d/a", "needle"), ("d/b", &"z".repeat(3 << 20))]);
    let mut across = across::Across::new(query("[a-z]+needle|needle", true), "", "d").unwrap();
    while across.state == across::State::Running { across.step(&mut disk, &[], &mut || true); }
    assert_eq!((across.state, across.places.len()), (across::State::Stopped, 1));
}

#[test]
fn lines_found_are_shown_and_gone_to() {
    let mut disk = tree(&[("data/a.txt", "one\ntwo needle\n"), ("data/b.txt", "x\nx\n  the Needle, needle\nneedle"), ("data/s/c.rs", "needle();")]);
    let mut e = Editor::new(b"needle on the disk\nand here".to_vec(), "data/a.txt", false);
    e.root = "data".into();
    let full = |e: &mut Editor, disk: &mut Tree| { let mut steps = 0; while e.busy() { e.work(disk); steps += 1; } steps };
    // Alt+F3 with nothing found yet asks as Shift+F3 does, for the file's own directory.
    e.key(fmod(3, MOD_ALT));
    assert!(e.status().contains("DIALOG=ACROSS"), "{}", e.status());
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen_has(&screen, "Find in files") && screen_has(&screen, " data "), "{:#?}", screen);
    typed(&mut e, "needle");
    e.key(code(KEY_TAB));
    typed(&mut e, "*.txt");
    assert_eq!(e.key(enter()), Outcome::Redraw);
    assert!(e.busy() && e.status().contains("DIALOG=FOUND") && e.status().contains("STATE=RUNNING"), "{}", e.status());
    assert!(screen_has(&draw(&mut e, 80, 25).0, "Searching data"), "where it is");
    assert!(full(&mut e, &mut disk) >= 3, "a step at a time");
    assert!(e.status().contains("PLACE=1/3 SEARCHED=2 STATE=DONE"), "{}", e.status());
    // The file open here is searched as it is here, not as it is on the disk.
    assert_eq!(disk.opened, ["data/b.txt"]);
    let (screen, cells, _) = draw(&mut e, 80, 25);
    let row = screen.iter().position(|line| line.contains(" b.txt:3: the Needle, needle")).expect("the line, from the directory searched");
    assert!(screen_has(&screen, " a.txt:1: needle on the disk") && screen_has(&screen, "3 lines in 2 of 2 files"), "{:#?}", screen);
    let column = screen[row].chars().collect::<Vec<_>>().windows(6).position(|w| w.iter().collect::<String>() == "Needle").unwrap();
    assert_ne!(cells[row * 80 + column].style, cells[row * 80 + column - 1].style, "what was found stands out");
    assert_eq!(cells[row * 80 + column + 6].style, cells[row * 80 + column - 1].style);
    // Enter: the file is asked for, and the first match of the line is selected.
    e.key(code(KEY_DOWN));
    assert_eq!(e.key(enter()), Outcome::Open("data/b.txt".into()));
    e.open(disk.files[1].1.clone(), "data/b.txt", false);
    assert_eq!((e.file().name(), e.file().selection()), ("b.txt", Some((10, 16))));
    // The next one in the file by Shift+F7.
    e.key(fmod(7, MOD_SHIFT));
    assert_eq!(e.file().selection(), Some((18, 24)));
    // The list as it was left; a line of a file that is open is gone to at once, by a press too.
    e.key(fmod(3, MOD_ALT));
    assert!(e.status().contains("PLACE=2/3"), "{}", e.status());
    let screen = draw(&mut e, 80, 25).0;
    let row = screen.iter().position(|line| line.contains(" a.txt:1: ")).unwrap();
    assert_eq!(e.pointer(20, row, POINTER_LEFT, 0), Outcome::Redraw);
    e.pointer(20, row, 0, 0);
    assert_eq!((e.file().name(), e.file().selection()), ("a.txt", Some((0, 6))));
    // A file changed since: the line, without what is no longer there.
    e.key(code(KEY_DELETE));
    e.key(fmod(3, MOD_ALT));
    e.key(code(KEY_HOME));
    e.key(enter());
    assert_eq!((e.file().cursor, e.file().selection()), (0, None));
    // A file that cannot be read: nothing is gone to later.
    e.key(fmod(3, MOD_ALT));
    e.key(code(KEY_HOME));
    e.key(code(KEY_ESC));
    assert!(e.status().contains("DIALOG=NONE"));
    // Asked again: the last search, names and directory; a wrong expression stays in the dialog.
    e.key(fmod(3, MOD_SHIFT));
    let screen = draw(&mut e, 80, 25).0;
    assert!(screen_has(&screen, " needle ") && screen_has(&screen, " *.txt ") && screen_has(&screen, " data "), "{:#?}", screen);
    typed(&mut e, "(");
    for _ in 0..5 { e.key(code(KEY_TAB)); }
    typed(&mut e, " ");
    e.key(enter());
    assert!(e.status().contains("DIALOG=ACROSS"), "{}", e.status());
    assert!(screen_has(&draw(&mut e, 80, 25).0, "a ( without its )"));
    // On screens of any size.
    e.key(code(KEY_ESC));
    e.key(fmod(3, MOD_ALT));
    for (cols, rows) in [(1, 1), (8, 3), (20, 6), (40, 10), (200, 60)] { draw(&mut e, cols, rows); }
}

#[test]
fn a_search_across_files_waits_while_its_list_is_away() {
    let files: Vec<(String, String)> = (0..20).map(|n| (format!("ram:f{:02}", n), String::from("x"))).collect();
    let mut disk = tree(&files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect::<Vec<_>>());
    let mut e = Editor::new(Vec::new(), "", false);
    e.root = "ram:".into();
    e.key(fmod(3, MOD_SHIFT));
    typed(&mut e, "x");
    e.key(enter());
    for _ in 0..7 { e.work(&mut disk); }
    assert!(e.status().contains("PLACE=1/3 SEARCHED=3 STATE=RUNNING"), "{}", e.status());
    e.key(fmod(3, MOD_ALT));
    assert!(!e.busy() && e.status().contains("DIALOG=NONE"), "{}", e.status());
    e.work(&mut disk);
    typed(&mut e, "y");
    e.key(fmod(3, MOD_ALT));
    assert!(e.busy() && e.status().contains("SEARCHED=3"), "{}", e.status());
    e.work(&mut disk);
    e.work(&mut disk);
    // Esc ends it, and again closes the list.
    e.key(code(KEY_ESC));
    assert!(!e.busy() && e.status().contains("DIALOG=FOUND") && e.status().contains("SEARCHED=4 STATE=STOPPED"), "{}", e.status());
    assert!(screen_has(&draw(&mut e, 80, 25).0, "4 lines in 4 of 4 files; stopped"));
    e.key(code(KEY_ESC));
    assert!(e.status().contains("DIALOG=NONE"));
}

// A press on words of the screen, and the button let go.
fn on(e: &mut Editor, words: &str) -> Outcome {
    let screen = labels(e);
    let (x, y) = screen.iter().enumerate().rev().find_map(|(y, line)| line.find(words).map(|at| (line[..at].chars().count() + 1, y))).unwrap_or_else(|| panic!("no {words}: {screen:#?}"));
    let outcome = e.pointer(x, y, POINTER_LEFT as u8, 0);
    e.pointer(x, y, 0, 0);
    outcome
}

#[test]
fn dialogs_are_answered_by_the_mouse() {
    // 000-APP-0304. A changed text is left without the keyboard, whatever the answer.
    let changed = || { let mut e = Editor::new(b"one two one\nthree\n".to_vec(), "ram:a.txt", false); typed(&mut e, "x"); e.key(f(10)); e };
    let mut e = changed();
    assert_eq!(on(&mut e, "[ Cancel ]"), Outcome::Redraw);
    assert!(e.dialog.is_none() && e.file().buffer.modified());
    assert_eq!(on(&mut changed(), "[ Don't save ]"), Outcome::Quit);
    assert_eq!(on(&mut changed(), "[ Save ]"), Outcome::Save("ram:a.txt".into()));
    // Beside the buttons nothing happens.
    let mut e = changed();
    labels(&mut e);
    assert_eq!((e.pointer(2, 2, POINTER_LEFT as u8, 0), e.dialog.is_some()), (Outcome::Ignored, true));
    // A line that is asked for: OK and Cancel.
    let mut e = Editor::new(b"one two one\nthree\n".to_vec(), "ram:a.txt", false);
    e.key(fmod(8, MOD_ALT));
    typed(&mut e, "2");
    on(&mut e, "[ OK ]");
    assert_eq!((e.dialog.is_none(), e.file().line()), (true, 1));
    e.key(fmod(2, MOD_SHIFT));
    on(&mut e, "[ Cancel ]");
    assert!(e.dialog.is_none());
    e.key(fmod(2, MOD_SHIFT));
    cleared(&mut e, "ram:b.txt");
    assert_eq!(on(&mut e, "[ OK ]"), Outcome::Save("ram:b.txt".into()));
    e.saved("ram:b.txt", Ok(18));
    // A search, and a replacement that asks: its fields, its options and its buttons.
    e.key(ctrl_code(KEY_HOME));
    e.key(f(7));
    cleared(&mut e, "two");
    on(&mut e, "[ Find ]");
    assert_eq!((e.dialog.is_none(), e.file().selection()), (true, Some((4, 7))));
    e.key(f(7));
    on(&mut e, "[ Cancel ]");
    assert!(e.dialog.is_none());
    e.key(ctrl_code(KEY_HOME));
    e.key(fmod(7, MOD_CTRL));
    cleared(&mut e, "one");
    on(&mut e, "Replace with");
    cleared(&mut e, "1");
    on(&mut e, "Ask at each place");
    on(&mut e, "[ Replace ]");
    assert!(e.status().contains("DIALOG=ASK"), "{}", e.status());
    on(&mut e, "[ No ]");
    on(&mut e, "[ Yes ]");
    assert_eq!((text(&e).as_str(), e.dialog.is_none()), ("one two 1\nthree\n", true));
    // The help is closed by a press anywhere; the open files by a word at their foot.
    e.key(f(1));
    on(&mut e, "edit — keys");
    assert!(e.dialog.is_none());
    e.open(b"b".to_vec(), "ram:c.txt", false);
    e.key(f(4));
    on(&mut e, "Esc: close");
    assert_eq!((e.dialog.is_none(), e.file().path.as_str()), (true, "ram:c.txt"));
    e.key(f(4));
    e.key(code(KEY_UP));
    on(&mut e, "Enter: show it");
    assert_eq!((e.dialog.is_none(), e.file().path.as_str()), (true, "ram:b.txt"));
    // The file to open: what is chosen, or none.
    e.listed("data", names(&[("a.txt", false), ("b.txt", false)]));
    on(&mut e, "[ Cancel ]");
    assert!(e.dialog.is_none());
    e.listed("data", names(&[("a.txt", false), ("b.txt", false)]));
    for _ in 0..2 { e.key(code(KEY_DOWN)); }
    assert_eq!(on(&mut e, "[ Open ]"), Outcome::Open("data/b.txt".into()));
}

#[test]
fn the_words_under_the_lines_found_are_pressed() {
    let mut e = Editor::new(b"text".to_vec(), "ram:x.txt", false);
    let mut disk = tree(&[("data/a.txt", "one\ntwo one\n"), ("data/b.txt", "one\n")]);
    let begin = |e: &mut Editor| { e.key(shift(KEY_F1 + 2)); cleared(e, "one"); on(e, "In the directory"); cleared(e, "data"); on(e, "[ Find ]") };
    begin(&mut e);
    assert!(e.status().contains("DIALOG=FOUND"), "{}", e.status());
    // While it runs: put away, shown again, stopped, closed.
    on(&mut e, "Alt+F3: later");
    assert!(e.dialog.is_none());
    e.key(fmod(3, MOD_ALT));
    on(&mut e, "Esc: stop");
    assert!(e.status().contains("DIALOG=FOUND"));
    on(&mut e, "Esc: close");
    assert!(e.dialog.is_none());
    begin(&mut e);
    while e.busy() { e.work(&mut disk); }
    on(&mut e, "Shift+F3: search again");
    assert!(e.status().contains("DIALOG=ACROSS"), "{}", e.status());
}
