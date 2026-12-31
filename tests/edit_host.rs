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
#[path = "../edit/src/origin.rs"]
mod origin;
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
#[path = "../edit/src/commands.rs"]
mod commands;
#[path = "../edit/src/macros.rs"]
mod macros;
#[path = "../edit/src/rows.rs"]
mod rows;
#[path = "../edit/src/outline.rs"]
mod outline;
#[path = "../edit/src/named.rs"]
mod named;
#[path = "../libmind/src/path.rs"]
mod path;
#[path = "../edit/src/settings.rs"]
mod settings;
#[path = "../edit/src/cursors.rs"]
mod cursors;
#[path = "../edit/src/lines.rs"]
mod lines;
#[path = "../edit/src/hex.rs"]
mod hex;
#[path = "../edit/src/forms.rs"]
mod forms;
#[path = "../libmind/src/charset.rs"]
mod charset;
#[path = "../edit/src/find.rs"]
mod find;
#[path = "../edit/src/kept.rs"]
mod kept;
#[path = "../edit/src/places.rs"]
mod places;
#[path = "../edit/src/versions.rs"]
mod versions;
#[path = "../edit/src/watch.rs"]
mod watch;
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[path = "../libmind/src/unsaved.rs"]
mod unsaved;
#[path = "../libmind/src/regex.rs"]
mod regex;
#[path = "../libmind/src/misspelt.rs"]
mod misspelt;
#[path = "../libmind/src/spell.rs"]
mod spell;
#[path = "../edit/src/spelling.rs"]
mod spelling;

use abi::*;
use buffer::{Buffer, Refused};
use chooser::Entry;
use editor::{Editor, Outcome, Split};
use keys::{event, Key};
use tui::{Cell, Grid, Style, CLASSIC};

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
        let count = b.replace_all(&mut |_, out| Ok(next.next().map(|&(start, end, new)| { out.extend_from_slice(new.as_bytes()); (start, end) }))).unwrap();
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
    assert_eq!(b.replace_all(&mut |_, _| { at += 1; Ok((at <= 1000).then_some((at - 1, at))) }), Ok(1000));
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
    assert_eq!(b.replace_all(&mut |_, out| { left -= 1; out.push(b'x'); if left == 0 { Err(Refused::Stopped) } else { Ok(Some((3 * (700 - left), 3 * (700 - left) + 1))) } }), Err(Refused::Stopped));
    let mut at = 0;
    assert_eq!(b.replace_all(&mut |_, out| { at += 3; out.resize(100_000, b'x'); Ok((at < 3000).then_some((at, at + 1))) }), Err(Refused::TooLarge));
    assert_eq!(b.insert(0, &vec![b'x'; buffer::LIMIT], false), Err(Refused::TooLarge));
    assert_eq!((b.text(), b.modified(), b.undo(), b.history()), (text.clone(), false, None, b.history()));
    // It grows on the way over the limit and ends below it.
    let mut long = vec![b'a'; buffer::LIMIT - 100];
    long[0] = b'b';
    let mut b = Buffer::new(long.clone());
    let mut turn = 0;
    let grown = b.replace_all(&mut |_, out| { turn += 1; match turn { 1 => { out.resize(200, b'c'); Ok(Some((0, 1))) } 2 => Ok(Some((1000, 2000))), _ => Ok(None) } });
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
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen.iter().any(|line| line.contains("words")) && screen.iter().any(|line| line.contains("opened again (F9).")) && screen.iter().any(|line| line.contains("[ OK ]")), "{screen:#?}");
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
    assert_eq!(editor.menu.item, 10);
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
    assert!(!e.settings.colours && !screen[0].contains("Rust"));
    assert_eq!(cells[80].style, CLASSIC.panel);
    toggle(&mut e);
    assert!(e.settings.colours);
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
    // The files together are kept within a bound.
    for count in 3..7 {
        e.open(vec![b'\n'; 7 << 20], &format!("ram:lines{count}.txt"), false);
        assert_eq!((e.files().len(), e.file().buffer.line_count()), (count, (7 << 20) + 1));
    }
    e.open(vec![b'\n'; 7 << 20], "ram:more.txt", false);
    assert_eq!(e.files().len(), 6);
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
                0..=3 => { e.key(chr(['a', 'Ж', ' ', '{', '}'][random(5)])); }
                4 => { e.key([enter(), Key(event(KEY_TAB, '\t' as u32, mods))][random(2)]); }
                5 => { e.key(code([KEY_BACKSPACE, KEY_DELETE][random(2)])); }
                6 | 7 => { e.key(Key(event([KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_HOME, KEY_END, KEY_PAGE_UP, KEY_PAGE_DOWN][random(8)], 0, mods))); }
                8 => { e.key(f([5, 6][random(2)])); }
                9 => { e.key(ctrl(['u', 'y', 'x', 'v', 'c', 'a', 'd', 'k', 'j', '/', ']'][random(11)])); }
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
        if self.huge.iter().any(|huge| huge == path) { return Ok(Box::new(Piece(Vec::new(), buffer::LARGEST as u64 + 1))); }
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

// ---- Whole lines and brackets (257-APP-0307) ----

fn opened(text: &str, path: &str) -> Editor { Editor::new(text.as_bytes().to_vec(), path, false) }
// The editor with the text where `<` and `|` mark the selection's other end and the cursor.
fn marked(text: &str, path: &str) -> Editor {
    let anchor = text.find('«');
    let bare = text.replace('«', "");
    let cursor = bare.find('|').expect("a cursor");
    let mut e = opened(&bare.replace('|', ""), path);
    match anchor {
        Some(anchor) => { let anchor = if text.find('|') < Some(anchor) { anchor - 1 } else { anchor }; e.file_mut().select(anchor, cursor); }
        None => e.file_mut().move_to(cursor, false),
    }
    e
}
fn shown(e: &Editor) -> String {
    let (mut text, file) = (text(e), e.file());
    let mut places = vec![(file.cursor, '|')];
    if let Some(anchor) = file.anchor.filter(|&anchor| anchor != file.cursor) { places.push((anchor, '«')); }
    places.sort();
    for (at, c) in places.into_iter().rev() { text.insert(at, c); }
    text
}
fn pressed(before: &str, path: &str, key: Key) -> String { let mut e = marked(before, path); e.key(key); shown(&e) }
fn chosen(e: &mut Editor, item: &str) {
    e.key(f(9));
    for menu in 0..6 {
        let (screen, ..) = draw(e, 80, 25);
        if screen.iter().any(|line| line.contains(item)) {
            for _ in 0..13 {
                let (screen, cells, _) = draw(e, 80, 25);
                let row = screen.iter().position(|line| line.contains(item)).unwrap();
                let column = screen[row][..screen[row].find(item).unwrap()].chars().count();
                if cells[row * 80 + column].style == CLASSIC.menu_selected { e.key(enter()); return; }
                e.key(code(KEY_DOWN));
            }
        }
        assert!(menu < 5, "{item} is in no menu");
        e.key(code(KEY_RIGHT));
    }
}

#[test]
fn lines_are_indented() {
    let tab = Key(event(KEY_TAB, '\t' as u32, 0));
    let back = Key(event(KEY_TAB, '\t' as u32, MOD_SHIFT));
    // As the file is: with tabs, or with as many spaces as its lines go deeper by.
    assert_eq!(pressed("a\n«b\n\nc|\nd\n\te\n", "x.txt", tab), "a\n«\tb\n\n\tc|\nd\n\te\n");
    assert_eq!(pressed("a\n  b\n    c\n«d\ne\n|f\n", "x.txt", tab), "a\n  b\n    c\n«  d\n  e\n|f\n");
    assert_eq!(pressed("|fn a() {\n«\n", "x.rs", tab), "|    fn a() {\n«\n", "a line end is in the selection");
    // Back: a step or what there is of it, tabs and spaces.
    assert_eq!(pressed("«    a\n      b\n\tc\n  d\ne|", "x.rs", back), "«a\n  b\nc\nd\ne|");
    assert_eq!(pressed("a\n    c\n        a|b\n", "x.rs", back), "a\n    c\n    a|b\n");
    assert_eq!(pressed("a\n    b\n  |    ab\n", "x.rs", back), "a\n    b\n|  ab\n");
    assert_eq!(pressed("|ab\n", "x.rs", back), "|ab\n");
    // Within a line Tab takes the selection's place; in a text indented with spaces it goes to the next step.
    assert_eq!(pressed("a«b|c\n", "x.txt", tab), "a\t|c\n");
    assert_eq!(pressed("fn a() {\n    b|\n", "x.rs", tab), "fn a() {\n    b   |\n");
    assert_eq!(pressed("fn a() {\n    |\n", "x.rs", tab), "fn a() {\n        |\n");
    assert_eq!(pressed("a|", "", tab), "a\t|");
    // One step to undo, the cursor back where it was; and to do again.
    let mut e = marked("«a\nb|c\n", "x.rs");
    e.key(tab);
    assert_eq!(shown(&e), "«    a\n    b|c\n");
    e.key(tab);
    e.key(ctrl('u'));
    assert_eq!(shown(&e), "«    a\n    b|c\n");
    e.key(ctrl('u'));
    assert_eq!(shown(&e), "«a\nb|c\n");
    e.key(ctrl('y'));
    assert_eq!(shown(&e), "«    a\n    b|c\n");
    // The menu does the same for the line of the cursor, an empty one too.
    let mut e = marked("a\n|\n", "x.rs");
    chosen(&mut e, "Indent  Tab");
    assert_eq!(shown(&e), "a\n    |\n");
}

#[test]
fn what_a_text_is_indented_with() {
    let unit = |text: &str, path: &str| opened(text, path).file().unit().len() * if opened(text, path).file().unit() == "\t" { 100 } else { 1 };
    assert_eq!(unit("", "new.rs"), 4);
    assert_eq!(unit("", "a.txt"), 100);
    assert_eq!(unit("", ""), 100);
    assert_eq!(unit("# a\n", "a.md"), 100);
    assert_eq!(unit("a:\n\tb\n\tc\n", "Makefile"), 100);
    assert_eq!(unit("int a() {\n\tb;\n    c;\n\td;\n}\n", "a.c"), 100);
    assert_eq!(unit("{\n  \"a\": {\n    \"b\": 1\n  }\n}\n", "a.json"), 2);
    assert_eq!(unit("def a():\r\n   b\r\n\r\n   c\r\n", "a.py"), 3);
    // A comment's stars one space deeper are not a step.
    assert_eq!(unit("/*\n * a\n * b\n * c\n */\nint a() {\n    b;\n}\n", "a.c"), 4);
    // The editor's own files, with lines broken at brackets.
    for file in ["edit/src/editor.rs", "edit/src/document.rs", "tests/qemu_smoke.py", "libmind/src/tui/syntax.rs"] { assert_eq!(unit(&std::fs::read_to_string(file).unwrap(), file), 4, "{file}"); }
}

#[test]
fn lines_become_comments_and_back() {
    let comment = ctrl('/');
    assert_eq!(pressed("fn a() {\n«    b();\n\n        c();\n|}\n", "a.rs", comment), "fn a() {\n«    // b();\n\n    //     c();\n|}\n");
    assert_eq!(pressed("fn a() {\n«    // b();\n\n    //     c();\n|}\n", "a.rs", comment), "fn a() {\n«    b();\n\n        c();\n|}\n");
    // Some are comments: all become ones, and what were comments come back as they were.
    let mut e = marked("«// a\nb\n//c|\n", "a.c");
    e.key(comment);
    assert_eq!(shown(&e), "«// // a\n// b\n// //c|\n");
    e.key(ctrl('_'));
    assert_eq!(shown(&e), "«// a\nb\n//c|\n");
    // Documentation and a script's first line are not lines commented out.
    for (path, line) in [("a.rs", "/// what it does"), ("a.rs", "//! of the file"), ("a.sh", "#!/bin/sh"), ("a.sh", "## heading")] {
        let mut e = opened(&format!("{line}\n"), path);
        e.key(comment);
        let mark = if path.ends_with("rs") { "//" } else { "#" };
        assert_eq!(text(&e), format!("{mark} {line}\n"));
        e.key(comment);
        assert_eq!(text(&e), format!("{line}\n"));
    }
    // The cursor stays at its letter, before the comment's mark or after it.
    assert_eq!(pressed("    |a\n", "a.py", comment), "    # |a\n");
    assert_eq!(pressed("  |  ab\n", "a.py", comment), "  |  # ab\n");
    assert_eq!(pressed("|\n", "a.py", comment), "# |\n");
    // Without such comments it is said.
    for (path, said) in [("a.json", "JSON has no comments"), ("a.md", "Markdown has no comments"), ("a.txt", "says no language")] {
        let mut e = opened("a\n", path);
        e.key(comment);
        assert_eq!(text(&e), "a\n");
        assert!(e.notice.as_ref().is_some_and(|notice| notice.contains(said)), "{:?}", e.notice);
    }
}

#[test]
fn lines_are_doubled_deleted_moved_and_joined() {
    let (up, down) = (ctrl_code(KEY_UP), ctrl_code(KEY_DOWN));
    // Double: the cursor in the second ones.
    assert_eq!(pressed("a\nb|c\nd", "", ctrl('d')), "a\nbc\nb|c\nd");
    assert_eq!(pressed("a\nb|c", "", ctrl('d')), "a\nbc\nb|c");
    assert_eq!(pressed("a\r\n«b\r\nc\r\n|d", "", ctrl('d')), "a\r\nb\r\nc\r\n«b\r\nc\r\n|d");
    // Delete: the column kept; the last line goes with the end before it.
    assert_eq!(pressed("abc\nde|f\nghi\n", "", ctrl('k')), "abc\ngh|i\n");
    assert_eq!(pressed("abc\nde|f", "", ctrl('k')), "ab|c");
    assert_eq!(pressed("abc|", "", ctrl('k')), "|");
    assert_eq!(pressed("a\n«b\nc|\nd\n", "", ctrl('k')), "a\nd|\n");
    assert_eq!(pressed("a\n|", "", ctrl('k')), "|a");
    // Move: the selection goes with its lines, past a last line without an end too.
    assert_eq!(pressed("a\nb|c\nd", "", down), "a\nd\nb|c");
    assert_eq!(pressed("a\nb|c\nd\n", "", up), "b|c\na\nd\n");
    assert_eq!(pressed("a\n«b\nc\n|d\ne\n", "", down), "a\nd\n«b\nc\n|e\n");
    assert_eq!(pressed("a\n|b\nc\n«d", "", down), "a\nd\n|b\nc«");
    assert_eq!(pressed("a\n«b\nc\n|d", "", up), "«b\nc\n|a\nd");
    for (text, key) in [("a|\nb\n", up), ("a\nb|\n", down), ("a\nb\n|", up), ("a\nb\n|", down), ("a\nb|", down)] { assert_eq!(pressed(text, "", key), text); }
    // Join: a space in place of the end and the blanks around it.
    assert_eq!(pressed("a|b  \n    cd\ne", "", ctrl('j')), "a|b cd\ne");
    assert_eq!(pressed("«a\n\nb\n  \nc|\nd", "", ctrl('j')), "«a b c|\nd");
    assert_eq!(pressed("«\n\nb|\n", "", ctrl('j')), "«b|\n");
    assert_eq!(pressed("a|\n\nb\n", "", ctrl('j')), "a|\nb\n");
    assert_eq!(pressed("a|\r\nb\r\n", "", ctrl('j')), "a| b\r\n");
    for last in ["a\nb|\n", "a\nb|", "|"] { assert_eq!(pressed(last, "", ctrl('j')), last); }
}

#[test]
fn lines_are_put_in_order() {
    let mut e = opened("file10\nFile9\nfile09\nёж\nЕль\nёлка\nжук\nабзац\nb\n\nB\n2.10\n2.9\n-5\n", "");
    chosen(&mut e, "Sort ");
    assert_eq!(text(&e), "\n-5\n2.9\n2.10\nB\nb\nFile9\nfile09\nfile10\nабзац\nЕль\nёж\nёлка\nжук\n");
    assert_eq!((e.done, e.notice.as_deref()), (true, Some("14 lines sorted")));
    chosen(&mut e, "Sort ");
    assert_eq!((e.done, e.notice.as_deref()), (false, Some("The lines are in this order")));
    chosen(&mut e, "Sort backwards");
    assert!(text(&e).starts_with("жук\nёлка\nёж\nЕль\n") && text(&e).ends_with("2.10\n2.9\n-5\n\n"), "{}", text(&e));
    e.key(ctrl('u')); e.key(ctrl('u'));
    assert!(text(&e).starts_with("file10\nFile9\n"));
    // Only the lines selected; the text's last one gets an end where it is no longer last.
    let mut e = marked("z\n«c\nb\na|", "");
    chosen(&mut e, "Sort ");
    assert_eq!(shown(&e), "z\na|\nb\n«c", "the cursor and the other end stay in their lines");
    // Repeated ones go, empty lines stay; blanks at the ends.
    let mut e = opened("a\n\nb\na\n\nA\nb\nb", "");
    chosen(&mut e, "Drop repeated ones");
    assert_eq!(text(&e), "a\n\nb\n\nA");
    assert_eq!(e.notice.as_deref(), Some("3 lines dropped"));
    chosen(&mut e, "Drop repeated ones");
    assert_eq!(e.notice.as_deref(), Some("No line is repeated"));
    let mut e = marked("a  \r\nb\t|\r\n  \r\nc", "");
    chosen(&mut e, "Drop blanks at the ends");
    assert_eq!(shown(&e), "a\r\nb|\r\n\r\nc");
    assert_eq!(e.notice.as_deref(), Some("3 lines trimmed"));
}

// The order against one that compares letter by letter from the start; the same the other way round.
#[test]
fn the_order_of_lines_is_one() {
    let mut seed = 0x2570_3071u64;
    let mut random = |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 20) as usize % n };
    let parts = ["a", "A", "b", "1", "2", "0", "00", "10", " ", "е", "Ё", "ё", "ж", "é", "e", "\u{45A}", "\u{459}", "-", "."];
    // Letters, and numbers with their zeros left out, each with its place among the others.
    let key = |line: &str| {
        let (mut key, mut rest) = (Vec::new(), line);
        while let Some(c) = rest.chars().next() {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 { key.push((48.0, rest[..digits].parse::<u64>().unwrap() + 1)); rest = &rest[digits..]; }
            else { let small = c.to_lowercase().next().unwrap(); key.push((if small == 'ё' { 'е' as u32 as f64 + 0.5 } else { small as u32 as f64 }, 0)); rest = &rest[c.len_utf8()..]; }
        }
        key
    };
    for _ in 0..200_000 {
        let common: String = (0..random(4)).map(|_| parts[random(parts.len())]).collect();
        let [one, two]: [String; 2] = std::array::from_fn(|_| common.clone() + &(0..random(4)).map(|_| parts[random(parts.len())]).collect::<String>());
        let wanted = key(&one).partial_cmp(&key(&two)).unwrap().then(one.cmp(&two));
        assert_eq!(lines::order(one.as_bytes(), two.as_bytes()), wanted, "{one:?} {two:?}");
        assert_eq!(lines::order(two.as_bytes(), one.as_bytes()), wanted.reverse(), "{two:?} {one:?}");
    }
}

#[test]
fn letters_change_their_case() {
    let run = |before: &str, item: &str| { let mut e = marked(before, ""); chosen(&mut e, item); shown(&e) };
    assert_eq!(run("a при|вет b", "Capital letters"), "a ПРИ|ВЕТ b");
    assert_eq!(run("«Ab ВГ|д", "Small letters"), "«ab вг|д");
    assert_eq!(run("stra|ße", "Capital letters"), "STRA|SSE");
    assert_eq!(run("|ıx", "Capital letters"), "IX|", "shorter than it was");
    assert_eq!(run(" |, a", "Capital letters"), " |, a");
    // A byte that is no letter stays as it is.
    let mut e = Editor::new(b"a\xFFb".to_vec(), "", false);
    e.key(ctrl('a'));
    chosen(&mut e, "Capital letters");
    assert_eq!(e.file().buffer.text(), b"A\xFFB");
}

#[test]
fn brackets_have_their_pairs() {
    let source = "fn a(b: [u8; 2]) {\n    let c = \"(}\"; // )\n    let d = '{';\n    if c { e(')') }\n}\n";
    let pair = |at: usize| { let mut e = opened(source, "a.rs"); e.file_mut().move_to(at, false); e.key(ctrl(']')); e.file().cursor };
    let at = |text: &str| source.find(text).unwrap();
    for (open, close) in [(at("(b"), at(") {")), (at("[u8"), at("] )".trim_end_matches(" )"))), (at("{\n"), source.len() - 2), (at("{ e"), at("}\n}"))] {
        assert_eq!((pair(open), pair(close)), (close, open));
    }
    // Just after a bracket is at it too, unless the cursor is on another; elsewhere nothing moves, and that is said.
    assert_eq!(pair(source.len() - 1), at("{\n"));
    let mut e = opened(source, "a.rs");
    e.key(ctrl(']'));
    assert_eq!((e.file().cursor, e.notice.as_deref()), (0, Some("There is no bracket at the cursor")));
    let mut e = opened("(a\nb", "a.rs");
    chosen(&mut e, "The bracket's pair");
    assert_eq!((e.file().cursor, e.notice.as_deref()), (0, Some("This bracket has no pair")));
    // Both are shown while both are on the screen, in the pane the keys go to.
    let paired = tui::Style::new(CLASSIC.panel.bg, CLASSIC.accent.fg);
    let lit = |e: &mut Editor| { let (_, cells, _) = draw(e, 40, 10); cells.iter().enumerate().filter(|(_, cell)| cell.style == paired).map(|(at, _)| (at % 40, at / 40)).collect::<Vec<_>>() };
    let mut e = opened(source, "a.rs");
    assert_eq!(lit(&mut e), []);
    e.file_mut().move_to(at("{\n"), false);
    assert_eq!(lit(&mut e), [(17, 1), (0, 5)]);
    e.key(f(5));
    assert_eq!(lit(&mut e).len(), 2, "in one of two panes");
    let mut e = opened(&format!("{{{}}}", "\n".repeat(30)), "");
    assert_eq!(lit(&mut e), [], "its pair is below the screen");
}

#[test]
fn new_lines_go_by_the_brackets() {
    let enter = enter();
    // Deeper after an opening one, by the file's step; the closing one goes to a line of its own.
    assert_eq!(pressed("fn a() {|\n", "a.rs", enter), "fn a() {\n    |\n");
    assert_eq!(pressed("    fn a() {|}\n", "a.rs", enter), "    fn a() {\n        |\n    }\n");
    assert_eq!(pressed("  a([ «b|])\r\n", "a.rs", enter), "  a([ \r\n    |\r\n  ])\r\n");
    assert_eq!(pressed("def a():|\n", "a.py", enter), "def a():\n    |\n");
    assert_eq!(pressed("a:\n\tb = {|\n", "a.py", enter), "a:\n\tb = {\n\t\t|\n");
    // Not in a string or a comment, nor in a text or a file of no language.
    assert_eq!(pressed("  // a {|\n", "a.rs", enter), "  // a {\n  |\n");
    assert_eq!(pressed("  \"a {|\n", "a.rs", enter), "  \"a {\n  |\n");
    for path in ["a.md", "a.txt", "", "a.ini"] { assert_eq!(pressed("  a (|)\n", path, enter), "  a (\n  |)\n"); }
    // A closing one typed after blanks alone goes under the line of its pair.
    let typed = |text: &str, path: &str, c: char| pressed(text, path, chr(c));
    assert_eq!(typed("  fn a() {\n      b\n      |\n", "a.rs", '}'), "  fn a() {\n      b\n  }|\n");
    assert_eq!(typed("a(\n    \"(\",\n    |", "a.rs", ')'), "a(\n    \"(\",\n)|");
    assert_eq!(typed("a(\n    |", "a.rs", '}'), "a(\n    }|");
    assert_eq!(typed("a(\n    b |", "a.rs", ')'), "a(\n    b )|");
    assert_eq!(typed("a(\n    |", "a.txt", ')'), "a(\n    )|");
    assert_eq!(typed("/* (\n    |", "a.rs", ')'), "/* (\n    )|");
    // Two steps to undo: the bracket, then the line.
    let mut e = marked("{|\n", "a.rs");
    e.key(enter);
    e.key(chr('}'));
    assert_eq!(shown(&e), "{\n}|\n");
    e.key(ctrl('u'));
    assert_eq!(shown(&e), "{\n    |\n");
    e.key(ctrl('u'));
    assert_eq!(shown(&e), "{|\n");
}

// Random lines, a random selection in them, and each thing done to them against the same done to a plain list of lines.
#[test]
fn random_lines_against_a_list() {
    let mut seed = 0x2570_3070u64;
    let mut random = |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 20) as usize % n };
    let parts = ["a", "b", "Жук", "", "  ", "    c", "\t", "\td", "a", "x  ", "// e", "    // f", "é\u{301}", "10", "9 ", "{", "}"];
    let mut done = [0; 12];
    for round in 0..20_000 {
        let ending = ["\n", "\r\n"][random(2)];
        let lines: Vec<String> = (0..1 + random(9)).map(|_| format!("{}{}", parts[random(parts.len())], ["", "", "", "z", " "][random(5)])).collect();
        let whole = lines.join(ending) + if random(2) == 0 { ending } else { "" };
        if !whole.contains('\n') && ending == "\r\n" { continue; } // the file would not show its line ending
        let mut e = opened(&whole, ["a.rs", "a.txt"][random(2)]);
        let ends: Vec<usize> = whole.char_indices().map(|(at, _)| at).chain([whole.len()]).filter(|&at| !(whole[..at].ends_with('\r'))).collect();
        let (anchor, cursor) = (ends[random(ends.len())], ends[random(ends.len())]);
        if random(3) > 0 { e.file_mut().select(anchor, cursor); } else { e.file_mut().move_to(cursor, false); }
        // The list has the empty line after the last end too, as the editor counts it.
        let mut list: Vec<String> = whole.split(ending).map(String::from).collect();
        let line_at = |text: &str, at: usize| text[..at].matches('\n').count();
        let (low, high) = e.file().selection().unwrap_or((cursor, cursor));
        let (first, mut last) = (line_at(&whole, low), line_at(&whole, high));
        if last > first && whole[..high].ends_with('\n') { last -= 1; }
        let unit = e.file().unit();
        let real = if whole.ends_with('\n') { list.len() - 2 } else { list.len() - 1 };
        let all = if e.file().selection().is_some() { (first, last) } else { (0, real) };
        let item = random(12);
        let empty = |line: &String| line.trim_matches([' ', '\t']).is_empty();
        let before = list.clone();
        match item {
            0 => for line in &mut list[first..=last] { if first == last || !line.is_empty() { line.insert_str(0, unit); } },
            1 => for line in &mut list[first..=last] {
                let gone = if line.starts_with('\t') { 1 } else { line.chars().take_while(|&c| c == ' ').count().min(if unit == "\t" { 4 } else { unit.len() }) };
                line.drain(..gone);
            },
            2 if e.file().path == "a.rs" => {
                let own: Vec<usize> = (first..=last).filter(|&line| !empty(&list[line]) || (first..=last).all(|line| empty(&list[line]))).collect();
                let rest = |line: usize| list[line].trim_start_matches([' ', '\t']).to_string();
                if own.iter().all(|&line| rest(line).starts_with("//")) { for line in own { list[line] = list[line].replacen("// ", "", 1); } }
                else {
                    let head = |line: usize| &list[line][..list[line].len() - rest(line).len()];
                    let common = (0..).take_while(|&at| own.iter().all(|&line| head(line).len() > at && head(line).as_bytes()[at] == head(own[0]).as_bytes()[at])).count();
                    for line in own { list[line].insert_str(common, "// "); }
                }
            }
            2 => {}
            3 => { let copy: Vec<String> = list[first..=last].to_vec(); list.splice(first..first, copy); }
            4 => { list.drain(first..=last); if list.is_empty() { list.push(String::new()); } }
            5 => if first > 0 && last <= real { let line = list.remove(first - 1); list.insert(last, line); },
            6 => if last < real { let line = list.remove(last + 1); list.insert(first, line); },
            7 => {
                let to = if first == last { (last + 1).min(real).max(first) } else { last };
                if to > first {
                    // The first line keeps what it begins with, the last what it ends with.
                    let mut joined = list[first].clone();
                    for line in &list[first + 1..=to] {
                        let (one, two) = (joined.trim_end_matches([' ', '\t']).to_string(), line.trim_start_matches([' ', '\t']));
                        joined = if one.is_empty() || two.is_empty() { one + two } else { one + " " + two };
                    }
                    list.splice(first..=to, [joined]);
                }
            }
            8 | 9 => { let part = &mut list[all.0..=all.1]; part.sort_by(|a, b| lines::order(a.as_bytes(), b.as_bytes())); if item == 9 { part.reverse(); } }
            10 => { let mut line = all.0; for _ in all.0..=all.1 { if !empty(&list[line]) && list[all.0..line].contains(&list[line]) { list.remove(line); } else { line += 1; } } }
            _ => for line in &mut list[all.0..=all.1] { *line = line.trim_end_matches([' ', '\t']).to_string(); },
        }
        // What the cursor's line held, for those that only change places.
        let own = before[line_at(&whole, cursor)].clone();
        done[item] += (list != before) as usize;
        e.key(f(9)); e.key(code(KEY_RIGHT)); e.key(code(KEY_RIGHT));
        for _ in 0..item { e.key(code(KEY_DOWN)); }
        assert_eq!(e.key(enter()), Outcome::Redraw);
        let what = || format!("round {round} item {item} of {:?} at {anchor} {cursor}: {:?}", whole, text(&e));
        assert_eq!(text(&e).split('\n').map(|line| line.trim_end_matches('\r').to_string()).collect::<Vec<_>>(), list, "{}", what());
        assert_eq!(text(&e).matches("\r\n").count(), if ending == "\r\n" { list.len() - 1 } else { 0 }, "{}", what());
        let file = e.file();
        for at in [Some(file.cursor), file.anchor].into_iter().flatten() { assert!(text(&e).is_char_boundary(at) && !text(&e)[..at].ends_with('\r'), "{}", what()); }
        if [3, 5, 6, 8, 9].contains(&item) && !(cursor == high && last != line_at(&whole, high)) { assert_eq!(list[file.line()], own, "{}", what()); }
        check_lines(&file.buffer);
        // Undone and done again, with the cursor back.
        let (after, place) = (text(&e), e.file().cursor);
        if list != before {
            e.key(ctrl('u'));
            assert_eq!((text(&e), e.file().cursor), (whole.clone(), cursor), "undone: item {item} {whole:?}");
            e.key(ctrl('y'));
            assert_eq!((text(&e), e.file().cursor), (after, place), "done again: item {item} {whole:?}");
        } else { assert!(!e.file().buffer.modified() || matches!(item, 5 | 6), "nothing to do is no step to undo: {}", what()); }
    }
    assert!(done.iter().all(|&done| done > 150), "{done:?}");
}

#[test]
fn lines_of_the_largest_text() {
    // 8 MiB of 400 000 lines: in order, without the repeated ones, indented; no byte lost.
    let mut text: String = (0..400_000u32).map(|n| format!("line {}\n", n.wrapping_mul(2_654_435_761) % 300_000)).collect();
    text.push_str(&"x".repeat(buffer::LIMIT - 64 - text.len()));
    let mut e = Editor::new(text.clone().into_bytes(), "a.txt", false);
    let begun = std::time::Instant::now();
    chosen(&mut e, "Sort ");
    println!("# sorted in {:?}", begun.elapsed());
    let mut own: Vec<&str> = text.lines().collect();
    own.sort_by_key(|line| line.strip_prefix("line ").map_or((1, 0), |n| (0, n.parse::<u32>().unwrap())));
    assert_eq!(e.notice.as_deref(), Some("400001 lines sorted"));
    assert!(self::text(&e).lines().eq(own.iter().copied()));
    chosen(&mut e, "Drop repeated ones");
    own.dedup();
    assert!(self::text(&e).lines().eq(own.iter().copied()));
    e.key(ctrl('a'));
    e.key(Key(event(KEY_TAB, '\t' as u32, 0)));
    println!("# all in {:?}", begun.elapsed());
    assert!(self::text(&e).lines().all(|line| line.starts_with('\t')));
    // What would be too large is refused and changes nothing.
    let mut e = Editor::new(vec![b'a'; buffer::LIMIT], "", false);
    e.key(ctrl('d'));
    assert!(e.notice.as_ref().is_some_and(|notice| notice.contains("larger than 8 MiB")) && !e.file().buffer.modified());
    // A read-only file says so.
    let mut e = Editor::new(b"b\na\n".to_vec(), "a.rs", true);
    for item in ["Indent  Tab", "Comment / no", "Duplicate", "Delete  Ctrl+K", "Move down", "Join", "Sort ", "Drop repeated", "Drop blanks", "Capital letters"] {
        e.notice = None;
        chosen(&mut e, item);
        assert!(e.notice.as_ref().is_some_and(|notice| notice.contains("READ-ONLY")), "{item}: {:?}", e.notice);
        assert_eq!(self::text(&e), "b\na\n");
    }
}

// The text with every cursor: `|`, or `‖` for the one the screen follows when there are several, and `«` at the other end of
// what is selected at it.
fn all_shown(e: &Editor) -> String {
    let (mut text, file) = (text(e), e.file());
    let mut places = Vec::new();
    for (index, spot) in file.spots().iter().enumerate() {
        places.push((spot.cursor, if index == 0 && file.several() { '‖' } else { '|' }));
        if let Some(anchor) = spot.anchor.filter(|&anchor| anchor != spot.cursor) { places.push((anchor, '«')); }
    }
    // A selection's end and the next one's start in one place: in the order of the text.
    places.sort_by_key(|&(at, _)| at);
    for (at, c) in places.into_iter().rev() { text.insert(at, c); }
    text
}
// The editor with cursors where `|` stands, each with what a `«` before it begins.
fn with_cursors(text: &str, path: &str) -> Editor {
    let (mut bare, mut spots, mut anchor) = (String::new(), Vec::new(), None);
    for c in text.chars() { match c { '«' => anchor = Some(bare.len()), '|' => spots.push(buffer::Spot { cursor: bare.len(), anchor: anchor.take(), goal: None }), c => bare.push(c) } }
    let mut e = opened(&bare, path);
    e.file_mut().stand_all(&spots);
    e
}
fn keys(before: &str, path: &str, keys: &[Key]) -> String { let mut e = with_cursors(before, path); for &key in keys { e.key(key); } all_shown(&e) }
fn both(code: u16) -> Key { Key(event(code, 0, MOD_CTRL | MOD_SHIFT)) }

// What Ctrl+C or Ctrl+X takes.
fn taken(e: &mut Editor, cut: bool) -> String {
    e.system = true;
    let outcome = e.key(ctrl(if cut { 'x' } else { 'c' }));
    e.system = false;
    match outcome { Outcome::Copy(text) => String::from_utf8(text).unwrap(), _ => String::from("nothing") }
}
fn last_row(e: &mut Editor) -> String { draw(e, 80, 25).0[24].trim().to_string() }

#[test]
fn columns_are_selected_and_changed() {
    let (up, down) = (both(KEY_UP), both(KEY_DOWN));
    let mut e = marked("one| two\nab\nthree four\n\nlast line\n", "x.txt");
    e.key(down);
    assert_eq!(all_shown(&e), "one| two\nab\nthree four\n\nlast line\n", "the next line ends before the column");
    e.key(down);
    assert_eq!(all_shown(&e), "one| two\nab\nthr‖ee four\n\nlast line\n");
    e.key(shift(KEY_RIGHT)); e.key(shift(KEY_RIGHT));
    assert_eq!(all_shown(&e), "one« t|wo\nab\nthr«ee‖ four\n\nlast line\n");
    e.key(shift(KEY_DOWN)); e.key(shift(KEY_DOWN));
    assert_eq!(all_shown(&e), "one« t|wo\nab\nthr«ee| four\n\nlas«t ‖line\n");
    assert!(draw(&mut e, 80, 25).0[0].contains("3 cursors  Ln 5 Col 6"));
    // Back to the lines above the one it was begun in, and to the left of its column.
    e.key(shift(KEY_UP)); e.key(shift(KEY_UP));
    assert_eq!(all_shown(&e), "one« t|wo\nab\nthr«ee‖ four\n\nlast line\n");
    for _ in 0..4 { e.key(shift(KEY_LEFT)); }
    assert_eq!(all_shown(&e), "o|ne« two\na|b«\nt‖hr«ee four\n\nlast line\n");
    // What is typed comes in place of the block, in every line of it; one step for undo.
    typed(&mut e, "XY");
    assert_eq!(all_shown(&e), "oXY| two\naXY|\ntXY‖ee four\n\nlast line\n");
    e.key(code(KEY_BACKSPACE));
    assert_eq!(all_shown(&e), "oX| two\naX|\ntX‖ee four\n\nlast line\n");
    e.key(ctrl('u'));
    assert_eq!(all_shown(&e), "o|ne« two\na|b«\nt‖hr«ee four\n\nlast line\n");
    e.key(ctrl('y'));
    assert_eq!(all_shown(&e), "oX| two\naX|\ntX‖ee four\n\nlast line\n");
    e.key(ctrl('u'));
    // Undone, it is the block again.
    e.key(shift(KEY_END));
    assert_eq!(all_shown(&e), "one« two|\nab\nthr«ee four‖\n\nlast line\n");
    e.key(shift(KEY_HOME));
    assert_eq!(all_shown(&e), "|one« two\n|ab«\n‖thr«ee four\n\nlast line\n");
    e.key(code(KEY_ESC));
    assert_eq!(all_shown(&e), "one two\nab\n|thr«ee four\n\nlast line\n", "one cursor again");
    e.key(up); e.key(up);
    assert_eq!(all_shown(&e), "‖one« two\n|ab«\n|thr«ee four\n\nlast line\n", "from what was selected");
    e.key(code(KEY_DELETE));
    assert_eq!(all_shown(&e), "‖ two\n|\n|ee four\n\nlast line\n");
    // By the page, and no further than the text goes.
    let mut e = marked(&format!("|{}", "abc\n".repeat(100)), "x.txt");
    draw(&mut e, 80, 25);
    e.key(down); e.key(shift(KEY_RIGHT)); e.key(shift(KEY_PAGE_DOWN));
    let page = e.file().spots().len();
    assert!((20..=25).contains(&page));
    e.key(shift(KEY_PAGE_UP));
    assert_eq!(e.file().spots().len(), 2);
    for _ in 0..6 { e.key(shift(KEY_PAGE_DOWN)); }
    assert_eq!((e.file().spots().len(), e.file().line()), (101, 100), "a block from the lines' start has the empty ones too");
    for _ in 0..5 { e.key(shift(KEY_RIGHT)); }
    e.key(shift(KEY_LEFT));
    assert_eq!(e.file().spots().iter().map(|spot| spot.range().1 - spot.range().0).sum::<usize>(), 200, "not past the longest line");
    // Tabs and wide letters go by the columns they are shown at.
    let mut e = marked("a\tb\n|  \n\u{416}\u{416}\u{416}\u{416}\u{416}\u{416}\n\tx\n", "x.txt");
    e.file_mut().select_block((0, 4), (3, 5), 4);
    assert_eq!(all_shown(&e), "a\t«b|\n  \n\u{416}\u{416}\u{416}\u{416}«\u{416}|\u{416}\n\t«x‖\n");
}

#[test]
fn columns_are_copied_and_pasted() {
    let mut e = opened("one two\nab\nthree four\n--\n  .\n", "x.txt");
    e.file_mut().select_block((0, 1), (2, 5), 4);
    assert_eq!(taken(&mut e, false), "ne t\nb\nhree", "of a line that ends within them what there is");
    // At one cursor under one another, what stands after them moved by their width.
    e.file_mut().go(23);
    assert_eq!(all_shown(&e), "one two\nab\nthree four\n-|-\n  .\n");
    e.key(ctrl('v'));
    assert_eq!(all_shown(&e), "one two\nab\nthree four\n-ne t|-\n b    .\n hree");
    e.key(ctrl('u'));
    assert_eq!(all_shown(&e), "one two\nab\nthree four\n-|-\n  .\n");
    // In place of what is selected, as one step.
    e.file_mut().select(0, 3);
    e.key(ctrl('v'));
    assert_eq!(all_shown(&e), "ne t| two\nb   ab\nhreethree four\n--\n  .\n");
    e.key(ctrl('u'));
    assert_eq!(all_shown(&e), "«one| two\nab\nthree four\n--\n  .\n");
    // Over a block of as many lines, each to its own.
    e.file_mut().select_block((0, 0), (2, 1), 4);
    e.key(ctrl('v'));
    assert_eq!(all_shown(&e), "ne t|ne two\nb|b\nhree‖hree four\n--\n  .\n");
    e.key(ctrl('u'));
    // Over fewer cursors all of it goes to each.
    e.file_mut().select_block((3, 0), (4, 2), 4);
    e.key(ctrl('v'));
    assert_eq!(text(&e), "one two\nab\nthree four\nne t\nb\nhree\nne t\nb\nhree.\n");
    e.key(ctrl('u'));
    // Cut; a short line has an empty part, so that the lines come back where they were.
    e.file_mut().select_block((0, 3), (2, 5), 4);
    assert_eq!((taken(&mut e, true).as_str(), all_shown(&e).as_str()), (" t\n\nee", "one|wo\nab\nthr‖ four\n--\n  .\n"));
    e.key(code(KEY_ESC)); e.file_mut().go(3);
    e.key(ctrl('v'));
    assert_eq!(text(&e), "one two\nab\nthree four\n--\n  .\n");
    // Selections anywhere are lines too, and one selection is text as before.
    let mut e = with_cursors("«aa| b «cc|\n«dd|\n", "x.txt");
    assert_eq!(taken(&mut e, false), "aa\ncc\ndd");
    e.key(code(KEY_ESC)); let end = e.file().buffer.len(); e.file_mut().go(end);
    e.key(ctrl('v'));
    assert_eq!(all_shown(&e), "aa b cc\ndd\naa\ncc\ndd|");
    // Nothing is selected: nothing is taken.
    let mut e = with_cursors("a|b\nc|d\n", "x.txt");
    assert_eq!((taken(&mut e, true).as_str(), all_shown(&e).as_str()), ("nothing", "a‖b\nc|d\n"));
    // Another program's text: a line for each cursor.
    e.paste_text(b"1\r\n2\r\n");
    assert_eq!(all_shown(&e), "a1‖b\nc2|d\n");
    // At each of them it would be more than a file has.
    let mut e = with_cursors(&"a|\n".repeat(cursors::MOST), "x.txt");
    e.paste_text(&vec![b'x'; buffer::LIMIT / 256]);
    assert!(text(&e) == "a\n".repeat(cursors::MOST) && last_row(&mut e).contains(Refused::TooLarge.text()), "{}", last_row(&mut e));
    // Read only: copied, not changed.
    let mut e = Editor::new(b"ab\nab\n".to_vec(), "x.txt", true);
    e.file_mut().select_block((0, 0), (1, 1), 4);
    e.key(ctrl('x')); e.key(chr('x')); e.key(ctrl('v')); e.key(enter()); e.key(code(KEY_DELETE)); e.key(code(KEY_BACKSPACE));
    assert_eq!((all_shown(&e), e.file().buffer.modified()), (String::from("«a|b\n«a‖b\n"), false));
}

#[test]
fn several_cursors_type_and_move() {
    let (left, right, home, end) = (code(KEY_LEFT), code(KEY_RIGHT), code(KEY_HOME), code(KEY_END));
    assert_eq!(keys("a|b|c\nd|\n", "x.txt", &[chr('1'), chr('2')]), "a12‖b12|c\nd12|\n");
    assert_eq!(keys("a|b|c\nd|\n", "x.txt", &[code(KEY_BACKSPACE)]), "‖c\n|\n", "two at one place are one");
    assert_eq!(keys("a|b|c|", "x.txt", &[code(KEY_BACKSPACE), ctrl('u'), ctrl('y'), chr('x')]), "x|", "made again they are one too");
    assert_eq!(keys("a|b\nc|\nd", "x.txt", &[code(KEY_DELETE)]), "a‖\nc|d");
    assert_eq!(keys("a|\r\nb|\r\nc", "x.txt", &[code(KEY_DELETE)]), "a‖b|c", "a line end is one character");
    assert_eq!(keys("«ab|c\n«ab|c\nx|yz", "x.txt", &[chr('-')]), "-‖c\n-|c\nx-|yz");
    assert_eq!(keys("fn a() {|\nfn b() {|\n", "x.rs", &[enter(), chr('x')]), "fn a() {\n    x‖\nfn b() {\n    x|\n");
    assert_eq!(keys("fn a() {|}\nfn b() {|}\n", "x.rs", &[enter()]), "fn a() {\n    ‖\n}\nfn b() {\n    |\n}\n");
    assert_eq!(keys("  a|\n   b|\n    c\n        d|\n", "x.rs", &[Key(event(KEY_TAB, '\t' as u32, 0))]), "  a ‖\n   b    |\n    c\n        d   |\n");
    // Moved each by itself; those that meet are one.
    assert_eq!(keys("a|b|c\nd|\n", "x.txt", &[left]), "‖a|bc\n|d\n");
    assert_eq!(keys("a|b|c\nd|\n", "x.txt", &[left, left]), "‖abc|\nd\n");
    assert_eq!(keys("ab|cd\n  ef|gh\n", "x.txt", &[end]), "abcd‖\n  efgh|\n");
    assert_eq!(keys("ab|cd\n  ef|gh\n", "x.txt", &[home]), "‖abcd\n  |efgh\n");
    assert_eq!(keys("ab|cd\n  ef|gh\n", "x.txt", &[ctrl_code(KEY_HOME)]), "|abcd\n  efgh\n");
    assert_eq!(keys("one t|wo\nthree f|our\n", "x.txt", &[ctrl_code(KEY_RIGHT)]), "one two\n‖three four\n|");
    assert_eq!(keys("ab|cd\n\nefgh|\n", "x.txt", &[code(KEY_DOWN), code(KEY_DOWN)]), "abcd\n\nef‖gh\n|");
    // With Shift each selects; selections that meet are one, and go the way the first went.
    assert_eq!(keys("a|b|c|d", "x.txt", &[shift(KEY_RIGHT)]), "a«b‖«c|«d|");
    assert_eq!(keys("a|b|c|d", "x.txt", &[shift(KEY_RIGHT), shift(KEY_RIGHT)]), "a«bcd|");
    assert_eq!(keys("ab|cd|", "x.txt", &[shift(KEY_HOME)]), "|abcd«");
    assert_eq!(keys("«ab|cd«ef|", "x.txt", &[right]), "ab‖cdef|");
    assert_eq!(keys("«ab|cd«ef|", "x.txt", &[left]), "‖abcd|ef");
    // Over what is there, but not over a line's end.
    let mut e = with_cursors("a|bc\nd|\n", "x.txt");
    e.key(code(KEY_INSERT)); typed(&mut e, "12");
    assert_eq!(all_shown(&e), "a12‖\nd12|\n");
    // A search, a jump and a press leave one; a letter typed after a move is a step of its own.
    let mut e = with_cursors("a|b\na|b\n", "x.txt");
    typed(&mut e, "x"); e.key(left); typed(&mut e, "y");
    assert_eq!(all_shown(&e), "ay‖xb\nay|xb\n");
    e.key(ctrl('u')); assert_eq!(all_shown(&e), "a‖xb\na|xb\n");
    e.key(ctrl('u')); assert_eq!(all_shown(&e), "a‖b\na|b\n");
    assert!(!e.file().buffer.modified());
    draw(&mut e, 80, 25);
    e.pointer(1, 2, POINTER_LEFT as u8, 0);
    assert_eq!(all_shown(&e), "ab\na|b\n");
}

#[test]
fn places_like_the_one_selected() {
    let mut e = marked("fo|o food foo\nfoo.foo\n", "x.txt");
    e.key(ctrl('n'));
    assert_eq!(all_shown(&e), "«foo| food foo\nfoo.foo\n", "the word first");
    e.key(ctrl('n'));
    assert_eq!(all_shown(&e), "«foo| food «foo‖\nfoo.foo\n", "a word is looked for whole");
    e.key(ctrl('n')); e.key(ctrl('n'));
    assert_eq!(all_shown(&e), "«foo| food «foo|\n«foo|.«foo‖\n");
    e.key(ctrl('n'));
    assert_eq!((e.file().spots().len(), last_row(&mut e).as_str()), (4, "There are no more places like this"));
    typed(&mut e, "a");
    assert_eq!(all_shown(&e), "a| food a|\na|.a‖\n");
    // What was selected by hand is found within words, from there on and round to the start.
    let mut e = marked("foo food «foo|\nfoo\n", "x.txt");
    for _ in 0..3 { e.key(ctrl('n')); }
    assert_eq!(all_shown(&e), "«foo| «foo‖d «foo|\n«foo|\n");
    // All at once; the screen stays.
    let mut e = marked("a b a b a|\n", "x.txt");
    chosen(&mut e, "All places like this");
    assert_eq!(all_shown(&e), "«a| b «a| b «a‖\n");
    // Places do not lie over each other.
    let mut e = marked("«aa|aaa", "x.txt");
    chosen(&mut e, "All places like this");
    assert_eq!(all_shown(&e), "«aa‖«aa|a");
    let mut e = marked("a |  b", "x.txt");
    e.key(ctrl('n'));
    assert_eq!((all_shown(&e).as_str(), last_row(&mut e).as_str()), ("a |  b", "There is no word at the cursor"));
    // No more than there may be.
    let mut e = marked(&format!("|{}", "ab ".repeat(600)), "x.txt");
    chosen(&mut e, "All places like this");
    assert_eq!(e.file().spots().len(), cursors::MOST);
    assert!(last_row(&mut e).contains("512 cursors"));
    // Each line of what is selected.
    let mut e = marked("a«b\n\ncde\nf|g\n", "x.txt");
    e.key(ctrl('l'));
    assert_eq!(all_shown(&e), "a«b‖\n|\n«cde|\n«f|g\n");
    let mut e = marked("«ab\ncd\n|ef", "x.txt");
    e.key(ctrl('l'));
    assert_eq!(all_shown(&e), "«ab‖\n«cd|\nef");
    let mut e = marked("ab|", "x.txt");
    e.key(ctrl('l'));
    assert_eq!(last_row(&mut e), "Select some lines first");
    let mut e = marked(&format!("«{}|", "x\n".repeat(1000)), "x.txt");
    e.key(ctrl('l'));
    assert_eq!((e.file().spots().len(), last_row(&mut e).contains("512")), (cursors::MOST, true));
}

#[test]
fn lines_with_several_cursors() {
    let tab = Key(event(KEY_TAB, '\t' as u32, 0));
    // Lines apart: each of them, and not those between.
    assert_eq!(keys("a|\nb\nc|\n", "x.rs", &[ctrl('/')]), "// a‖\nb\n// c|\n");
    assert_eq!(keys("«a\nb|\nc\n«d\ne|\n", "x.rs", &[tab]), "«    a\n    b‖\nc\n«    d\n    e|\n");
    assert_eq!(keys("    a|\n    b\n    c|\n", "x.rs", &[Key(event(KEY_TAB, '\t' as u32, MOD_SHIFT))]), "a‖\n    b\nc|\n");
    assert_eq!(keys("ab|\nc\nde|\nf\n", "x.txt", &[ctrl('k')]), "c‖\nf|\n");
    assert_eq!(keys("a|\nb|\nc\nd|", "x.txt", &[ctrl('k')]), "c|", "the last line's end goes with it, and two that meet are one");
    assert_eq!(keys("a|\nb\nc|\n", "x.txt", &[ctrl('k'), ctrl('u')]), "a‖\nb\nc|\n");
    let mut e = with_cursors("a |\nb \nc |\n", "x.txt");
    chosen(&mut e, "Drop blanks at the ends");
    assert_eq!(all_shown(&e), "a‖\nb \nc|\n");
    // Beside each other they are lines selected.
    assert_eq!(keys("a|\nb|\nc\n", "x.txt", &[ctrl('d')]), "a\nb\na‖\nb|\nc\n");
    assert_eq!(keys("a\nb|\nc|\nd\n", "x.txt", &[ctrl_code(KEY_UP)]), "b‖\nc|\na\nd\n");
    assert_eq!(keys("a\nb|\nc|\nd\n", "x.txt", &[ctrl_code(KEY_DOWN), ctrl('u')]), "a\nb‖\nc|\nd\n");
    // Those apart cannot be put in another order.
    for key in [ctrl('d'), ctrl_code(KEY_UP), ctrl_code(KEY_DOWN), ctrl('j')] {
        let mut e = with_cursors("a|\nb\nc|\n", "x.txt");
        e.key(key);
        assert_eq!((all_shown(&e).as_str(), last_row(&mut e).as_str()), ("a‖\nb\nc|\n", "The cursors are in lines apart: this is for lines beside each other"));
    }
    // Letters: in every selection, in the word at each cursor, in a word with two of them once.
    let mut e = with_cursors("o|ne «two| thr«ee| f|ou|r\n", "x.txt");
    chosen(&mut e, "Capital letters");
    assert_eq!(all_shown(&e), "O‖NE «TWO| thr«EE| F|OU|R\n");
    e.key(ctrl('u'));
    assert_eq!(all_shown(&e), "o‖ne «two| thr«ee| f|ou|r\n");
    let mut e = with_cursors("|ab«cd|ef\n", "x.txt");
    chosen(&mut e, "Capital letters");
    assert_eq!(text(&e), "ABCDEF\n");
}

#[test]
fn the_mouse_makes_cursors_and_columns() {
    let mut e = marked("|abcdef\nab\nabcdef\nabc\n", "x.txt");
    draw(&mut e, 80, 25);
    let press = |e: &mut Editor, x: usize, y: usize| { e.pointer(x, y, POINTER_LEFT as u8, 0); e.pointer(x, y, 0, 0); };
    let top = 1;
    press(&mut e, 1, top);
    e.modifiers = MOD_CTRL;
    press(&mut e, 2, top + 2);
    assert_eq!(all_shown(&e), "a|bcdef\nab\nab‖cdef\nabc\n");
    // One pressed again goes; the last stays.
    press(&mut e, 1, top);
    assert_eq!(all_shown(&e), "abcdef\nab\nab|cdef\nabc\n");
    press(&mut e, 2, top + 2);
    assert_eq!(all_shown(&e), "abcdef\nab\nab|cdef\nabc\n");
    // Dragged: columns, past the end of a line that is shorter too.
    e.pointer(3, top, POINTER_LEFT as u8, 0);
    assert_eq!(e.pointer(3, top, POINTER_LEFT as u8, 0), Outcome::Ignored);
    e.pointer(4, top + 1, POINTER_LEFT as u8, 0); e.pointer(5, top + 2, POINTER_LEFT as u8, 0);
    assert_eq!(all_shown(&e), "abc«de|f\nab\nabc«de‖f\nabc\n");
    e.pointer(10, top + 20, POINTER_LEFT as u8, 0);
    assert_eq!(all_shown(&e), "abc«def|\nab\nabc«def|\nabc‖\n");
    e.pointer(10, top + 20, 0, 0);
    e.modifiers = 0;
    press(&mut e, 0, top);
    assert_eq!(all_shown(&e), "|abcdef\nab\nabcdef\nabc\n");
}

#[test]
fn several_cursors_are_drawn_and_stay_in_their_pane() {
    let mut e = with_cursors("ab|c\nde|\n«fg|h\n", "x.txt");
    let (_, cells, cursor) = draw(&mut e, 40, 12);
    let top = 1;
    let standing = Style::new(CLASSIC.panel.bg, CLASSIC.panel.fg);
    let at = |x: usize, y: usize| cells[(top + y) * 40 + x].style;
    assert_eq!((at(2, 0), at(2, 1), at(2, 2)), (standing, standing, standing), "within a line, at its end and after what is selected");
    assert_eq!((at(0, 2), at(1, 2)), (CLASSIC.selected, CLASSIC.selected));
    assert_eq!((at(1, 0), at(3, 1)), (CLASSIC.panel, CLASSIC.panel));
    assert_eq!(cursor, Some((2, top)));
    // The list of keys, all of it on a screen of 25 lines.
    e.key(f(1));
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen_has(&screen, "Arrows, Home/End") && screen_has(&screen, "Ctrl+Shift+") && screen_has(&screen, "A text not saved"));
    e.key(code(KEY_ESC));
    // A file in two panes: the other one has its own place, and going there leaves one cursor.
    e.key(f(5));
    typed(&mut e, "x");
    draw(&mut e, 80, 25);
    assert_eq!(all_shown(&e), "abx‖c\ndex|\nx|h\n");
    e.key(f(6));
    typed(&mut e, "y");
    assert_eq!(text(&e).matches('y').count(), 1);
    e.key(f(6));
    typed(&mut e, "z");
    assert_eq!(text(&e).matches('z').count(), 1);
}

// Keys at several cursors against letters and cursors in one list.
#[test]
fn random_keys_at_several_cursors() {
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Item { Letter(char), Cursor(bool) }
    use Item::*;
    let mut seed = 7u64;
    let mut random = |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % below as u64) as usize };
    let said = |items: &[Item]| items.iter().map(|item| match item { Letter(c) => *c, Cursor(true) => '‖', Cursor(false) => '|' }).collect::<String>();
    // Cursors beside each other are one.
    let settled = |items: &mut Vec<Item>| {
        let mut out: Vec<Item> = Vec::new();
        for &item in items.iter() { match (out.last_mut(), item) { (Some(Cursor(main)), Cursor(other)) => *main |= other, _ => out.push(item) } }
        *items = out;
    };
    for round in 0..3000 {
        let mut items: Vec<Item> = (0..random(40)).map(|_| Letter(['a', 'b', ' ', '\n', '\u{44f}', '\u{20ac}', '\n', '_'][random(8)])).collect();
        for main in 0..1 + random(6) { let at = random(items.len() + 1); items.insert(at, Cursor(main == 0)); }
        settled(&mut items);
        let start = said(&items).replace('‖', "").replace('|', "");
        let mut e = opened(&start, "x.txt");
        let spots = |items: &[Item]| {
            let (mut at, mut spots) = (0, Vec::new());
            for item in items { match item { Letter(c) => at += c.len_utf8(), Cursor(main) => spots.insert(if *main { 0 } else { spots.len() }, buffer::Spot::at(at)) } }
            spots
        };
        e.file_mut().stand_all(&spots(&items));
        let plain = |items: &[Item]| { let text = said(items); if items.iter().filter(|item| matches!(item, Cursor(_))).count() == 1 { text.replace('‖', "|") } else { text } };
        assert_eq!(all_shown(&e), plain(&items));
        let (mut before, mut steps) = (vec![items.clone()], 0);
        for _ in 0..random(25) {
            let what = random(6);
            let old = items.clone();
            let key = match what {
                0 | 1 => { let c = ['x', '\u{44b}', '9'][random(3)]; let mut out = Vec::new(); for &item in &items { if let Cursor(_) = item { out.push(Letter(c)); } out.push(item); } items = out; chr(c) }
                2 => { let mut out: Vec<Item> = Vec::new(); for &item in &items { if let (Cursor(_), Some(Letter(_))) = (item, out.last()) { out.pop(); } out.push(item); } items = out; code(KEY_BACKSPACE) }
                3 => { let mut out = Vec::new(); let mut skip = false; for &item in &items { match item { Letter(_) if skip => skip = false, Letter(_) => out.push(item), Cursor(_) => { out.push(item); skip = true; } } } items = out; code(KEY_DELETE) }
                4 => { for at in 1..items.len() { if let (Letter(_), Cursor(_)) = (items[at - 1], items[at]) { items.swap(at - 1, at); } } code(KEY_LEFT) }
                _ => { for at in (1..items.len()).rev() { if let (Cursor(_), Letter(_)) = (items[at - 1], items[at]) { items.swap(at - 1, at); } } code(KEY_RIGHT) }
            };
            settled(&mut items);
            e.key(key);
            assert_eq!(all_shown(&e), plain(&items), "round {round}: {:?} after {:?}", key.code(), said(&old));
            if what < 4 && random(3) == 0 { e.file_mut().buffer.close_group(); before.push(items.clone()); steps += 1; }
        }
        check_lines(&e.file().buffer);
        // Back to the start and on again.
        let end = text(&e);
        while e.file().buffer.undoable(false) { e.key(ctrl('u')); }
        assert_eq!(text(&e), start, "round {round}, {steps} steps");
        while e.file().buffer.undoable(true) { e.key(ctrl('y')); }
        assert_eq!(text(&e), end, "round {round}");
        check_lines(&e.file().buffer);
    }
}

// As many cursors as there may be, all over the largest text: the time and the memory of a letter.
#[test]
fn the_most_cursors_in_the_largest_text() {
    let line = "0123456789 abcdefghij klmnopqrst\n";
    let count = (buffer::LIMIT - 100_000) / line.len();
    let mut e = opened(&line.repeat(count), "x.txt");
    let spots: Vec<buffer::Spot> = (0..cursors::MOST).map(|index| buffer::Spot::at(index * (count / cursors::MOST) * line.len() + 11)).collect();
    e.file_mut().stand_all(&spots);
    let (started, before) = (std::time::Instant::now(), e.file().buffer.memory());
    typed(&mut e, &"x".repeat(100));
    for _ in 0..20 { e.key(code(KEY_BACKSPACE)); }
    let took = started.elapsed();
    assert_eq!(e.file().buffer.len(), count * line.len() + 80 * cursors::MOST);
    // One piece for what was typed at each, however long it is.
    let more = e.file().buffer.memory() - before;
    assert!(more < 64 << 10, "{more} bytes more");
    e.key(ctrl('u'));
    assert!(!e.file().buffer.modified() && e.file().spots() == spots);
    println!("{more} bytes more, 120 keys at {} cursors in {} bytes: {took:?}", cursors::MOST, count * line.len());
}

// Every command at random with several cursors: they stay at characters of the text and apart from each other, and all of it
// is undone and made again.
#[test]
fn random_commands_at_several_cursors() {
    let mut seed = 99u64;
    let mut random = |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % below as u64) as usize };
    let keys = [both(KEY_UP), both(KEY_DOWN), both(KEY_DOWN), shift(KEY_UP), shift(KEY_DOWN), shift(KEY_LEFT), shift(KEY_RIGHT), shift(KEY_RIGHT), shift(KEY_HOME), shift(KEY_END), code(KEY_LEFT), code(KEY_RIGHT), code(KEY_UP), code(KEY_DOWN),
                code(KEY_HOME), code(KEY_END), ctrl_code(KEY_LEFT), ctrl_code(KEY_RIGHT), ctrl_code(KEY_UP), ctrl_code(KEY_DOWN), ctrl_code(KEY_HOME), ctrl_code(KEY_END), code(KEY_BACKSPACE), code(KEY_DELETE), enter(), code(KEY_TAB), shift(KEY_TAB), code(KEY_INSERT),
                chr('a'), chr('}'), chr('\u{44f}'), ctrl('n'), ctrl('n'), ctrl('l'), ctrl('c'), ctrl('x'), ctrl('v'), ctrl('v'), ctrl('u'), ctrl('y'), ctrl('/'), ctrl('d'), ctrl('k'), ctrl('j'), ctrl(']'), code(KEY_ESC), f(5), f(6)];
    let mut most = 0;
    for round in 0..4000 {
        let path = ["a.rs", "a.txt", "a.py"][random(3)];
        let line_end = ["\n", "\r\n"][random(2)];
        let start: String = (0..random(60)).map(|_| ["a", "ab", " ", "    ", "\t", "{", "}", "// ", "\u{44f}\u{44e}", "\u{20ac}", "1", line_end, line_end, line_end][random(14)]).collect();
        let mut e = opened(&start, path);
        draw(&mut e, 40, 12);
        let mut pressed = Vec::new();
        for _ in 0..40 {
            let more = e.file().several();
            match random(12) {
                0 => { e.modifiers = if random(2) == 0 { MOD_CTRL } else { 0 }; let (x, y) = (random(20), 1 + random(10)); pressed.push(format!("press {x} {y} {}", e.modifiers)); e.pointer(x, y, POINTER_LEFT as u8, 0); if random(2) == 0 { e.pointer(random(20), 1 + random(10), POINTER_LEFT as u8, 0); } e.pointer(x, y, 0, 0); e.modifiers = 0; }
                1 => { let item = ["Capital letters", "Small letters", "All places like this", "Sort", "Drop repeated ones", "Drop blanks at the ends"][random(6)]; pressed.push(String::from(item)); chosen(&mut e, item); draw(&mut e, 40, 12); }
                _ => {
                    let key = keys[random(keys.len())];
                    if key.code() == keys::Code::Esc && !more && e.file().anchor.is_none() { continue; }
                    pressed.push(format!("{:?} {:?} {}{}", key.code(), key.char(), key.shift() as u8, key.ctrl() as u8));
                    e.key(key);
                }
            }
            if random(4) == 0 { draw(&mut e, 40, 12); }
            let (now, spots) = (e.file().buffer.text(), e.file().spots());
            most = most.max(spots.len());
            let whole = String::from_utf8(now).unwrap_or_else(|_| panic!("round {round}: not UTF-8 after {pressed:?}"));
            let mut ranges: Vec<(usize, usize)> = spots.iter().map(buffer::Spot::range).collect();
            assert!(ranges.iter().all(|&(from, to)| whole.is_char_boundary(from) && whole.is_char_boundary(to)), "round {round}: {ranges:?} in {whole:?} after {pressed:?}");
            ranges.sort();
            assert!(ranges.windows(2).all(|two| two[0].1 <= two[1].0 && two[0] != two[1]), "round {round}: {ranges:?} after {pressed:?}");
        }
        for file in 0..e.files().len() { check_lines(&e.files()[file].buffer); }
        let end = text(&e);
        let mut steps = 0;
        while e.file().buffer.undoable(false) { e.key(ctrl('u')); steps += 1; }
        assert_eq!(text(&e), start, "round {round}: {pressed:?}");
        for _ in 0..steps { e.key(ctrl('y')); }
        assert_eq!(text(&e), end, "round {round}: {pressed:?}");
    }
    assert!(most > 8, "{most}");
}

// ---- large files by window (257-APP-0309) ----

/// A file on a disk: what it holds, whether it is still the one opened, and how often and how much of it was read at once.
#[derive(Clone, Default)]
struct OnDisk(std::rc::Rc<std::cell::RefCell<(Vec<u8>, bool, usize, usize)>>);
impl OnDisk {
    fn new(text: &[u8]) -> Self { let disk = Self::default(); disk.0.borrow_mut().0 = text.to_vec(); disk }
    fn window(&self) -> Buffer { Buffer::window(Box::new(self.clone()), &mut |_, _| true).unwrap() }
    fn spoil(&self) { self.0.borrow_mut().1 = true; }
    fn reads(&self) -> usize { std::mem::take(&mut self.0.borrow_mut().2) }
}
impl origin::Origin for OnDisk {
    fn size(&self) -> u64 { self.0.borrow().0.len() as u64 }
    fn read(&mut self, offset: u64, out: &mut [u8]) -> usize {
        let mut own = self.0.borrow_mut();
        (own.2, own.3) = (own.2 + 1, own.3.max(out.len()));
        if own.1 { return 0; }
        let from = (offset as usize).min(own.0.len());
        let n = out.len().min(own.0.len() - from);
        out[..n].copy_from_slice(&own.0[from..from + n]);
        n
    }
    fn same(&mut self) -> bool { !self.0.borrow().1 }
}
/// The text written into a new file that takes the old one's place, as the program does it; the old one is gone then.
fn written(buffer: &mut Buffer, old: &OnDisk) -> OnDisk {
    if !buffer.keep() { assert!(buffer.forget()); }
    let new = OnDisk::default();
    let ends = buffer.write(&mut |at, part| { let mut own = new.0.borrow_mut(); assert_eq!(own.0.len(), at); own.0.extend_from_slice(part); Ok(()) }, &mut |_, _| true).unwrap();
    old.spoil();
    old.0.borrow_mut().0.fill(b'\n');
    buffer.written(Box::new(new.clone()), ends);
    buffer.mark_saved();
    new
}
fn dice(mut seed: u64) -> impl FnMut(usize) -> usize { move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n.max(1) as u64) as usize } }

// The same keys' work on a text in its file as on a byte vector: undone and made again past any number of saves.
#[test]
fn a_text_in_its_file_matches_a_byte_vector() {
    let mut random = dice(0x9E37_79B9_7F4A_7C15);
    let alphabet: [&[u8]; 6] = [b"a", b"\n", b"\r\n", "ж".as_bytes(), b"xyz", b"\xFF"];
    let (mut saves, mut forgotten) = (0, 0);
    for round in 0..12 {
        let size = [0, 10, 3000, 5000, 40_000, 700_000][round % 6];
        let mut original: Vec<u8> = Vec::new();
        while original.len() < size { original.extend_from_slice(alphabet[random(if round > 5 { 6 } else { 2 })]); if random(400) == 0 { original.extend_from_slice(&[b'-'; 5000]); } }
        let mut disk = OnDisk::new(&original);
        let mut b = disk.window();
        assert!(b.windowed() && b.line_count() == lines_of(&original).len());
        let mut model = original;
        let (mut history, mut future) = (vec![model.clone()], Vec::<Vec<u8>>::new());
        for step in 0..400 {
            match random(12) {
                0..=3 => {
                    let at = random(model.len() + 1);
                    let data: Vec<u8> = (0..1 + random(3)).flat_map(|_| alphabet[random(6)].iter().copied()).collect();
                    b.insert(at, &data, false).unwrap();
                    model.splice(at..at, data);
                    history.push(model.clone()); future.clear();
                }
                4..=6 if !model.is_empty() => {
                    let start = random(model.len());
                    let wide = if random(3) == 0 { model.len() / 2 } else { 6 };
                    let end = (start + 1 + random(wide)).min(model.len());
                    b.delete(start, end, false).unwrap();
                    model.drain(start..end);
                    history.push(model.clone()); future.clear();
                }
                7 if model.len() > 20 => {
                    // Some places at once, one beside the other or far apart.
                    let (mut places, mut at) = (Vec::new(), random(model.len()));
                    let wide = [3, 60, 9000][random(3)];
                    while at < model.len() && places.len() < 900 { let end = (at + random(4)).min(model.len()); places.push((at, end)); at = end + 1 + random(wide); }
                    let mut next = places.iter();
                    b.replace_all(&mut |_, out| Ok(next.next().map(|&place| { out.extend_from_slice(b"|\n"); place }))).unwrap();
                    for &(start, end) in places.iter().rev() { model.splice(start..end, *b"|\n"); }
                    history.push(model.clone()); future.clear();
                }
                8..=9 if history.len() > 1 => { b.undo().unwrap(); future.push(history.pop().unwrap()); model = history.last().unwrap().clone(); }
                10 if !future.is_empty() => { b.redo().unwrap(); model = future.pop().unwrap(); history.push(model.clone()); }
                11 if random(4) == 0 => {
                    disk = written(&mut b, &disk);
                    assert!(disk.0.borrow().0 == model && !b.modified());
                    saves += 1;
                }
                11 if random(9) == 0 => { assert!(b.forget() && b.undo().is_none() && b.history() == 0); (history, future) = (vec![model.clone()], Vec::new()); forgotten += 1; }
                _ => {}
            }
            assert_eq!(b.len(), model.len(), "round {round}, step {step}");
            for _ in 0..4 {
                let at = random(model.len() + 1);
                assert_eq!(b.byte(at), model.get(at).copied());
                let line = b.line_of(at);
                assert!(b.line_start(line) <= at && (line + 1 == b.line_count() || b.line_start(line + 1) > at), "round {round}, step {step}");
            }
            if step % 40 == 0 { assert!(b.text() == model, "round {round}, step {step}"); let starts = lines_of(&model); assert_eq!(b.line_count(), starts.len()); for (line, &start) in starts.iter().enumerate() { if random(starts.len() / 200) == 0 { assert_eq!((b.line_start(line), b.line_of(start)), (start, line)); } } }
        }
        // All of it back, past the saves.
        while history.len() > 1 { b.undo().unwrap(); history.pop(); }
        assert!(b.text() == history[0] && b.undo().is_none() && !b.lost());
    }
    assert!(saves > 40 && forgotten > 3, "{saves} {forgotten}");
}

// Every key and command at random does the same to a text in its file as to one in memory.
#[test]
fn an_editor_by_window_does_what_one_in_memory_does() {
    let mut random = dice(0xD1B5_4A32_D192_ED03);
    let words = ["ab", "(", ")", "{ ", "}", " ", "  ", "\t", "\n", "\r\n", "жук", "Ab_1", "9", "\u{1F980}", "x\n\n", "ab ab\n"];
    let keys = [both(KEY_UP), both(KEY_DOWN), shift(KEY_UP), shift(KEY_DOWN), shift(KEY_LEFT), shift(KEY_RIGHT), shift(KEY_HOME), shift(KEY_END), code(KEY_LEFT), code(KEY_RIGHT), code(KEY_UP), code(KEY_DOWN), code(KEY_PAGE_DOWN), code(KEY_PAGE_UP),
                code(KEY_HOME), code(KEY_END), ctrl_code(KEY_LEFT), ctrl_code(KEY_RIGHT), ctrl_code(KEY_UP), ctrl_code(KEY_DOWN), ctrl_code(KEY_HOME), ctrl_code(KEY_END), code(KEY_BACKSPACE), code(KEY_DELETE), enter(), code(KEY_TAB), shift(KEY_TAB),
                chr('a'), chr('}'), chr('я'), chr('('), ctrl('n'), ctrl('l'), ctrl('a'), ctrl('c'), ctrl('x'), ctrl('v'), ctrl('v'), ctrl('u'), ctrl('u'), ctrl('y'), ctrl('d'), ctrl('k'), ctrl('j'), ctrl(']'), code(KEY_ESC), fmod(7, MOD_SHIFT), fmod(7, MOD_ALT)];
    let items = ["Capital letters", "Small letters", "All places like this", "Sort backwards", "Drop repeated ones", "Drop blanks at the ends", "Move up", "Join"];
    let mut saves = 0;
    for round in 0..200 {
        let start: String = (0..random(if round % 10 == 0 { 9000 } else { 60 })).map(|_| words[random(words.len())]).collect();
        let mut disk = OnDisk::new(start.as_bytes());
        let mut pair = [Editor::new(start.into_bytes(), "ram:a.txt", false), Editor::new(disk.window(), "ram:a.txt", false)];
        let sought = ["ab", "k$", "\\n\\n", "жук", "\\b"][random(5)];
        for e in &mut pair { e.key(f(7)); typed(e, sought); if sought.contains(['\\', '$']) { option(e, "Regular expression"); } e.key(enter()); assert!(e.dialog.is_none()); }
        let mut pressed = vec![format!("find {sought}")];
        for _ in 0..80 {
            let (item, key) = ((random(12) == 0).then(|| items[random(items.len())]), keys[random(keys.len())]);
            if item.is_none() && key.code() == keys::Code::Esc && !pair[0].file().several() && pair[0].file().anchor.is_none() { continue; }
            pressed.push(item.map_or_else(|| format!("{:?} {:?} {}{}", key.code(), key.char(), key.shift() as u8, key.ctrl() as u8), String::from));
            for e in &mut pair { match item { Some(item) => chosen(e, item), None => { e.key(key); } } }
            let [one, two] = &pair;
            assert_eq!(all_shown(one), all_shown(two), "round {round}: {pressed:?}");
            assert_eq!((one.status() + " BY=WINDOW", &one.notice), (two.status(), &two.notice), "round {round}: {pressed:?}");
            if random(20) == 0 {
                for e in &mut pair { assert_eq!(e.key(f(2)), Outcome::Save(String::from("ram:a.txt"))); }
                disk = written(&mut pair[1].file_mut().buffer, &disk);
                let len = pair[0].file().buffer.len();
                for e in &mut pair { e.saved("ram:a.txt", Ok(len)); }
                saves += 1;
            }
        }
        let [one, two] = pair.each_mut().map(labels);
        assert_eq!(one[1..23], two[1..23], "round {round}: {pressed:?}");
    }
    assert!(saves > 500, "{saves}");
}

// A line of megabytes: its columns are those of a plain count, wherever the cursor goes and whatever changes before it, and a
// key at its end does not go through all of it.
#[test]
fn a_very_long_line_is_walked_in_parts() {
    let mut random = dice(0x1234_5678_9ABC_DEF1);
    let naive = |text: &[u8], start: usize, at: usize, tab: usize| { let (mut i, mut column) = (start, 0); while i < at { let (c, n) = buffer::decode(&text[..at], i); column = if c == '\t' { (column / tab + 1) * tab } else { column + 1 }; i += n; } column };
    for windowed in [false, true] {
        for round in 0..20 {
            let mut text: Vec<u8> = (0..random(9000)).flat_map(|_| [b"a".as_slice(), b"\t", "жук".as_bytes(), b"\xD0", "🦀".as_bytes()][random(5)].iter().copied()).collect();
            let head = b"first\n".to_vec();
            text.splice(0..0, head);
            text.extend_from_slice(b"\nlast");
            let mut e = if windowed { Editor::new(OnDisk::new(&text).window(), "ram:a.txt", false) } else { Editor::new(text, "ram:a.txt", false) };
            for step in 0..60 {
                if random(3) == 0 { let (at, kinds) = (random(e.file().buffer.len() + 1), 4 + (random(5) == 0) as usize); e.file_mut().buffer.insert(at, [b"x".as_slice(), b"\t", b"\x90", "ж".as_bytes(), b"\n"][random(kinds)], false).unwrap(); }
                let text = e.file().buffer.text();
                let (at, tab) = (random(text.len() + 1), [4, 8][random(2)]);
                let start = text[..at].iter().rposition(|&b| b == b'\n').map_or(0, |at| at + 1);
                let column = naive(&text, start, at, tab);
                assert_eq!(e.file().column_of(at, tab), column, "round {round}, step {step}");
                // The row begins in the same column that the cursor was put at.
                e.settings.tab = tab;
                e.file_mut().go(at);
                let (rows, _, cursor) = draw(&mut e, 40, 10);
                let line = e.file().line() - e.file().top;
                assert_eq!(cursor, Some((column - e.file().left, 1 + line)), "round {round}, step {step}");
                let whole = &text[start..text[at..].iter().position(|&b| b == b'\n').map_or(text.len(), |end| at + end)];
                let (mut cells, mut i) = (Vec::new(), 0);
                while i < whole.len() { let (c, n) = buffer::decode(whole, i); if c == '\t' { let next = (cells.len() / tab + 1) * tab; cells.resize(next, ' '); } else { cells.push(c); } i += n; }
                let wanted: String = (0..40).map(|x| cells.get(e.file().left + x).copied().unwrap_or(' ')).collect();
                assert_eq!(rows[1 + line], wanted, "round {round}, step {step}");
            }
        }
    }
    // Eight megabytes in one line of a file.
    let disk = OnDisk::new(&[b'a'; 8 << 20]);
    let mut e = Editor::new(disk.window(), "ram:a.json", false);
    e.key(code(KEY_END));
    draw(&mut e, 80, 25);
    disk.reads();
    let started = std::time::Instant::now();
    for _ in 0..100 { typed(&mut e, "b"); draw(&mut e, 80, 25); }
    for _ in 0..50 { e.key(code(KEY_LEFT)); draw(&mut e, 80, 25); }
    let reads = disk.reads();
    assert!(reads < 4, "what is around the cursor was read already: {reads}");
    e.key(code(KEY_HOME));
    assert!(e.file().cursor == 0 && disk.reads() < 4);
    e.key(ctrl_code(KEY_RIGHT));
    println!("150 keys at the end of a line of 8 MiB: {:?}", started.elapsed());
}

// What is found in a large file, forwards and backwards, is what is found in one string.
#[test]
fn a_large_file_is_searched_both_ways() {
    let mut random = dice(0xABCD_EF01_2345_6789);
    for (pattern, regular) in [("жук", false), ("ab+c", true), ("^x.*$", true), ("c\\n+a", true), ("\\bend\\b", true), ("$", true), ("nowhere", false)] {
        let mut text = String::new();
        while text.len() < 300_000 { text.push_str(["ab", "abbbc", "c\n\na", "x end", " end ", "жук", "\n", "\r\n", "\n"][if random(500) == 0 { random(9) } else { 0 }]); }
        if pattern == "nowhere" { text = "ab\n".repeat(100_000); }
        let regex = query(pattern, regular).compile().unwrap();
        let disk = OnDisk::new(text.as_bytes());
        let mut buffer = disk.window();
        for _ in 0..30 { let at = buffer.line_start(random(buffer.line_count())); buffer.insert(at, b"x\n", false).unwrap(); }
        let text = buffer.text();
        let (mut all, mut search) = (Vec::new(), regex::Search::new(&regex));
        let mut next = search.find(&text, 0, &mut || false).unwrap();
        while let Some(found) = next { all.push(found); next = search.after(&text, found.1, &mut || false).unwrap(); }
        assert!(all.len() > 5 || pattern == "nowhere", "{pattern}: {}", all.len());
        for _ in 0..60 {
            let at = random(text.len() + 1);
            let from = if random(2) == 0 && !all.is_empty() { all[random(all.len())] } else { (at, at) };
            let after = regex::Search::new(&regex).after(&text, from.1, &mut || false).unwrap();
            assert_eq!(find::find(&regex, &buffer, from, false, &mut || false).unwrap(), after.map(|found| (found, false)).or(all.first().map(|&found| (found, true))), "{pattern} after {from:?}");
            let before = all.iter().rev().find(|&&found| found.1 <= from.0 && found != from);
            assert_eq!(find::find(&regex, &buffer, from, true, &mut || false).unwrap(), before.map(|&found| (found, false)).or(all.last().map(|&found| (found, true))), "{pattern} before {from:?}");
        }
    }
}

// What would take more memory than there is, or needs the text in memory, is refused and said.
#[test]
fn what_a_large_file_does_not_allow_is_said() {
    let line = b"one line of the log\n";
    let disk = OnDisk::new(&line.repeat(1_000_000));
    let mut e = Editor::new(disk.window(), "ram:a.log", false);
    assert!(e.file().buffer.memory() < 1 << 20, "{}", e.file().buffer.memory());
    let said = |e: &mut Editor| { let (rows, ..) = draw(e, 100, 25); rows[24].trim().to_string() };
    e.key(ctrl('a'));
    e.key(ctrl('c'));
    assert_eq!(said(&mut e), "Too much at once: in a large file this is done with up to 8 MiB");
    chosen(&mut e, "Sort backwards");
    assert_eq!(said(&mut e), "Too much at once: in a large file this is done with up to 8 MiB");
    assert!(!e.file().buffer.modified());
    // Each of a million lines changed as one step: its parts stay in the file.
    let started = std::time::Instant::now();
    e.key(ctrl_code(KEY_HOME));
    e.key(fmod(7, MOD_CTRL));
    cleared(&mut e, "of the");
    e.key(enter());
    cleared(&mut e, "in a");
    e.key(enter());
    assert_eq!((said(&mut e).as_str(), e.file().buffer.len()), ("Replaced 1000000", 18_000_000));
    assert_eq!((e.file().buffer.bytes(17_999_964, 18_000_000), e.file().buffer.line_count()), (b"one line in a log\n".repeat(2), 1_000_001));
    println!("a million places replaced in {:?}, {} bytes of memory", started.elapsed(), e.file().buffer.memory());
    e.key(ctrl('u'));
    assert!(e.file().buffer.text() == line.repeat(1_000_000) && !e.file().buffer.modified());
    // Most of it deleted and saved: what went is no longer kept.
    e.key(ctrl('a'));
    e.key(shift(KEY_UP));
    e.key(code(KEY_DELETE));
    assert_eq!(e.key(f(2)), Outcome::Save(String::from("ram:a.log")));
    assert!(said(&mut e).contains("a.log: earlier changes can no longer be undone"));
    let disk = written(&mut e.file_mut().buffer, &disk);
    e.saved("ram:a.log", Ok(20));
    assert_eq!((disk.0.borrow().0.as_slice(), e.file().buffer.modified()), (line.as_slice(), false));
    // Some of it deleted and saved: it comes back.
    let disk = OnDisk::new(&line.repeat(1_000_000));
    let mut e = Editor::new(disk.window(), "ram:a.log", false);
    let end = e.file().buffer.line_start(300_000);
    e.file_mut().select(0, end);
    e.key(code(KEY_DELETE));
    typed(&mut e, "new\n");
    assert_eq!(e.key(f(2)), Outcome::Save(String::from("ram:a.log")));
    written(&mut e.file_mut().buffer, &disk);
    e.saved("ram:a.log", Ok(1));
    while e.file().buffer.undoable(false) { e.key(ctrl('u')); }
    assert!(e.file().buffer.text() == line.repeat(1_000_000) && e.file().buffer.modified());
}

// A file that another program changed, or that cannot be read, is never saved over with what is not known of it.
#[test]
fn a_file_that_is_no_longer_the_one_opened() {
    let line = b"one line of the log\n";
    let whole = line.repeat(100_000);
    let disk = OnDisk::new(&whole);
    // Read to its end or not at all.
    assert_eq!(Buffer::window(Box::new(disk.clone()), &mut |done, all| { assert_eq!(all, whole.len()); done < 1_000_000 }).err(), Some(Refused::Stopped));
    let mut e = Editor::new(disk.window(), "ram:a.log", false);
    typed(&mut e, "x");
    draw(&mut e, 100, 25);
    // Its start is still kept: a key there reads nothing, but a save asks first.
    disk.spoil();
    typed(&mut e, "y");
    assert_eq!(e.key(f(2)), Outcome::Save(String::from("ram:a.log")));
    let mut parts = 0;
    assert_eq!(e.file().buffer.write(&mut |_, _| { parts += 1; Ok(()) }, &mut |_, _| true).err().as_deref(), Some(Refused::Lost.text()));
    assert_eq!((parts, e.file().buffer.lost()), (0, true));
    e.saved("ram:a.log", Err(String::from(Refused::Lost.text())));
    assert_eq!(e.key(f(2)), Outcome::Redraw);
    let rows = draw(&mut e, 100, 25).0;
    assert!(rows[24].starts_with("The file was changed by another program or cannot be read"), "{rows:#?}");
    typed(&mut e, "z");
    assert!(e.file().buffer.modified() && e.file().buffer.len() == whole.len() + 2);
    // Changed after all of it was read for the save.
    let disk = OnDisk::new(&whole[..100_000]);
    let buffer = disk.window();
    let mut left = 1;
    assert_eq!(buffer.write(&mut |_, _| { left -= 1; if left == 0 { disk.spoil(); } Ok(()) }, &mut |_, _| true).err().as_deref(), Some(Refused::Lost.text()));
    // Stopped, or no room on the disk: the text is as it was.
    let disk = OnDisk::new(&line.repeat(200_000));
    let buffer = disk.window();
    let mut told = Vec::new();
    assert_eq!(buffer.write(&mut |_, _| Ok(()), &mut |done, all| { told.push((done, all)); done < 2 << 20 }).err().as_deref(), Some("stopped"));
    assert_eq!(told, [(0, 4_000_000), (1 << 20, 4_000_000), (2 << 20, 4_000_000)]);
    assert_eq!(buffer.write(&mut |at, _| if at == 0 { Ok(()) } else { Err(String::from("the disk is full")) }, &mut |_, _| true).err().as_deref(), Some("the disk is full"));
    assert!(!buffer.lost());
    // One not read to its end is not opened.
    let disk = OnDisk::new(&whole);
    disk.spoil();
    assert_eq!(Buffer::window(Box::new(disk), &mut |_, _| true).err(), Some(Refused::Lost));
    // The other keys go on without a panic in a text that is not known any more.
    let disk = OnDisk::new(&whole);
    let mut e = Editor::new(disk.window(), "ram:a.log", false);
    disk.spoil();
    for key in [ctrl_code(KEY_END), code(KEY_UP), code(KEY_PAGE_UP), code(KEY_HOME), ctrl_code(KEY_LEFT), ctrl_code(KEY_RIGHT), shift(KEY_DOWN), ctrl('c'), ctrl('n'), ctrl('n'), ctrl('l'), both(KEY_DOWN), ctrl(']'), ctrl('k'), ctrl('d'), ctrl('v'), ctrl('u')] { e.key(key); draw(&mut e, 100, 25); }
    assert!(e.file().buffer.lost());
}

// --- bytes in hexadecimal (257-APP-0310) ----------------------------------------------------------------------------

fn in_hex(bytes: &[u8]) -> Editor {
    let mut e = Editor::new(Buffer::new(bytes.to_vec()), "ram:a.bin", false);
    if e.file().hex.is_none() { e.key(fmod(4, MOD_SHIFT)); }
    draw(&mut e, 80, 25);
    e
}
fn bytes(e: &Editor) -> Vec<u8> { e.file().buffer.text() }

#[test]
fn bytes_are_typed_as_digits_and_as_characters() {
    let mut e = in_hex(b"Hello, world");
    assert!(e.status().starts_with("HEX=0 SIDE=DIGITS BYTES=12 MODIFIED=0"), "{}", e.status());
    // Two digits a byte, over what is there.
    e.key(chr('4'));
    assert_eq!(bytes(&e), b"Hello, world"); // 0x48 begins with a 4 already
    assert!(e.status().starts_with("HEX=0 SIDE=DIGITS HALF=1"));
    typed(&mut e, "a4F");
    assert_eq!(bytes(&e), b"JOllo, world");
    assert!(e.status().starts_with("HEX=2 SIDE=DIGITS BYTES=12 MODIFIED=1"));
    // The keys of A to F on the Russian layout; what is no digit is told of.
    typed(&mut e, "4В4у");
    assert_eq!(bytes(&e), b"JOMNo, world");
    e.key(chr('x'));
    assert!(e.notice.as_ref().unwrap().contains("Tab"));
    // Among the characters any of them, a letter of two bytes over two.
    e.key(code(KEY_TAB));
    typed(&mut e, "xж!");
    assert_eq!(bytes(&e), "JOMNxж!orld".as_bytes());
    // All of it was one run of typing.
    e.key(ctrl('u'));
    assert_eq!(bytes(&e), "Hello, world".as_bytes());
    e.key(ctrl('y'));
    assert_eq!(bytes(&e), "JOMNxж!orld".as_bytes());
    // At the end the text grows; with Ins bytes go in between.
    e.key(ctrl_code(KEY_END));
    typed(&mut e, "s");
    e.key(code(KEY_TAB));
    typed(&mut e, "0a");
    assert_eq!(bytes(&e), "JOMNxж!orlds\n".as_bytes());
    e.key(ctrl_code(KEY_HOME));
    e.key(code(KEY_INSERT));
    typed(&mut e, "ff0");
    assert_eq!(&bytes(&e)[..4], &[0xFF, 0x00, b'J', b'O']);
    // The byte just begun goes; then the one before it.
    e.key(code(KEY_BACKSPACE));
    assert_eq!(&bytes(&e)[..3], &[0xFF, b'J', b'O']);
    e.key(code(KEY_BACKSPACE));
    e.key(code(KEY_DELETE));
    assert_eq!(&bytes(&e)[..2], b"OM");
    // Writing over, Backspace steps back and takes nothing.
    e.key(code(KEY_INSERT));
    e.key(code(KEY_RIGHT));
    let before = bytes(&e);
    typed(&mut e, "4");
    e.key(code(KEY_BACKSPACE));
    assert!(e.status().starts_with("HEX=1 SIDE=DIGITS BYTES"));
    e.key(code(KEY_BACKSPACE));
    assert!(e.status().starts_with("HEX=0 SIDE=DIGITS BYTES"));
    assert_eq!(bytes(&e).len(), before.len());
}

#[test]
fn bytes_are_copied_with_their_digits_or_as_they_are() {
    let all: Vec<u8> = (0..=255).collect();
    let mut e = in_hex(&all);
    assert!(e.notice.as_ref().unwrap().starts_with("Not a text"));
    for _ in 0..18 { e.key(shift(KEY_RIGHT)); }
    e.key(ctrl('c'));
    e.key(ctrl_code(KEY_END));
    e.key(ctrl('v'));
    assert_eq!(bytes(&e)[256..], all[..18]);
    // Written over what is there, as one step for undo.
    e.key(ctrl_code(KEY_HOME));
    e.key(code(KEY_DOWN));
    e.key(ctrl('v'));
    assert_eq!(bytes(&e)[16..34], all[..18]);
    assert_eq!(bytes(&e).len(), 274);
    e.key(ctrl('u'));
    assert_eq!(bytes(&e)[..256], all[..]);
    // The copy is a text with the digits, in rows as they are shown.
    e.paste_text(b"4D 5a\n9000");
    assert_eq!(bytes(&e)[16..20], [0x4D, 0x5A, 0x90, 0]);
    for wrong in [&b"4D 5"[..], b"hello", b"4 D5 A", b"??", b"\xFF"] {
        e.paste_text(wrong);
        assert!(e.notice.as_ref().unwrap().starts_with("Not bytes in hex"), "{:?}", e.notice);
        assert_eq!(bytes(&e).len(), 274);
    }
    // Among the characters it is what it is, invalid as a text or not.
    e.key(code(KEY_TAB));
    e.paste_text(b"4D");
    assert_eq!(&bytes(&e)[20..22], b"4D");
    // The system clipboard did not take such bytes: they are pasted here until it has something else.
    e.system = true;
    e.key(ctrl_code(KEY_HOME));
    e.key(shift(KEY_END));
    let Outcome::Copy(copied) = e.key(ctrl('c')) else { panic!() };
    assert_eq!(copied, all[..16]);
    e.copied_here("no".into(), Some(b"older".to_vec()));
    e.key(ctrl_code(KEY_END));
    assert_eq!(e.key(ctrl('v')), Outcome::Paste);
    e.paste_text(b"older");
    assert_eq!(bytes(&e)[274..], all[..16]);
    e.paste_text(b"newer");
    assert_eq!(&bytes(&e)[290..], b"newer");
    // Cut takes them out in either way of typing.
    e.key(ctrl_code(KEY_HOME));
    e.key(shift(KEY_DOWN));
    e.key(ctrl('x'));
    assert_eq!(bytes(&e).len(), 279);
}

#[test]
fn bytes_are_drawn_in_rows_as_wide_as_the_pane() {
    let all: Vec<u8> = (0..600u32).map(|n| (n * 7) as u8).collect();
    let mut e = in_hex(&all);
    for (cols, row, offset) in [(120, 16, 8), (76, 16, 8), (75, 16, 6), (74, 16, 6), (72, 16, 4), (71, 8, 8), (43, 8, 8), (39, 8, 4), (38, 4, 8), (27, 4, 8), (23, 4, 4), (22, 2, 8), (15, 2, 4), (11, 1, 4), (5, 1, 4)] {
        for at in [0usize, 1, 7, 8, 15, 16, 255, 599, 600] {
            e.file_mut().go(at);
            for letters in [false, true] {
                e.file_mut().hex.as_mut().unwrap().letters = letters;
                let (screen, _, cursor) = draw(&mut e, cols, 12);
                let (x, y) = cursor.unwrap();
                let top = e.file().hex.unwrap().top;
                assert_eq!((top % row, at / row), (0, top / row + y - 1), "{cols} {at}");
                if cols < 15 { continue; }
                for (line, start) in (top..=600).step_by(row).take(10).enumerate() {
                    let own = &all[start.min(600)..(start + row).min(600)];
                    let gap = if row == 16 { 1 } else { 0 };
                    let digits: String = own.iter().enumerate().map(|(i, b)| format!("{}{:02X} ", if i == 8 { " " } else { "" }, b)).collect();
                    let letters: String = own.iter().map(|&b| if (0x20..0x7F).contains(&b) { b as char } else { '·' }).collect();
                    let shown = format!("{:0offset$X}: {:<width$}{}", start, digits, letters, width = 3 * row + 1 + gap);
                    let wanted = if own.is_empty() && at < 600 { "" } else { shown.trim_end() };
                    assert_eq!(screen[line + 1].trim_end(), wanted, "{cols} {at}");
                }
                // A press where the cursor is comes back to it.
                e.file_mut().go(0);
                e.file_mut().press(x, y - 1, false);
                assert_eq!((e.file().cursor, e.file().hex.unwrap().letters), (at, letters), "{cols} {at}");
            }
        }
    }
}

#[test]
fn keys_among_bytes_do_what_they_do_in_a_plain_list() {
    let mut random = dice(310);
    for round in 0..400 {
        let start: Vec<u8> = (0..random(70)).map(|_| if random(3) == 0 { 0 } else { random(256) as u8 }).collect();
        let mut e = in_hex(&start);
        let (mut text, mut at, mut anchor, mut half, mut letters, mut insert, mut copy) = (start.clone(), 0usize, None::<usize>, false, false, false, Vec::<u8>::new());
        for _ in 0..60 {
            let select = random(3) == 0;
            let with = |c: u16| if select { shift(c) } else { code(c) };
            let range = anchor.filter(|&a| a != at).map(|a: usize| (a.min(at), a.max(at)));
            // Puts bytes at the cursor, or over the selection's start, or in its place.
            let here = at;
            let put = |text: &mut Vec<u8>, new: &[u8], insert: bool| {
                let (from, to) = range.unwrap_or((here, here));
                let to = if insert { to } else { (from + new.len()).min(text.len()) };
                text.splice(from..to, new.iter().copied());
                from
            };
            let (len, mut gone) = (text.len(), None);
            match random(17) {
                0 => { e.key(with(KEY_LEFT)); let to = if select { at.saturating_sub(1) } else if let Some((from, _)) = range { from } else if half { at } else { at.saturating_sub(1) }; gone = Some(to); }
                1 => { e.key(with(KEY_RIGHT)); let to = range.filter(|_| !select).map_or(at + 1, |(_, to)| to); gone = Some(to); }
                2 => { e.key(with(KEY_UP)); let to = if at < 16 { at } else { at - 16 }; gone = Some(to); }
                3 => { e.key(with(KEY_DOWN)); let to = if at + 16 <= len { at + 16 } else if at / 16 < len / 16 { len } else { at }; gone = Some(to); }
                4 => { e.key(with(KEY_HOME)); let to = at - at % 16; gone = Some(to); }
                5 => { e.key(with(KEY_END)); let to = at - at % 16 + if select { 16 } else { 15 }; gone = Some(to); }
                6 => { e.key(Key(event(KEY_LEFT, 0, MOD_CTRL | if select { MOD_SHIFT } else { 0 }))); let to = (0..at).rev().find(|to| to % 8 == 0).unwrap_or(0); gone = Some(to); }
                7 => { e.key(Key(event(KEY_RIGHT, 0, MOD_CTRL | if select { MOD_SHIFT } else { 0 }))); let to = (at + 1..).find(|to| to % 8 == 0).unwrap(); gone = Some(to); }
                8 => { e.key(code(KEY_TAB)); letters = !letters; half = false; }
                9 => { e.key(code(KEY_INSERT)); insert = !insert; }
                10 => { e.key(ctrl('c')); if let Some((from, to)) = range { copy = if letters { text[from..to].to_vec() } else { text[from..to].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().chunks(16).map(|row| row.join(" ")).collect::<Vec<_>>().join("\n").into_bytes() }; } }
                11 => {
                    e.key(ctrl('v'));
                    let new = if letters { Some(copy.clone()) } else { String::from_utf8(copy.clone()).ok().and_then(|text| regex::hexadecimal(&text).ok()).and_then(|bytes| bytes.into_iter().collect()) };
                    if let Some(new) = new.filter(|new| !new.is_empty()) { at = put(&mut text, &new, insert) + new.len(); (anchor, half) = (None, false); }
                }
                12 => {
                    e.key(code(KEY_BACKSPACE));
                    if let Some((from, to)) = range { text.drain(from..to); at = from; } else if insert && half { text.remove(at); } else if insert && at > 0 { at -= 1; text.remove(at); } else if !insert && !half { at = at.saturating_sub(1); }
                    (anchor, half) = (None, false);
                }
                13 => { e.key(code(KEY_DELETE)); if let Some((from, to)) = range { text.drain(from..to); at = from; } else if at < len { text.remove(at); } (anchor, half) = (None, false); }
                _ if letters => { let c = ['a', 'ж', '7', '€'][random(4)]; e.key(chr(c)); let new = c.to_string().into_bytes(); at = put(&mut text, &new, insert) + new.len(); (anchor, half) = (None, false); }
                _ => {
                    let digit = random(16) as u8;
                    e.key(chr(char::from_digit(digit as u32, 16).unwrap()));
                    if half { text[at] = text[at] & 0xF0 | digit; at += 1; half = false; } else {
                        let from = range.map_or(at, |(from, _)| from);
                        let low = if insert { 0 } else { text.get(from).map_or(0, |b| b & 15) };
                        at = put(&mut text, &[digit << 4 | low], insert);
                        half = true;
                    }
                    anchor = None;
                }
            }
            if let Some(to) = gone { if select { anchor.get_or_insert(at); } else { anchor = None; } at = to.min(len); half = false; }
            assert_eq!(bytes(&e), text, "round {round}");
            let file = e.file();
            assert_eq!((file.cursor, file.selection(), file.half()), (at, anchor.filter(|&a| a != at).map(|a| (a.min(at), a.max(at))), half), "round {round}: {}", e.status());
            check_lines(&file.buffer);
        }
        // Taken back to the first text and made again.
        while e.file().buffer.undoable(false) { e.key(ctrl('u')); }
        assert_eq!(bytes(&e), start, "round {round}");
        while e.file().buffer.undoable(true) { e.key(ctrl('y')); }
        assert_eq!(bytes(&e), text, "round {round}");
    }
}

#[test]
fn a_text_and_its_bytes_are_one_file() {
    // A file with a zero in it is shown as bytes at once; the text shows whole characters.
    let mut e = Editor::new(b"MZ\0\x01".to_vec(), "ram:a.exe", false);
    assert!(e.status().starts_with("HEX=0 ") && e.notice.as_ref().unwrap().contains("Shift+F4"));
    e.key(fmod(4, MOD_SHIFT));
    assert!(e.status().starts_with("LINE=1 COL=1 BYTES=4 LINES=1 "));
    let mut e = Editor::new("жук\r\nдом".as_bytes().to_vec(), "ram:a.txt", false);
    assert!(e.status().starts_with("LINE=1"));
    draw(&mut e, 80, 25);
    for at in 0..=14 {
        e.key(fmod(4, MOD_SHIFT));
        draw(&mut e, 80, 25);
        e.key(ctrl_code(KEY_HOME));
        for _ in 0..at { e.key(code(KEY_RIGHT)); }
        assert_eq!(e.file().cursor, at);
        e.key(fmod(4, MOD_SHIFT));
        let whole = [0, 0, 2, 2, 4, 4, 6, 6, 8, 8, 10, 10, 12, 12, 14][at];
        assert_eq!((e.file().cursor, e.file().selection()), (whole, None));
    }
    // A selection takes whole characters in.
    e.key(fmod(4, MOD_SHIFT));
    draw(&mut e, 80, 25);
    e.file_mut().select(3, 7);
    e.key(fmod(4, MOD_SHIFT));
    assert_eq!((e.file().selection(), e.file().cursor), (Some((2, 8)), 8));
    // One change among the bytes, one in the text, and undo goes through both.
    e.key(fmod(4, MOD_SHIFT));
    e.file_mut().go(1);
    typed(&mut e, "b0");
    assert_eq!(text(&e), "аук\r\nдом"); // D0 B6 is ж, D0 B0 is а
    e.key(fmod(4, MOD_SHIFT));
    assert_eq!(e.file().cursor, 2);
    typed(&mut e, "т");
    e.key(ctrl('u'));
    e.key(ctrl('u'));
    assert_eq!((text(&e), e.file().cursor), ("жук\r\nдом".into(), 0));
    // What is the text's is not done among the bytes.
    e.key(fmod(4, MOD_SHIFT));
    for key in [ctrl('d'), ctrl('k'), ctrl('n'), ctrl('l'), ctrl('/'), ctrl(']'), ctrl_code(KEY_UP), Key(event(KEY_DOWN, 0, MOD_CTRL | MOD_SHIFT))] {
        e.notice = None;
        e.key(key);
        assert!(e.notice.as_ref().unwrap().starts_with("This is done in the text"));
        assert!(!e.file().buffer.modified() && !e.file().several());
    }
    // Read-only: no digit is taken.
    let mut e = Editor::new(b"\0\0".to_vec(), "a.bin", true);
    for key in [chr('1'), code(KEY_DELETE), ctrl('v')] { e.key(key); assert!(e.notice.is_some() && !e.file().buffer.modified()); }
}

#[test]
fn bytes_and_the_text_are_shown_beside_each_other() {
    let mut e = Editor::new("one\ntwo\nthree\n".as_bytes().to_vec(), "ram:a.txt", false);
    draw(&mut e, 100, 25);
    e.key(f(5));
    e.key(f(6));
    e.key(fmod(4, MOD_SHIFT));
    let (screen, ..) = draw(&mut e, 100, 25);
    assert!(screen[2].starts_with("one ") && screen[2].contains("00000000: 6F 6E 65 0A 74 77 6F 0A  one·two·"), "{}", screen[2]);
    assert!(screen[0].contains("0x0: 111  of 14 bytes  OVR  HEX"), "{}", screen[0]);
    // What is typed in the one pane is in the other, whose place stays.
    typed(&mut e, "4f");
    e.key(f(6));
    let (screen, ..) = draw(&mut e, 100, 25);
    assert!(screen[2].starts_with("One ") && screen[2].contains("00000000: 4F 6E"), "{}", screen[2]);
    assert!(e.status().starts_with("LINE=1 COL=1 "));
    e.key(code(KEY_DOWN));
    typed(&mut e, "и ");
    e.key(f(6));
    let (screen, ..) = draw(&mut e, 100, 25);
    assert!(screen[3].starts_with("и two") && screen[2].contains("00000000: 4F 6E 65 0A D0 B8 20 74") && e.status().starts_with("HEX=1 SIDE=DIGITS BYTES=17"), "{:?} {}", &screen[2..4], e.status());
    // The rows in sight stay as well.
    let mut e = in_hex(&[7; 3000]);
    e.key(f(5));
    e.key(ctrl_code(KEY_END));
    draw(&mut e, 100, 25);
    let top = e.file().hex.unwrap().top;
    assert!(top > 2700);
    e.key(f(6));
    assert_eq!(e.file().hex.unwrap().top, 0);
    draw(&mut e, 100, 25);
    e.key(f(6));
    assert_eq!((e.file().hex.unwrap().top, e.file().cursor), (top, 3000));
}

#[test]
fn bytes_are_looked_for_and_gone_to() {
    let mut data: Vec<u8> = (0..5000u32).map(|n| (n % 251) as u8).collect();
    data[3000..3004].copy_from_slice(&[0xFF, 0xD8, 0xFF, 0xE0]);
    data[4000..4004].copy_from_slice(&[0xFF, 0xD8, 0x0A, 0xE1]);
    let mut e = in_hex(&data);
    let find = |e: &mut Editor, text: &str| { e.key(f(7)); e.key(ctrl('y')); typed(e, text); e.key(enter()); };
    // Among the digits bytes are asked for.
    find(&mut e, "ffd8 ?? E?");
    assert!(e.status().contains("DIALOG=FIND"));
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen_has(&screen, "Bytes in hex:") && screen_has(&screen, "[x] Bytes in hex, not a text") && screen_has(&screen, "bytes are two digits each") && !screen_has(&screen, "Whole words"));
    e.key(code(KEY_ESC));
    find(&mut e, "ffd8 ??");
    assert_eq!(e.file().selection(), Some((3000, 3003)));
    e.key(fmod(7, MOD_SHIFT));
    assert_eq!(e.file().selection(), Some((4000, 4003))); // a line's end is a byte like others
    e.key(fmod(7, MOD_SHIFT));
    assert_eq!(e.file().selection(), Some((3000, 3003)));
    e.key(fmod(7, MOD_ALT));
    assert_eq!(e.file().selection(), Some((4000, 4003)));
    // All of them replaced, one step for undo.
    e.key(fmod(7, MOD_CTRL));
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen_has(&screen, "Replace with the bytes:"));
    e.key(enter());
    typed(&mut e, "0?");
    e.key(enter());
    assert!(e.status().contains("DIALOG=REPLACE"));
    e.key(ctrl('y'));
    typed(&mut e, "00 01 02 03");
    e.key(enter());
    assert!(e.notice.as_ref().unwrap().starts_with("Replaced 2"), "{:?}", e.notice);
    assert_eq!((bytes(&e).len(), &bytes(&e)[3000..3005]), (5002, &[0, 1, 2, 3, 0xE0][..]));
    e.key(ctrl('u'));
    assert_eq!(bytes(&e), data);
    // Among the characters a text is asked for, and the last search of each kind is offered again.
    e.key(code(KEY_TAB));
    e.key(ctrl_code(KEY_HOME));
    find(&mut e, "xyz");
    assert_eq!(e.file().selection(), Some((88, 91)));
    e.key(f(7));
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen_has(&screen, "xyz") && screen_has(&screen, "[ ] Bytes in hex, not a text") && screen_has(&screen, "Whole words"));
    e.key(code(KEY_ESC));
    e.key(code(KEY_TAB));
    e.key(f(7));
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen_has(&screen, "ffd8 ??") && screen_has(&screen, "[x] Bytes in hex"));
    e.key(code(KEY_ESC));
    // An offset, one from here, a part of the file; what is none is said.
    let go = |e: &mut Editor, text: &str| { e.key(fmod(8, MOD_ALT)); typed(e, text); e.key(enter()); e.file().cursor };
    assert_eq!([go(&mut e, "1F"), go(&mut e, "0x100"), go(&mut e, "+10"), go(&mut e, "-0x20"), go(&mut e, "50%"), go(&mut e, "ffffff"), go(&mut e, "-ffffff")], [0x1F, 0x100, 0x110, 0xF0, 2500, 5000, 0]);
    for wrong in ["", "x", "0x", "+", "+-1", "101%", "%", "12 3"] { assert_eq!(go(&mut e, wrong), 0); assert!(e.notice.as_ref().unwrap().starts_with("An offset in hex"), "{wrong}"); }
    // Bytes found while the text is shown: the characters they are in.
    let mut e = in_hex("жук".as_bytes());
    find(&mut e, "b6 d1");
    assert_eq!(e.file().selection(), Some((1, 3)));
    e.key(fmod(4, MOD_SHIFT));
    e.key(code(KEY_HOME));
    e.key(fmod(7, MOD_SHIFT));
    assert_eq!(e.file().selection(), Some((0, 4)));
}

#[test]
fn the_mouse_among_bytes() {
    let mut e = in_hex(&(0..200).collect::<Vec<u8>>());
    // On the second digit of byte 18, then among the characters, then a drag over a row and a half.
    e.pointer(10 + 2 * 3 + 1, 2, POINTER_LEFT, 0);
    e.pointer(10 + 2 * 3 + 1, 2, 0, 0);
    assert!(e.status().starts_with("HEX=12 SIDE=DIGITS HALF=1"), "{}", e.status());
    e.key(chr('f'));
    assert_eq!(bytes(&e)[18], 0x1F);
    e.pointer(60 + 5, 1, POINTER_LEFT, 0);
    assert!(e.status().starts_with("HEX=5 SIDE=CHARS "), "{}", e.status());
    e.pointer(60 + 13, 2, POINTER_LEFT, 0);
    e.pointer(60 + 13, 2, 0, 0);
    assert_eq!(e.file().selection(), Some((5, 29)));
    let (_, cells, _) = draw(&mut e, 80, 25);
    let style = |x: usize, y: usize| cells[y * 80 + x].style;
    assert!(style(60 + 5, 1) == CLASSIC.selected && style(10 + 5 * 3, 1) == CLASSIC.selected && style(60 + 4, 1) != CLASSIC.selected && style(60 + 12, 2) == CLASSIC.selected && style(60 + 13, 2) != CLASSIC.selected);
    e.pointer(20, 5, 0, 1);
    assert_eq!(e.file().cursor, 29 + 3 * 16);
}

#[test]
fn a_large_file_by_its_bytes() {
    let mut data = vec![0u8; 9 << 20];
    data[5 << 20] = 0xAB;
    let disk = OnDisk::new(&data);
    let mut e = Editor::new(disk.window(), "ram:big.bin", false);
    draw(&mut e, 80, 25);
    assert!(e.status().contains("SIDE=DIGITS") && e.status().contains("BY=WINDOW"));
    let began = std::time::Instant::now();
    e.key(f(7));
    typed(&mut e, "AB");
    e.key(enter());
    assert_eq!(e.file().selection(), Some((5 << 20, (5 << 20) + 1)));
    typed(&mut e, "cd");
    e.key(ctrl_code(KEY_END));
    typed(&mut e, "ef");
    draw(&mut e, 80, 25);
    println!("round: found and changed in {:?}", began.elapsed());
    data[5 << 20] = 0xCD;
    data.push(0xEF);
    assert!(bytes(&e) == data);
}

#[test]
fn a_file_is_let_go_before_it_is_replaced() {
    // Whether the file is held; it is again once something is read.
    struct Held(Vec<u8>, std::rc::Rc<std::cell::Cell<bool>>);
    impl origin::Origin for Held {
        fn size(&self) -> u64 { self.0.len() as u64 }
        fn read(&mut self, offset: u64, out: &mut [u8]) -> usize { self.1.set(true); out.copy_from_slice(&self.0[offset as usize..][..out.len()]); out.len() }
        fn rest(&mut self) { self.1.set(false); }
    }
    let (bytes, held) = (b"line\n".repeat(200_000), std::rc::Rc::new(std::cell::Cell::new(false)));
    let mut buffer = Buffer::window(Box::new(Held(bytes.clone(), held.clone())), &mut |_, _| true).unwrap();
    assert!(held.get());
    let mut out = Vec::new();
    buffer.write(&mut |_, part| { out.extend_from_slice(part); Ok(()) }, &mut |_, _| true).unwrap();
    assert!(out == bytes && !held.get());
    let mut again = [0; 10];
    assert_eq!((buffer.read(500_000, &mut again), &again, held.get()), (10, b"line\nline\n", true));
    buffer.lose();
    assert!(!held.get());
}

// --- what was typed and not saved comes back (257-APP-0311) ---------------------------------------------------------

/// The program's own directory in memory. After `power` more steps (a byte written, a file made, flushed or removed) nothing
/// reaches it any more; a write fails once it holds `room` bytes.
#[derive(Clone, Default)]
struct Kept { places: Vec<u8>, settings: Vec<u8>, files: std::collections::BTreeMap<String, Vec<u8>>, open: Option<String>, stamps: std::collections::BTreeMap<String, (u32, u32)>, room: Option<usize>, power: Option<usize>, steps: usize, time: u32, fresh: bool }
impl Kept {
    fn step(&mut self) -> bool { self.steps += 1; if let Some(power) = &mut self.power { if *power == 0 { return false; } *power -= 1; } true }
}
impl kept::Own for Kept {
    fn names(&mut self) -> Vec<(String, bool)> { self.files.keys().map(|name| (name.clone(), !self.fresh)).collect() }
    fn read(&mut self, name: &str, at: usize, out: &mut [u8]) -> usize {
        let Some(bytes) = (match name { places::NAME => Some(&self.places), settings::NAME => Some(&self.settings), _ => self.files.get(name) }) else { return 0 };
        let n = out.len().min(bytes.len().saturating_sub(at));
        out[..n].copy_from_slice(&bytes[at.min(bytes.len())..][..n]);
        n
    }
    fn create(&mut self, name: &str) -> Result<(), String> {
        assert!(self.open.is_none() && !self.files.contains_key(name));
        if self.step() { self.files.insert(String::from(name), Vec::new()); }
        self.open = Some(String::from(name));
        Ok(())
    }
    fn write(&mut self, at: usize, part: &[u8]) -> Result<(), String> {
        let name = self.open.clone().unwrap();
        if self.room.is_some_and(|room| self.files.values().map(Vec::len).sum::<usize>() + part.len() > room) { return Err(String::from("the disk is full")); }
        for (i, &byte) in part.iter().enumerate() {
            if !self.step() { continue; }
            let file = self.files.get_mut(&name).unwrap();
            assert_eq!(file.len(), at + i);
            file.push(byte);
        }
        Ok(())
    }
    fn finish(&mut self) -> Result<(), String> { self.step(); self.open = None; Ok(()) }
    fn remove(&mut self, name: &str) { assert_ne!(self.open.as_deref(), Some(name)); if self.step() { self.files.remove(name); } }
    fn put(&mut self, name: &str, text: &[u8]) -> Result<(), String> {
        if self.room == Some(0) { return Err(String::from("the disk is full")); }
        *(if name == places::NAME { &mut self.places } else { assert_eq!(name, settings::NAME); &mut self.settings }) = text.to_vec();
        Ok(())
    }
    fn stamp(&mut self, path: &str) -> Option<watch::Stamp> { Some(self.stamps.get(path).copied()) }
    fn now(&mut self) -> u32 { self.time += 1; self.time }
}
/// All that is to be done at this moment.
fn kept_now(e: &mut Editor, now: usize, own: &mut Kept) -> kept::Kept {
    let mut all = kept::Kept::default();
    loop {
        let one = e.keep(now, own);
        all = kept::Kept { again: one.again, shown: all.shown | one.shown, told: [all.told, one.told].concat() };
        if all.again != Some(0) { return all; }
    }
}
fn run(bytes: &[u8], path: &str, writer: u64) -> Editor { let mut e = Editor::new(bytes.to_vec(), path, false); e.keeps_as(writer); e }
fn dialog_of(e: &Editor) -> String { let status = e.status(); status[status.find("DIALOG=").unwrap() + 7..].split(' ').next().unwrap().to_string() }

#[test]
fn an_unsaved_text_comes_back() {
    let mut own = Kept::default();
    own.stamps.insert(String::from("data/a.txt"), (6, 77));
    let mut e = run(b"first\n", "data/a.txt", 1);
    assert_eq!(kept_now(&mut e, 0, &mut own), kept::Kept::default());
    // Two seconds after the last key, not before.
    typed(&mut e, "ab");
    assert_eq!(kept_now(&mut e, 1000, &mut own).again, Some(2000));
    typed(&mut e, "c");
    assert_eq!(kept_now(&mut e, 2900, &mut own).again, Some(2000));
    assert_eq!(kept_now(&mut e, 4899, &mut own).again, Some(1));
    assert!(own.files.is_empty());
    let kept = kept_now(&mut e, 4900, &mut own);
    assert_eq!((kept.again, kept.shown, kept.told.len()), (None, false, 1));
    assert_eq!(kept.told[0], "KEPT 9 BYTES OF data/a.txt IN 1-0.kept");
    // Nothing is written again while nothing changes; the next record takes the place of this one.
    let steps = own.steps;
    assert_eq!(kept_now(&mut e, 60_000, &mut own), kept::Kept::default());
    assert_eq!(own.steps, steps);
    typed(&mut e, "d");
    kept_now(&mut e, 70_000, &mut own);
    kept_now(&mut e, 72_000, &mut own);
    assert_eq!(own.files.keys().collect::<Vec<_>>(), ["1-1.kept"]);
    // The program is gone; the next one offers it before anything is typed.
    let mut e = run(b"first\n", "data/a.txt", 2);
    assert!(e.asks_kept());
    assert!(kept_now(&mut e, 0, &mut own).shown);
    assert_eq!(dialog_of(&e), "KEPT");
    let rows = draw(&mut e, 80, 25).0;
    assert!(screen_has(&rows, "data/a.txt: 10 bytes, 1980-00-00 00:00") && screen_has(&rows, "It was not saved.") && screen_has(&rows, "[ Restore ] [ Later ] [ Throw away ]"), "{rows:#?}");
    assert_eq!(e.key(enter()), Outcome::Redraw);
    let kept = kept_now(&mut e, 0, &mut own);
    assert_eq!(kept.told, ["RESTORED FROM 1-1.kept"]);
    assert_eq!((text(&e).as_str(), e.file().cursor, e.file().buffer.modified()), ("abcdfirst\n", 4, true));
    assert!(screen_has(&draw(&mut e, 80, 25).0, "The text that was not saved is back"));
    // It stays kept, under its name, until another text is.
    assert_eq!(kept_now(&mut e, 60_000, &mut own), kept::Kept::default());
    assert_eq!(own.files.len(), 1);
    // Undone the file is as it was, and nothing is kept; made again it is.
    e.key(ctrl('u'));
    assert_eq!((text(&e).as_str(), e.file().buffer.modified()), ("first\n", false));
    assert_eq!(kept_now(&mut e, 60_000, &mut own).told, ["NO LONGER KEPT: 1-1.kept"]);
    assert!(own.files.is_empty());
    e.key(ctrl('y'));
    kept_now(&mut e, 61_000, &mut own);
    kept_now(&mut e, 63_000, &mut own);
    assert_eq!(own.files.len(), 1);
    // Saved, it is no longer needed.
    e.saved("data/a.txt", Ok(10));
    kept_now(&mut e, 63_000, &mut own);
    assert!(own.files.is_empty());
}

#[test]
fn texts_are_kept_while_they_are_typed() {
    // A megabyte: written in parts, between which keys are answered.
    let first = "line of the text\n".repeat(60_000);
    let (mut own, mut e) = (Kept::default(), run(first.as_bytes(), "data/a.txt", 1));
    kept_now(&mut e, 0, &mut own);
    let (mut now, mut begun, mut wanted, mut kept) = (0, None, String::new(), 0);
    // A key every 100 ms for a minute, without a rest.
    for n in 0..600 {
        typed(&mut e, if n % 7 == 0 { "\n" } else { "x" });
        if n % 50 == 0 { e.key(ctrl('u')); e.key(ctrl_code(KEY_END)); }
        now += 100;
        let one = e.keep(now, &mut own);
        if one.again == Some(0) && begun.is_none() { (begun, wanted) = (Some(now), text(&e)); }
        if !one.told.is_empty() {
            kept += 1;
            assert_eq!(own.files.len(), 1);
            // What it has is the text as it was when it was begun.
            let mut other = run(first.as_bytes(), "data/a.txt", 2);
            kept_now(&mut other, 0, &mut own.clone());
            assert_eq!(dialog_of(&other), "KEPT");
            other.key(enter());
            kept_now(&mut other, 0, &mut own.clone());
            assert!(text(&other) == wanted);
            begun = None;
        }
    }
    // After 15 s at first, then not before 20 times as long as the last one took (1.6 s with a part at a key).
    assert_eq!(kept, 2);
    // Its history given up in between: begun anew.
    kept_now(&mut e, now + 60_000, &mut own);
    typed(&mut e, "last");
    e.keep(now + 120_000, &mut own);
    assert_eq!(e.keep(now + 122_000, &mut own).again, Some(0));
    e.keep(now + 122_000, &mut own);
    assert!(e.file_mut().buffer.forget());
    e.key(ctrl_code(KEY_END));
    let told = kept_now(&mut e, now + 122_000, &mut own).told;
    assert_eq!((told.len(), own.files.len(), own.open.is_none()), (1, 1, true));
    let wanted = text(&e);
    let mut other = run(b"", "data/a.txt", 2);
    kept_now(&mut other, 0, &mut own);
    other.key(enter());
    kept_now(&mut other, 0, &mut own);
    assert!(text(&other) == wanted);
}

#[test]
fn a_record_cut_off_leaves_the_one_before() {
    // The power goes at every step of the second record: one of the two texts is offered each time.
    let first = |own: &mut Kept| {
        let mut e = run(b"first\n", "data/a.txt", 1);
        kept_now(&mut e, 0, own);
        typed(&mut e, "one ");
        kept_now(&mut e, 0, own);
        kept_now(&mut e, 2000, own);
        e
    };
    let mut own = Kept::default();
    let mut e = first(&mut own);
    let before = own.steps;
    typed(&mut e, "two ");
    kept_now(&mut e, 10_000, &mut own);
    kept_now(&mut e, 12_000, &mut own);
    let steps = own.steps - before;
    assert!(steps > 100);
    let mut seen = [0; 2];
    for power in 0..=steps {
        let mut own = Kept::default();
        let mut e = first(&mut own);
        own.power = Some(power);
        typed(&mut e, "two ");
        kept_now(&mut e, 10_000, &mut own);
        kept_now(&mut e, 12_000, &mut own);
        (own.power, own.open) = (None, None);
        // One that another editor may be writing is let alone.
        own.fresh = true;
        let (mut other, count) = (run(b"first\n", "data/a.txt", 2), own.files.len());
        kept_now(&mut other, 0, &mut own);
        assert!(own.files.len() == count || power + 2 >= steps, "{power}");
        own.fresh = false;
        let mut other = run(b"first\n", "data/a.txt", 2);
        kept_now(&mut other, 0, &mut own);
        assert_eq!((dialog_of(&other).as_str(), own.files.len()), ("KEPT", 1), "{power}");
        other.key(enter());
        kept_now(&mut other, 0, &mut own);
        seen[match text(&other).as_str() { "one first\n" => 0, "one two first\n" => 1, other => panic!("{power}: {other}") }] += 1;
    }
    assert!(seen[0] > 100 && seen[1] >= 1, "{seen:?}");
    // Any byte of it changed: not a record any more.
    let mut own = Kept::default();
    first(&mut own);
    let (name, bytes) = own.files.iter().next().map(|(name, bytes)| (name.clone(), bytes.clone())).unwrap();
    for at in 0..bytes.len() {
        let mut own = own.clone();
        own.files.get_mut(&name).unwrap()[at] ^= 1;
        let mut other = run(b"first\n", "data/a.txt", 2);
        kept_now(&mut other, 0, &mut own);
        assert_eq!(dialog_of(&other), "NONE", "{at}");
    }
}

#[test]
fn a_large_file_is_kept_as_what_was_changed() {
    let whole = b"one line of the log\n".repeat(100_000);
    let disk = OnDisk::new(&whole);
    let mut own = Kept::default();
    own.stamps.insert(String::from("ram:a.log"), (whole.len() as u32, 5));
    let mut e = Editor::new(disk.window(), "ram:a.log", false);
    e.keeps_as(1);
    kept_now(&mut e, 0, &mut own);
    typed(&mut e, "begin ");
    e.key(ctrl_code(KEY_END));
    typed(&mut e, "end");
    e.file_mut().go(1_000_000);
    e.key(ctrl('k'));
    kept_now(&mut e, 0, &mut own);
    kept_now(&mut e, 2000, &mut own);
    let wanted = e.file().buffer.text();
    assert!(own.files["1-0.kept"].len() < 200, "{}", own.files["1-0.kept"].len());
    let mut other = Editor::new(disk.window(), "ram:a.log", false);
    kept_now(&mut other, 0, &mut own);
    other.key(enter());
    kept_now(&mut other, 0, &mut own);
    assert!(other.file().buffer.text() == wanted && other.file().buffer.windowed());
    other.key(ctrl('u'));
    assert!(other.file().buffer.text() == whole);
    // The file is another one: what is kept is not enough, and that is said.
    let mut own = own;
    own.files.clear();
    typed(&mut e, "more");
    kept_now(&mut e, 10_000, &mut own);
    kept_now(&mut e, 12_000, &mut own);
    own.stamps.insert(String::from("ram:a.log"), (whole.len() as u32, 6));
    let mut other = Editor::new(disk.window(), "ram:a.log", false);
    kept_now(&mut other, 0, &mut own);
    let rows = draw(&mut other, 80, 25).0;
    assert!(screen_has(&rows, "it cannot be put together") && screen_has(&rows, "[ Later ] [ Throw away ]") && !screen_has(&rows, "Restore"), "{rows:#?}");
    // Left there, then thrown away.
    other.key(enter());
    assert!(kept_now(&mut other, 0, &mut own).told[0].starts_with("LEFT"));
    assert_eq!(own.files.len(), 1);
    let mut other = Editor::new(disk.window(), "ram:a.log", false);
    kept_now(&mut other, 0, &mut own);
    other.key(code(KEY_RIGHT));
    other.key(enter());
    assert!(kept_now(&mut other, 0, &mut own).told[0].starts_with("THROWN AWAY"));
    assert!(own.files.is_empty() && other.file().buffer.text() == whole);
}

#[test]
fn nothing_is_kept_of_what_was_given_up() {
    // Closed or left with "Don't save", saved and left at once, or the record not yet whole: no trace stays.
    for way in 0..5 {
        let mut own = Kept::default();
        let mut e = run(&b"text\n".repeat(40_000), "data/a.txt", 1);
        kept_now(&mut e, 0, &mut own);
        e.open(b"other\n".to_vec(), "data/b.txt", false);
        typed(&mut e, "b");
        e.key(fmod(6, 0));
        kept_now(&mut e, 0, &mut own);
        if way > 2 { e.keep(2000, &mut own); assert!(own.open.is_some()); } else { kept_now(&mut e, 2000, &mut own); assert_eq!(own.files.len(), 1); }
        e.key(f(6));
        match way {
            0 | 4 => { e.key(f(8)); e.key(code(KEY_RIGHT)); e.key(enter()); kept_now(&mut e, 2000, &mut own); assert!(own.files.is_empty() && own.open.is_none()); assert_eq!(e.files().len(), 1); }
            1 | 3 => { e.key(f(10)); e.key(code(KEY_RIGHT)); assert_eq!(e.key(enter()), Outcome::Quit); }
            _ => { e.key(f(10)); assert_eq!(e.key(enter()), Outcome::Save(String::from("data/b.txt"))); assert_eq!(e.saved("data/b.txt", Ok(7)), Outcome::Quit); }
        }
        e.leave(&mut own);
        assert!(own.files.is_empty() && own.open.is_none(), "{way}");
    }
}

#[test]
fn a_new_text_and_the_list_of_all() {
    let mut own = Kept::default();
    // A text without a name, and two files, each left by a run of its own.
    for (n, path, words) in [(1, "", "a new text"), (2, "data/a.txt", "of a"), (3, "data/b.txt", "of b")] {
        let mut e = run(b"", path, n);
        kept_now(&mut e, 0, &mut own);
        assert_eq!(dialog_of(&e), "NONE");
        typed(&mut e, words);
        kept_now(&mut e, 0, &mut own);
        kept_now(&mut e, 2000, &mut own);
    }
    assert_eq!(own.files.len(), 3);
    // Without a file the new text is offered; left there, the others are told of next time it is not there.
    let mut e = run(b"", "", 4);
    kept_now(&mut e, 0, &mut own);
    let rows = draw(&mut e, 80, 25).0;
    assert!(screen_has(&rows, "A new text: 10 bytes"), "{rows:#?}");
    e.key(code(KEY_ESC));
    kept_now(&mut e, 0, &mut own);
    assert_eq!((dialog_of(&e).as_str(), own.files.len()), ("NONE", 3));
    // The list: the newest first; one of a file that is not open is opened, and offered there.
    let list = |e: &mut Editor, own: &mut Kept| { chosen(e, "Texts not saved"); kept_now(e, 0, own); };
    list(&mut e, &mut own);
    assert_eq!(dialog_of(&e), "NOTSAVED");
    let rows = draw(&mut e, 80, 25).0;
    let at = |text: &str| rows.iter().position(|row| row.contains(text)).unwrap_or_else(|| panic!("{text}: {rows:#?}"));
    assert!(at("data/b.txt") < at("data/a.txt") && at("data/a.txt") < at("  (new)"));
    e.key(code(KEY_DOWN));
    assert_eq!(e.key(enter()), Outcome::Open(String::from("data/a.txt")));
    e.open(Vec::new(), "data/a.txt", false);
    assert!(e.asks_kept());
    kept_now(&mut e, 0, &mut own);
    assert_eq!(dialog_of(&e), "KEPT");
    e.key(enter());
    kept_now(&mut e, 0, &mut own);
    assert_eq!(text(&e), "of a");
    // Of the new text: in a text of its own, as the one shown is taken.
    list(&mut e, &mut own);
    e.key(code(KEY_DOWN));
    e.key(enter());
    assert_eq!((dialog_of(&e).as_str(), e.files().len()), ("KEPT", 2));
    e.key(enter());
    kept_now(&mut e, 0, &mut own);
    assert_eq!((text(&e).as_str(), e.file().path.as_str()), ("a new text", ""));
    // One left: a run without a file says so.
    let mut other = run(b"", "", 5);
    let mut rest = own.clone();
    rest.files.retain(|name, _| name.starts_with("3-"));
    assert!(kept_now(&mut other, 0, &mut rest).shown);
    assert!(screen_has(&draw(&mut other, 80, 25).0, "A text was not saved last time: Menu, File, Texts not saved"));
    // None at all.
    list(&mut other, &mut Kept::default());
    assert!(screen_has(&draw(&mut other, 80, 25).0, "There is no text that was not saved"));
    // The mouse: a row of the list, then a button.
    list(&mut other, &mut rest);
    let rows = draw(&mut other, 80, 25).0;
    let y = rows.iter().position(|row| row.contains("data/b.txt")).unwrap();
    assert_eq!(other.pointer(20, y, POINTER_LEFT, 0), Outcome::Open(String::from("data/b.txt")));
}

#[test]
fn a_full_disk_is_said_once() {
    let (mut own, mut e) = (Kept { room: Some(50), ..Kept::default() }, run(b"text\n", "data/a.txt", 1));
    kept_now(&mut e, 0, &mut own);
    typed(&mut e, "x");
    kept_now(&mut e, 0, &mut own);
    let kept = kept_now(&mut e, 2000, &mut own);
    assert_eq!((kept.told, kept.shown, kept.again), (vec![String::from("NOT KEPT: the disk is full")], true, Some(60_000)));
    assert!(screen_has(&draw(&mut e, 100, 25).0, "What is typed in a.txt is not kept for a crash: the disk is full"));
    assert!(own.files.is_empty() && own.open.is_none());
    // A minute later once more, without a word; with room it is kept.
    assert_eq!(kept_now(&mut e, 62_000, &mut own), kept::Kept { again: Some(60_000), ..kept::Kept::default() });
    own.room = None;
    assert_eq!(kept_now(&mut e, 121_999, &mut own).again, Some(1));
    assert_eq!(kept_now(&mut e, 122_000, &mut own).told.len(), 1);
    assert_eq!(own.files.len(), 1);
}

/// The disk as other programs leave it: each file's text and the time of its last change.
#[derive(Default)]
struct Others { files: std::collections::BTreeMap<String, (Vec<u8>, u32)>, looks: usize }
impl Others {
    fn with(path: &str, text: &[u8]) -> Self { let mut others = Self::default(); others.write(path, text); others }
    fn write(&mut self, path: &str, text: &[u8]) { let time = self.files.values().map(|file| file.1).max().unwrap_or(0) + 1; self.files.insert(String::from(path), (Vec::from(text), time)); }
    fn stamp(&self, path: &str) -> Option<watch::Stamp> { Some(self.files.get(path).map(|(text, time)| (text.len() as u32, *time))) }
    /// What the program does at `now`, and what it says of it.
    fn look(&mut self, e: &mut Editor, now: usize) -> Vec<String> {
        let told = e.watch(now, &mut |path| { self.looks += 1; self.stamp(path) }).told;
        self.reread(e);
        told
    }
    fn reread(&mut self, e: &mut Editor) {
        while let Some(path) = e.rereads() {
            let read = self.files.get(&path).map(|(text, _)| (Buffer::from(text.clone()), false)).ok_or(String::from("not found"));
            e.reread(&path, self.stamp(&path), read);
        }
    }
    /// Until a change that is there was seen: twice, and once if nothing was looked at before.
    fn settle(&mut self, e: &mut Editor, from: usize) -> Vec<String> { (0..3).flat_map(|n| self.look(e, from + 1000 * n)).collect() }
    /// F2: whether it was written, and what is asked if not.
    fn save(&mut self, e: &mut Editor, outcome: Outcome) -> bool {
        let Outcome::Save(path) = outcome else { panic!("{outcome:?}") };
        if e.overwrites(&path, self.stamp(&path)) { return false; }
        let text = e.file().buffer.text();
        self.write(&path, &text);
        e.saved(&path, Ok(text.len()));
        true
    }
}

#[test]
fn a_file_another_program_changed_is_read_again() {
    let mut disk = Others::with("a.txt", b"one\ntwo\nthree\nfour\n");
    let mut e = Editor::new(disk.files["a.txt"].0.clone(), "a.txt", false);
    draw(&mut e, 80, 25);
    assert!(disk.settle(&mut e, 0).is_empty());
    e.file_mut().move_to(15, false); // in "four"
    // A line put in before it and the end cut off: the cursor stays in its word.
    disk.write("a.txt", b"one\ntwo\nnew\nthree\nfour");
    assert!(disk.look(&mut e, 3000).is_empty(), "seen once: it may still be written to");
    assert_eq!(disk.look(&mut e, 4000), ["CHANGED BY ANOTHER PROGRAM: a.txt"]);
    assert_eq!((e.file().buffer.text(), e.file().cursor, e.file().buffer.modified()), (b"one\ntwo\nnew\nthree\nfour".to_vec(), 19, false));
    assert!(e.notice.as_ref().is_some_and(|said| said.contains("read again; Ctrl+U shows it as it was")), "{:?}", e.notice);
    // Not again until it changes once more; one step back is the text before.
    assert!(disk.settle(&mut e, 5000).is_empty());
    e.key(ctrl('u'));
    assert_eq!((e.file().buffer.text(), e.file().buffer.modified()), (b"one\ntwo\nthree\nfour\n".to_vec(), true));
    e.key(ctrl('y'));
    assert!(!e.file().buffer.modified());
    // The same bytes with another time are nothing new.
    let same = disk.files["a.txt"].0.clone();
    disk.write("a.txt", &same);
    e.notice = None;
    disk.settle(&mut e, 8000);
    assert!(e.notice.is_none() && !e.file().buffer.modified());
    assert!(disk.save(&mut e, Outcome::Save("a.txt".into())), "nothing to ask");
    // Between two looks the disk is left alone; a file whose state is not known is not touched.
    disk.settle(&mut e, 12_000);
    let looks = disk.looks;
    for now in 14_001..14_900 { disk.look(&mut e, now); }
    assert_eq!(disk.looks, looks);
    let before = e.file().buffer.text();
    for n in 0..4 { assert!(e.watch(20_000 + 1000 * n, &mut |_| None).told.is_empty()); }
    assert_eq!(e.file().buffer.text(), before);
}

#[test]
fn both_changed_and_the_save_asks() {
    let start = |disk: &mut Others| {
        let mut e = Editor::new(disk.files["a.txt"].0.clone(), "a.txt", false);
        draw(&mut e, 80, 25);
        disk.settle(&mut e, 0);
        e.key(chr('m'));
        disk.write("a.txt", b"theirs\n");
        assert_eq!(disk.settle(&mut e, 5000), ["CHANGED BY ANOTHER PROGRAM: a.txt"]);
        assert!(e.dialog.is_none() && e.file().buffer.text() == b"mold\n" && e.status().contains(" DISK=CHANGED"), "nothing is put in the way of the typing: {}", e.status());
        assert!(draw(&mut e, 80, 25).0[0].contains("CHANGED ON DISK"));
        let outcome = e.key(f(2));
        assert!(!disk.save(&mut e, outcome) && e.status().contains("DIALOG=CHANGED"), "{}", e.status());
        let screen = draw(&mut e, 80, 25).0;
        assert!(screen_has(&screen, "was changed by another program since") && screen_has(&screen, "[ Write over it ] [ Read it again ] [ Cancel ]"), "{screen:#?}");
        e
    };
    // Written over it.
    let mut disk = Others::with("a.txt", b"old\n");
    let mut e = start(&mut disk);
    let outcome = e.key(enter());
    assert!(disk.save(&mut e, outcome));
    assert_eq!(disk.files["a.txt"].0, b"mold\n");
    assert!(disk.settle(&mut e, 9000).is_empty() && !e.status().contains("DISK="), "its own save is not another program's");
    // Read again: what was typed is one step back.
    let mut disk = Others::with("a.txt", b"old\n");
    let mut e = start(&mut disk);
    e.key(code(KEY_RIGHT));
    assert_eq!(e.key(enter()), Outcome::Redraw);
    disk.reread(&mut e);
    assert_eq!((e.file().buffer.text(), e.file().buffer.modified()), (b"theirs\n".to_vec(), false));
    assert!(e.notice.as_ref().unwrap().contains("Ctrl+U brings back what was typed"));
    e.key(ctrl('u'));
    assert_eq!((e.file().buffer.text(), e.file().buffer.modified()), (b"mold\n".to_vec(), true));
    let outcome = e.key(f(2));
    assert!(disk.save(&mut e, outcome), "both were seen");
    // Neither; and once it changes again after the answer, it is asked again.
    let mut disk = Others::with("a.txt", b"old\n");
    let mut e = start(&mut disk);
    e.key(code(KEY_ESC));
    assert!(e.dialog.is_none() && e.file().buffer.text() == b"mold\n");
    let outcome = e.key(f(2));
    assert!(!disk.save(&mut e, outcome));
    let outcome = e.key(enter());
    disk.write("a.txt", b"theirs again\n");
    assert!(!disk.save(&mut e, outcome) && e.status().contains("DIALOG=CHANGED"));
    // At the end: F10, Save, written over, and the editor is left; put off, it stays.
    e.key(code(KEY_ESC));
    e.key(f(10));
    let outcome = e.key(enter());
    assert!(!disk.save(&mut e, outcome));
    e.key(code(KEY_ESC));
    e.key(f(10));
    let outcome = e.key(enter());
    assert!(!disk.save(&mut e, outcome));
    let Outcome::Save(path) = e.key(enter()) else { panic!() };
    assert!(!e.overwrites(&path, disk.stamp(&path)));
    assert_eq!(e.saved(&path, Ok(5)), Outcome::Quit);
}

#[test]
fn a_file_that_is_gone_and_one_that_is_there_already() {
    let mut disk = Others::with("dir/a.txt", b"text\n");
    let mut e = Editor::new(b"text\n".to_vec(), "dir/a.txt", false);
    draw(&mut e, 80, 25);
    disk.settle(&mut e, 0);
    // A program that saves as this one does takes it away for a moment.
    let file = disk.files.remove("dir/a.txt").unwrap();
    assert!(disk.look(&mut e, 5000).is_empty());
    disk.files.insert("dir/a.txt".into(), file);
    assert!(disk.settle(&mut e, 6000).is_empty() && !e.file().buffer.modified());
    disk.files.clear();
    assert_eq!(disk.settle(&mut e, 9000), ["GONE: dir/a.txt"]);
    assert!(e.status().contains("MODIFIED=1") && e.status().contains("DISK=GONE") && e.notice.as_ref().unwrap().contains("F2 writes it again"), "{}", e.status());
    assert_ne!(e.key(f(10)), Outcome::Quit, "the text is only here");
    e.key(code(KEY_ESC));
    let outcome = e.key(f(2));
    assert!(disk.save(&mut e, outcome) && !e.file().buffer.modified());
    disk.settle(&mut e, 20_000);
    assert!(!e.status().contains("DISK="));
    // Under another name: a file that is there is not written over without asking.
    disk.write("dir/b.txt", b"other\n");
    let other = |e: &mut Editor| { e.key(shift(KEY_F1 + 1)); e.key(ctrl('y')); typed(e, "dir/b.txt"); e.key(enter()) };
    let outcome = other(&mut e);
    assert!(!disk.save(&mut e, outcome) && e.status().contains("DIALOG=EXISTS"), "{}", e.status());
    assert!(screen_has(&draw(&mut e, 80, 25).0, "[ Write over it ] [ Cancel ]"));
    e.key(code(KEY_ESC));
    assert_eq!((disk.files["dir/b.txt"].0.as_slice(), e.file().path.as_str()), (&b"other\n"[..], "dir/a.txt"));
    let outcome = other(&mut e);
    assert!(!disk.save(&mut e, outcome));
    let outcome = e.key(enter());
    assert!(disk.save(&mut e, outcome));
    assert_eq!((disk.files["dir/b.txt"].0.as_slice(), e.file().path.as_str()), (&b"text\n"[..], "dir/b.txt"));
    // A new file that another program made meanwhile.
    let mut e = Editor::new(Vec::new(), "dir/new.txt", false);
    disk.settle(&mut e, 0);
    disk.write("dir/new.txt", b"made\n");
    disk.settle(&mut e, 5000);
    assert_eq!((e.file().buffer.text(), e.file().buffer.modified()), (b"made\n".to_vec(), false));
}

#[test]
fn files_not_shown_and_open_dialogs() {
    let mut disk = Others::with("a.txt", b"a\n");
    disk.write("b.txt", b"b\n");
    let mut e = Editor::new(b"a\n".to_vec(), "a.txt", false);
    e.open(b"b\n".to_vec(), "b.txt", false);
    draw(&mut e, 80, 25);
    disk.settle(&mut e, 0);
    // Nothing changes under a dialog; it is caught up with once that is closed.
    e.key(f(7));
    disk.write("a.txt", b"a and more\n");
    disk.write("b.txt", b"b and more\n");
    assert!(disk.settle(&mut e, 5000).is_empty());
    e.key(code(KEY_ESC));
    disk.settle(&mut e, 9000);
    assert_eq!([e.files()[0].buffer.text(), e.files()[1].buffer.text()], [b"a and more\n".to_vec(), b"b and more\n".to_vec()]);
    // Asked for in the menu.
    disk.write("b.txt", b"other\n");
    e.key(chr('x'));
    e.key(f(9));
    for _ in 0..3 { e.key(code(KEY_DOWN)); }
    assert_eq!(e.key(enter()), Outcome::Redraw);
    disk.reread(&mut e);
    assert_eq!((e.file().buffer.text(), e.file().buffer.modified()), (b"other\n".to_vec(), false));
    e.key(ctrl('u'));
    assert_eq!(e.file().buffer.text(), b"xb and more\n");
    // Two panes on one file: both keep their places.
    let mut e = Editor::new(b"1\n2\n3\n4\n5\n".to_vec(), "c.txt", false);
    disk.write("c.txt", b"1\n2\n3\n4\n5\n");
    disk.settle(&mut e, 0);
    draw(&mut e, 80, 25);
    e.key(f(5));
    e.file_mut().move_to(8, false);
    e.key(f(6));
    e.file_mut().move_to(2, false);
    disk.write("c.txt", b"1\n2\n3\n3a\n4\n5\n");
    disk.settle(&mut e, 5000);
    assert_eq!(e.file().cursor, 2);
    e.key(f(6));
    assert_eq!(e.file().buffer.text()[e.file().cursor..], *b"5\n");
}

#[test]
fn any_text_read_again_is_the_files() {
    let mut seed = 0x2570_3120u64;
    let mut random = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 20) as usize % n };
    for round in 0..400 {
        let mut text = |most: usize| { let count = random(most); (0..count).map(|_| b"ab\r\n\xD0\xB6"[random(6)]).collect::<Vec<u8>>() };
        let (old, new) = (text(60), text(60));
        // Alike at both ends as a rule.
        let (head, tail) = (text(5000), text(5000));
        let whole = |middle: &[u8]| [&head[..], middle, &tail].concat();
        let (old, new) = (whole(&old), whole(&new));
        let mut file = document::Document::new(Buffer::new(old.clone()), "a.txt", false);
        let at = random(old.len() + 1);
        file.move_to(at, false);
        assert_eq!(file.reread(&Buffer::new(new.clone())).unwrap(), old != new, "{round}");
        assert_eq!(file.buffer.text(), new);
        assert!(file.cursor <= new.len() && (at >= head.len() || file.cursor == at || !head.is_char(at)), "{round}: {at} became {}", file.cursor);
        if old != new { file.buffer.undo().unwrap(); }
        assert_eq!(file.buffer.text(), old);
    }
}
trait CharAt { fn is_char(&self, at: usize) -> bool; }
impl CharAt for Vec<u8> { fn is_char(&self, at: usize) -> bool { let byte = |at: usize| self.get(at).copied(); !(byte(at) == Some(0xB6) || at > 0 && byte(at - 1) == Some(b'\r') && byte(at) == Some(b'\n') || at == self.len()) } }

#[test]
fn a_large_file_is_read_again_in_place() {
    let line = b"what was written to the log at this time\n";
    let text: Vec<u8> = line.iter().copied().cycle().take(buffer::LIMIT + 100 * line.len()).collect();
    let window = |text: &[u8]| OnDisk::new(text).window();
    let mut e = Editor::new(window(&text), "big.log", false);
    draw(&mut e, 80, 25);
    let known = Some(Some((text.len() as u32, 1)));
    e.watch(0, &mut |_| known);
    e.file_mut().move_to(5_000_000, false);
    let longer = [&text[..], b"one more\n"].concat();
    let now = Some(Some((longer.len() as u32, 2)));
    for n in 1..4 { e.watch(1000 * n, &mut |_| now); }
    assert!(e.rereads().is_none() && e.status().contains("LOST=1 DISK=CHANGED"), "not by itself: it takes long. {}", e.status());
    e.key(f(9));
    for _ in 0..3 { e.key(code(KEY_DOWN)); }
    e.key(enter());
    assert_eq!(e.rereads().as_deref(), Some("big.log"));
    e.reread("big.log", now, Ok((window(&longer), false)));
    assert_eq!((e.file().buffer.len(), e.file().cursor, e.file().buffer.modified()), (longer.len(), 5_000_000, false));
    assert!(!e.status().contains("LOST") && !e.status().contains("DISK="), "{}", e.status());
    // With changes it is asked first: they cannot be brought back.
    e.key(chr('x'));
    e.key(f(9));
    for _ in 0..3 { e.key(code(KEY_DOWN)); }
    e.key(enter());
    assert!(e.rereads().is_none() && e.status().contains("DIALOG=LOSES"));
    e.key(enter()); // Cancel is chosen at first
    assert!(e.rereads().is_none() && e.file().buffer.modified());
}

// --- where the files were left (257-APP-0313) ---------------------------------------------------------------------------

/// What the program does with the files asked for: those of `disk` are opened, others are no longer there.
fn brought(e: &mut Editor, disk: &[(&str, &[u8])]) {
    while let Some(path) = e.opens() {
        match disk.iter().find(|file| file.0 == path) { Some((_, text)) => e.open(text.to_vec(), &path, false), None => e.missing(path) }
    }
}
fn screen_of(e: &mut Editor) -> String { draw(e, 100, 30).0.join("\n") }
fn listed(own: &Kept) -> Vec<String> { String::from_utf8(own.places.clone()).unwrap().lines().map(|line| line.splitn(3, '\t').nth(2).unwrap().replace('\t', " ")).collect() }

#[test]
fn a_file_is_shown_where_it_was_left() {
    let text: Vec<u8> = (1..=100).flat_map(|n| format!("line {}\n", n).into_bytes()).collect();
    let mut own = Kept::default();
    let mut e = run(&text, "data/a.txt", 1);
    assert_eq!(kept_now(&mut e, 0, &mut own), kept::Kept::default());
    for _ in 0..60 { e.key(code(KEY_DOWN)); }
    e.key(code(KEY_RIGHT));
    // Written half a minute after the file was opened or the cursor moved, and when the editor is left.
    kept_now(&mut e, 1000, &mut own);
    kept_now(&mut e, 29_999, &mut own);
    assert!(own.places.is_empty());
    kept_now(&mut e, 32_000, &mut own);
    assert_eq!(listed(&own), ["61 1 T data/a.txt"]);
    e.key(code(KEY_DOWN));
    e.leave(&mut own);
    assert_eq!(listed(&own), ["62 1 T data/a.txt"]);

    let mut e = run(&text, "data/A.TXT", 2);
    assert!(kept_now(&mut e, 0, &mut own).shown);
    assert!(e.status().starts_with("LINE=62 COL=2 "), "{}", e.status());
    assert_eq!((e.notice.as_deref(), e.done, e.file().top), (Some("Line 62, where it was left; Ctrl+Home: the start"), true, 51));
    // Only once: a place the user goes to stays.
    e.key(ctrl_code(KEY_HOME));
    assert!(!kept_now(&mut e, 5000, &mut own).shown);
    assert!(e.status().starts_with("LINE=1 COL=1 "));

    // The file has become shorter, its line too.
    let mut e = run(b"one\ntwo", "data/a.txt", 3);
    kept_now(&mut e, 0, &mut own);
    assert!(e.status().starts_with("LINE=2 COL=2 "), "{}", e.status());
    let mut e = run(b"", "data/a.txt", 3);
    assert!(!kept_now(&mut e, 0, &mut own).shown);
    // Bytes, and a file of zeros that was looked at as a text.
    let mut e = run(b"\0\x01\x02\x03", "data/b.bin", 4);
    kept_now(&mut e, 0, &mut own);
    e.key(code(KEY_RIGHT));
    e.key(code(KEY_RIGHT));
    e.leave(&mut own);
    assert_eq!(listed(&own)[0], "1 2 B data/b.bin");
    let mut e = run(b"\0\x01\x02\x03", "data/b.bin", 4);
    kept_now(&mut e, 0, &mut own);
    assert!(e.status().starts_with("HEX=2 "), "{}", e.status());
    // What was not saved goes before the place: its own is in the record.
    let mut e = run(&text, "data/a.txt", 5);
    kept_now(&mut e, 0, &mut own);
    e.key(ctrl_code(KEY_HOME));
    typed(&mut e, "new ");
    kept_now(&mut e, 0, &mut own);
    kept_now(&mut e, 2000, &mut own);
    let mut e = run(&text, "data/a.txt", 6);
    kept_now(&mut e, 0, &mut own);
    assert_eq!(dialog_of(&e), "KEPT");
    e.key(code(KEY_ENTER));
    kept_now(&mut e, 0, &mut own);
    assert!(e.status().starts_with("LINE=1 COL=5 ") && e.file().buffer.modified(), "{}", e.status());
    // Files on ram: are gone with the next start, and a text without a name has none.
    let mut own = Kept::default();
    for path in ["ram:x.txt", "RAM:dir/x.txt", "log:x", ""] { let mut e = run(b"abc", path, 1); e.key(code(KEY_RIGHT)); e.leave(&mut own); }
    assert!(own.places.is_empty());
}

#[test]
fn the_files_of_last_time() {
    let disk: [(&str, &[u8]); 4] = [("data/a.txt", b"a\na\na"), ("data/b.txt", b"b\nb"), ("data/dir/c.txt", b"c"), ("data/d.txt", b"d")];
    let mut own = Kept::default();
    let menu = |e: &mut Editor| { e.key(f(9)); for _ in 0..5 { e.key(code(KEY_DOWN)); } e.key(code(KEY_ENTER)); };
    let mut e = run(disk[0].1, disk[0].0, 1);
    menu(&mut e);
    assert!(kept_now(&mut e, 0, &mut own).shown && dialog_of(&e) == "NONE" && e.notice.as_ref().unwrap().starts_with("None yet"), "{:?}", e.notice);
    for (path, text) in &disk[1..] { e.open(text.to_vec(), path, false); }
    e.key(ctrl_code(KEY_END));
    // One is closed before the others.
    e.key(f(8));
    kept_now(&mut e, 10, &mut own);
    assert_eq!(listed(&own), ["1 0 T data/dir/c.txt", "1 0 T data/b.txt", "1 0 T data/a.txt", "1 1 T data/d.txt"]);
    e.leave(&mut own);

    // From another directory it is told how to open them; from their own one or all are opened.
    let mut e = run(b"", "ram:new.txt", 2);
    menu(&mut e);
    kept_now(&mut e, 0, &mut own);
    assert_eq!(dialog_of(&e), "PLACES");
    let screen = screen_of(&mut e);
    assert!(screen.contains("* 1980-00-00 00:") && screen.contains("data/dir/c.txt:1") && screen.contains("data/d.txt:1"), "{screen}");
    e.key(code(KEY_ENTER));
    assert_eq!((e.opens(), e.notice.as_deref()), (None, Some("data/dir/c.txt is not in ram:: `edit data/dir/c.txt` opens it")));
    let mut e = run(b"", "", 3);
    e.root = String::from("data");
    menu(&mut e);
    kept_now(&mut e, 0, &mut own);
    e.key(f(4));
    brought(&mut e, &disk);
    assert_eq!(e.files().iter().map(|file| file.path.as_str()).collect::<Vec<_>>(), ["data/a.txt", "data/b.txt", "data/dir/c.txt"]);
    assert_eq!(e.file().path, "data/dir/c.txt");
    kept_now(&mut e, 10, &mut own);
    // One that is gone leaves the list; another is taken out by hand.
    menu(&mut e);
    kept_now(&mut e, 20, &mut own);
    for _ in 0..3 { e.key(code(KEY_DOWN)); }
    e.key(code(KEY_ENTER));
    brought(&mut e, &disk[..3]);
    assert_eq!(e.notice.as_deref(), Some("data/d.txt is no longer on the disk"));
    kept_now(&mut e, 30, &mut own);
    assert_eq!(listed(&own).len(), 3);
    e.leave(&mut own);
    let mut e = run(b"", "", 4);
    e.root = String::from("data");
    menu(&mut e);
    kept_now(&mut e, 0, &mut own);
    e.key(code(KEY_DOWN));
    e.key(code(KEY_DELETE));
    e.key(code(KEY_ESC));
    e.leave(&mut own);
    assert_eq!(listed(&own).len(), 2);
    // Clicks: a row opens its file.
    let mut e = run(b"", "", 5);
    e.root = String::from("data");
    menu(&mut e);
    kept_now(&mut e, 0, &mut own);
    let screen = screen_of(&mut e);
    let row = screen.lines().position(|line| line.contains("data/a.txt:1")).unwrap();
    e.pointer(20, row, POINTER_LEFT, 0);
    brought(&mut e, &disk);
    assert_eq!(e.file().path, "data/a.txt");
}

#[test]
fn a_list_of_places_is_read_as_far_as_it_is_whole() {
    // Cut off, with other words, or another program's: what cannot be read is left out, and nothing breaks.
    let good = b"5CFA0000\t7\t3\t1\tT\tdata/a.txt\n5CFA0000\t0\t1\t0\tB\tdata/b c.txt\n";
    let mut own = Kept { places: [&good[..], b"nonsense\n\xff\xfe\n5CFA0000\t7\t0\t0\tT\tdata/zero.txt\n5CFA0000\t7\t1\t0\tT\t\n5CFA0000\t7\t9\t9\tT\tdata/cut"].concat(), ..Kept::default() };
    let mut e = run(b"1\n2\n34567\n", "data/a.txt", 1);
    kept_now(&mut e, 0, &mut own);
    assert!(e.status().starts_with("LINE=3 COL=2 "), "{}", e.status());
    e.leave(&mut own);
    assert_eq!(listed(&own), ["3 1 T data/a.txt", "1 0 B data/b c.txt"]);
    // No more than so many are remembered.
    let mut own = Kept { places: (0..300).flat_map(|n| format!("00000001\t0\t1\t0\tT\tdata/{}.txt\n", n).into_bytes()).collect(), ..Kept::default() };
    let mut e = run(b"x", "data/new.txt", 1);
    e.key(code(KEY_RIGHT));
    e.leave(&mut own);
    assert_eq!((listed(&own).len(), listed(&own)[0].as_str(), listed(&own)[199].as_str()), (200, "1 1 T data/new.txt", "1 0 T data/198.txt"));
    for (root, path, within) in [("", "data/a", true), ("", "ram:a", false), ("data", "data/a", true), ("data", "DATA/dir/a", true), ("data", "database/a", false), ("data", "data", false), ("ram:", "ram:a", true), ("ram:", "log:a", false), ("ram:dir", "ram:dir/a", true), ("data/я", "data/я/a", true), ("data/я", "data/x", false)] {
        assert_eq!(places::within(root, path), within, "{root} {path}");
    }
}

// --- earlier versions of a file (257-APP-0315) -----------------------------------------------------------------------

/// The files as the program saves them, each with the time it was written, and the program's own directory.
#[derive(Default)]
struct Desk { files: std::collections::BTreeMap<String, Vec<u8>>, own: Kept, minute: u32 }
impl Desk {
    fn put(&mut self, path: &str, text: &[u8]) {
        self.minute += 1;
        self.files.insert(String::from(path), text.to_vec());
        self.own.stamps.insert(String::from(path), (text.len() as u32, self.at()));
    }
    // 2026-12-25 10:00 and as many minutes.
    fn at(&self) -> u32 { (46 << 9 | 12 << 5 | 25) << 16 | (10 + self.minute / 60) << 11 | (self.minute % 60) << 5 }
    fn open(&mut self, path: &str) -> Editor { let mut e = run(&self.files[path], path, 1); kept_now(&mut e, 0, &mut self.own); e }
    // F2 at this moment, as edit's main does it.
    fn save(&mut self, e: &mut Editor, now: usize) {
        kept_now(e, now, &mut self.own);
        let Outcome::Save(path) = e.key(f(2)) else { panic!("{}", e.status()) };
        self.write(e, &path);
        kept_now(e, now, &mut self.own);
    }
    fn write(&mut self, e: &mut Editor, path: &str) {
        let stamp = Some(self.own.stamps.get(path).copied());
        if e.keeps_version(path, stamp) { e.writes_over(path, stamp.unwrap().unwrap().1, self.files[path].clone()); }
        let text = e.file().buffer.text();
        self.put(path, &text);
        e.saved(path, Ok(text.len()));
    }
    fn versions(&self) -> Vec<String> {
        self.own.files.iter().filter(|(name, _)| name.ends_with(".was")).map(|(_, bytes)| { let path = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize; String::from_utf8_lossy(&bytes[16 + path..bytes.len() - 32]).into_owned() }).collect()
    }
    fn list(&mut self, e: &mut Editor) { e.key(f(9)); for _ in 0..7 { e.key(code(KEY_DOWN)); } e.key(code(KEY_ENTER)); kept_now(e, 9_000_000, &mut self.own); }
}
const MINUTE: usize = 60_000;

#[test]
fn a_save_keeps_what_it_writes_over() {
    let mut desk = Desk::default();
    desk.put("data/a.txt", b"one\n");
    let mut e = desk.open("data/a.txt");
    desk.list(&mut e);
    assert!(dialog_of(&e) == "NONE" && e.notice.as_ref().unwrap().starts_with("None yet"), "{:?}", e.notice);
    // Without a change there is nothing to keep.
    desk.save(&mut e, MINUTE);
    assert!(desk.versions().is_empty());
    typed(&mut e, "A ");
    desk.save(&mut e, 2 * MINUTE);
    assert_eq!(desk.versions(), ["one\n"]);
    // What lies less than ten minutes back undo has.
    typed(&mut e, "B ");
    desk.save(&mut e, 5 * MINUTE);
    typed(&mut e, "C ");
    desk.save(&mut e, 12 * MINUTE);
    assert_eq!(desk.versions(), ["one\n", "A B one\n"]);
    // Another program's text is kept whenever it is written over.
    desk.put("data/a.txt", b"theirs\n");
    typed(&mut e, "D ");
    assert_eq!(e.key(f(2)), Outcome::Save(String::from("data/a.txt")));
    let is = desk.own.stamps["data/a.txt"];
    assert!(e.overwrites("data/a.txt", Some(Some(is))));
    assert_eq!(e.key(enter()), Outcome::Save(String::from("data/a.txt")));
    desk.write(&mut e, "data/a.txt");
    kept_now(&mut e, 13 * MINUTE, &mut desk.own);
    assert_eq!(desk.versions(), ["one\n", "A B one\n", "theirs\n"]);
    // The next one who opens the file has them, the newest first; what another file has is not among them.
    desk.put("data/b.txt", b"b\n");
    let mut other = desk.open("data/b.txt");
    typed(&mut other, "b");
    desk.save(&mut other, MINUTE);
    let mut e = desk.open("data/a.txt");
    desk.list(&mut e);
    assert_eq!(dialog_of(&e), "VERSIONS");
    let screen = screen_of(&mut e);
    let at = |line: &str| screen.find(line).unwrap_or_else(|| panic!("{line}: {screen}"));
    assert!(at("2026-12-25 10:06  7 bytes") < at("2026-12-25 10:04  8 bytes") && at("2026-12-25 10:04") < at("2026-12-25 10:02  4 bytes"));
    // Put back as one change.
    e.key(code(KEY_END));
    e.key(enter());
    kept_now(&mut e, 0, &mut desk.own);
    assert!(text(&e) == "one\n" && e.file().buffer.modified() && e.notice.as_ref().unwrap().starts_with("The text of 2026-12-25 10:02"), "{:?}", e.notice);
    e.key(ctrl('u'));
    assert!(text(&e) == "A B C D one\n" && !e.file().buffer.modified());
    // Beside the text, to be read only.
    desk.list(&mut e);
    e.key(f(3));
    kept_now(&mut e, 0, &mut desk.own);
    assert!(text(&e) == "theirs\n" && e.file().read_only && e.status().contains("FILE=2/2 PANE=2 BESIDE"), "{}", e.status());
    assert!(screen_of(&mut e).contains("a.txt of 2026-12-25 10:06"));
    e.key(f(6));
    assert_eq!(text(&e), "A B C D one\n");
    // Thrown away by hand.
    desk.list(&mut e);
    for _ in 0..3 { assert_eq!(dialog_of(&e), "VERSIONS"); e.key(code(KEY_DELETE)); }
    kept_now(&mut e, 0, &mut desk.own);
    assert_eq!((dialog_of(&e).as_str(), desk.versions()), ("NONE", vec![String::from("b\n")]));
}

#[test]
fn what_is_not_kept_as_a_version() {
    let mut desk = Desk::default();
    // On ram:, too large, or empty before.
    for (path, before) in [("ram:a.txt", vec![b'x'; 5]), ("data/large.txt", vec![b'x'; versions::LARGEST + 1]), ("data/empty.txt", Vec::new())] {
        desk.put(path, &before);
        let mut e = desk.open(path);
        typed(&mut e, "y");
        desk.save(&mut e, MINUTE);
        assert!(desk.versions().is_empty(), "{path}");
    }
    // A save that fails keeps nothing; the next one does.
    desk.put("data/a.txt", b"one");
    let mut e = desk.open("data/a.txt");
    typed(&mut e, "y");
    let stamp = Some(desk.own.stamps.get("data/a.txt").copied());
    assert!(e.keeps_version("data/a.txt", stamp));
    e.writes_over("data/a.txt", 1, b"one".to_vec());
    e.saved("data/a.txt", Err(String::from("the disk is full")));
    kept_now(&mut e, 0, &mut desk.own);
    assert!(desk.versions().is_empty());
    desk.save(&mut e, 0);
    assert_eq!(desk.versions(), ["one"]);
    // Saved under the name of another file: that one's text.
    desk.put("data/other.txt", b"other");
    let other = Some(desk.own.stamps.get("data/other.txt").copied());
    assert!(e.keeps_version("data/other.txt", other) && !e.keeps_version("data/none.txt", Some(None)) && !e.keeps_version("data/a.txt", None));
    // Written as the editor is left; and a full disk is said once, the save stands.
    desk.put("data/c.txt", b"c");
    let mut e = desk.open("data/c.txt");
    typed(&mut e, "y");
    assert_eq!(e.key(f(2)), Outcome::Save(String::from("data/c.txt")));
    desk.write(&mut e, "data/c.txt");
    e.leave(&mut desk.own);
    assert_eq!(desk.versions().len(), 2);
    desk.own.room = Some(0);
    desk.put("data/d.txt", b"d");
    let mut e = desk.open("data/d.txt");
    typed(&mut e, "y");
    desk.save(&mut e, 0);
    assert!(desk.versions().len() == 2 && e.notice.as_ref().unwrap().starts_with("Saved, but the version before it is not kept: the disk is full"), "{:?}", e.notice);
    assert!(desk.own.open.is_none());
}

#[test]
fn the_oldest_versions_make_way() {
    let mut desk = Desk::default();
    for n in 0..25 {
        desk.put("data/a.txt", format!("{n}").as_bytes());
        let mut e = desk.open("data/a.txt");
        typed(&mut e, "x");
        desk.save(&mut e, 0);
    }
    let kept = desk.versions();
    assert_eq!((kept.len(), kept[0].as_str(), kept[versions::EACH - 1].as_str()), (versions::EACH, "5", "24"));
    // All files together: the oldest go, whichever file they are of.
    for n in 0..8 {
        let path = format!("data/{n}.bin");
        desk.put(&path, &vec![b'0' + n; versions::LARGEST]);
        let mut e = desk.open(&path);
        typed(&mut e, "x");
        desk.save(&mut e, 0);
        let size: usize = desk.versions().iter().map(String::len).sum();
        assert!(size <= versions::MOST);
    }
    let kept = desk.versions();
    assert!(kept.len() == 8 && kept.iter().all(|text| text.len() == versions::LARGEST));
    // A version of the same minute and length as one there is takes its place if it is another text.
    let mut desk = Desk::default();
    for text in ["aa", "bb"] {
        desk.minute = 0;
        desk.put("data/a.txt", text.as_bytes());
        let mut e = desk.open("data/a.txt");
        typed(&mut e, "x");
        desk.save(&mut e, 0);
        assert_eq!(desk.versions(), [text]);
    }
}

#[test]
fn a_version_cut_off_is_not_put_back() {
    let steps = version_written(None).steps;
    for power in 0..=steps {
        let mut own = version_written(Some(power));
        own.power = None;
        own.open = None;
        let mut e = run(b"new", "data/a.txt", 2);
        e.key(f(9));
        for _ in 0..7 { e.key(code(KEY_DOWN)); }
        e.key(enter());
        kept_now(&mut e, 0, &mut own);
        if dialog_of(&e) == "NONE" { assert_eq!(own.files.len(), 0, "{power}"); continue; }
        e.key(enter());
        kept_now(&mut e, 0, &mut own);
        assert!(text(&e) == "the text before" || text(&e) == "new" && e.notice.as_deref() == Some("This version can no longer be read"), "{power}: {:?}", e.notice);
        // Whole but for the last step, the flush.
        assert_eq!(text(&e) == "the text before", power + 1 >= steps, "{power} of {steps}");
    }
}
fn version_written(power: Option<usize>) -> Kept {
    let mut desk = Desk::default();
    desk.put("data/a.txt", b"the text before");
    let mut e = desk.open("data/a.txt");
    typed(&mut e, "x");
    assert_eq!(e.key(f(2)), Outcome::Save(String::from("data/a.txt")));
    desk.write(&mut e, "data/a.txt");
    (desk.own.power, desk.own.steps) = (power, 0);
    kept_now(&mut e, 0, &mut desk.own);
    desk.own
}

// --- settings and keys of the user's own (257-APP-0316) -------------------------------------------------------------

fn own_run(bytes: &[u8], path: &str, own: &mut Kept) -> Editor { let mut e = run(bytes, path, 1); kept_now(&mut e, 0, own); e }
fn settings_of(own: &Kept) -> String { String::from_utf8(own.settings.clone()).unwrap() }

#[test]
fn every_command_has_a_name_and_a_key_can_be_written() {
    use commands::{all, name, named, parts, Chord};
    let e = Editor::new(Vec::new(), "", false);
    for (menu, items) in e.menu.items.iter().enumerate() { assert_eq!(items.len(), commands::NAMES[menu].len()); }
    for command in all() {
        assert_eq!(named(name(command)), Some(command), "{}", name(command));
        let own = parts(e.menu.items[command.0][command.1]).1;
        // The keys at first can be given to other commands, but for those that type, move or select.
        let kept = own.is_empty() || Chord::read(own).is_err();
        assert_eq!(kept, own.is_empty() || ["Tab", "Shift+Tab", "Ctrl+Shift+Up / Down"].contains(&own), "{}", own);
    }
    // Each key says its name, and the name is the key again.
    let mut count = 0;
    for mods in 0..8u8 {
        let mods = [0, MOD_CTRL, MOD_ALT, MOD_SHIFT, MOD_CTRL | MOD_ALT, MOD_CTRL | MOD_SHIFT, MOD_ALT | MOD_SHIFT, MOD_CTRL | MOD_ALT | MOD_SHIFT][mods as usize];
        let codes = (1..=12).map(|n| (KEY_F1 + n - 1, 0)).chain([KEY_ENTER, KEY_BACKSPACE, KEY_TAB, KEY_INSERT, KEY_DELETE, KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_HOME, KEY_END, KEY_PAGE_UP, KEY_PAGE_DOWN, KEY_ESC].map(|code| (code, 0))).chain((' '..='~').map(|c| (KEY_CHAR, c as u32)));
        for (code, ch) in codes {
            let Ok(chord) = Chord::of(Key(event(code, ch, mods))) else { assert!(mods & (MOD_CTRL | MOD_ALT) == 0 || code == KEY_ESC, "{code} {ch} {mods}"); continue };
            assert_eq!(Chord::read(&chord.text()), Ok(chord), "{}", chord.text());
            count += 1;
        }
    }
    assert!(count > 700, "{count}");
    assert_eq!(Chord::of(Key(event(0, 'ы' as u32, MOD_CTRL))), Chord::read("ctrl+s"));
    assert_eq!(Chord::read(" Shift+Ctrl+f5 ").unwrap().text(), "Ctrl+Shift+F5");
    for text in ["", "Ctrl+", "Ctrl+ab", "F13", "F0", "a", "Up", "Shift+Left", "F9", "Esc", "Ctrl+Esc", "Meta+x", "Fé"] { assert!(Chord::read(text).is_err(), "{text}"); }
}

#[test]
fn settings_as_a_text() {
    use commands::{Chord, Does};
    use settings::{Indent, Settings, ROWS};
    let first = Settings::default();
    assert_eq!(Settings::read(&first.text()), (first.clone(), None));
    assert_eq!(Settings::read(""), (first.clone(), None));
    // The lines are not longer than a screen of 120 columns, and name every command.
    assert!(first.text().lines().all(|line| line.len() <= 120));
    for command in commands::all() { assert!(first.text().contains(commands::name(command))); }
    // Whatever they are, their text gives them again.
    let mut random = dice(316);
    let all: Vec<_> = commands::all().collect();
    for _ in 0..500 {
        let mut some = Settings::default();
        for _ in 0..random(12) { let (row, back) = (random(ROWS.len()), random(2) == 0); some.turn(row, back); }
        for _ in 0..random(3) * 20 { let word = format!("слово{}", random(99999)); if !some.words.contains(&word) { some.words.push(word); } }
        assert!(some.text().lines().all(|line| line.chars().count() <= 120));
        for _ in 0..random(6) {
            let key = Key(event(if random(2) == 0 { KEY_F1 + random(12) as u16 } else { KEY_CHAR }, (b'!' + random(94) as u8) as u32, [MOD_CTRL, MOD_ALT, MOD_CTRL | MOD_SHIFT][random(3)]));
            some.keys.put(Chord::of(key).unwrap(), match random(6) { 0 => Does::Nothing, 1 => Does::Macro(format!("mine-{}", random(4))), _ => Does::Command(all[random(all.len())]) });
        }
        assert_eq!(Settings::read(&some.text()), (some.clone(), None), "{}", some.text());
        assert_eq!(Settings::read(&some.text().replace('\n', "\r\n")), (some, None));
    }
    // Every value comes round, both ways.
    for row in 0..ROWS.len() {
        for back in [false, true] {
            let (mut one, mut turns) = (Settings::default(), 0);
            loop { one.turn(row, back); turns += 1; if one == first { break; } assert!(turns < 10 && Settings::read(&one.text()) == (one.clone(), None)); }
        }
    }
    // What is not understood is left out and told with its line; the rest holds.
    let (some, wrong) = Settings::read("tab = 8\n\n  indent=2 # two\ntab = 5\nscreen = red\nkey Ctrl+S=save\nkey F8 = nothing # a = b\nkey Ctrl+= = find\nkey q = save\n");
    assert_eq!((some.tab, some.indent, some.dark, wrong), (8, Indent::Spaces(2), false, Some((3, String::from("tab is 2, 3, 4 or 8")))));
    assert_eq!(some.keys.iter().map(|(chord, does)| (chord.text(), match does { Does::Command(command) => Some(commands::name(*command)), _ => None })).collect::<Vec<_>>(), [(String::from("Ctrl+S"), Some("save")), (String::from("F8"), None), (String::from("Ctrl+="), Some("find"))]);
    for (line, why) in [("tab", "a setting is given as `tab = 4`"), ("width = 4", "no setting is called width"), ("key Ctrl+S", "a key is given as `key Ctrl+S = save`"), ("key Ctrl+S = store", "no command is called store"),
                        ("key Control-S = save", "Control-S is no key: Ctrl+S, Alt+F5 and Shift+Ins are"), ("key q = save", "This key types or moves: take it with Ctrl or Alt"), ("places = yes", "places is kept or not-kept")] {
        assert_eq!(Settings::read(line).1, Some((0, String::from(why))), "{line}");
    }
    // A file of anything does no harm.
    for _ in 0..200 { let bytes: Vec<u8> = (0..random(300)).map(|_| random(256) as u8).collect(); let _ = Settings::read(&String::from_utf8_lossy(&bytes)); }
}

#[test]
fn settings_are_changed_and_remembered() {
    let mut own = Kept::default();
    let mut e = own_run(b"fn a() {\n\tb\n", "data/a.rs", &mut own);
    assert!(own.settings.is_empty());
    e.command(6, 3);
    assert_eq!(dialog_of(&e), "SETTINGS");
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen.iter().any(|line| line.contains(" Width of a tab") && line.contains(" 4 ")) && screen_has(&screen, "by the language"), "{screen:#?}");
    // To the right and back, and by a press.
    e.key(code(KEY_RIGHT));
    assert_eq!(e.settings.tab, 8);
    e.key(code(KEY_LEFT)); e.key(code(KEY_LEFT));
    assert_eq!(e.settings.tab, 3);
    assert_eq!(on(&mut e, "Indentation of a new"), Outcome::Redraw);
    on(&mut e, "Colours of the screen");
    assert!(e.settings.dark && e.settings.indent == settings::Indent::Tab);
    let (screen, cells, _) = draw(&mut e, 80, 25);
    assert!(screen[0].contains("TAB 3") && screen_has(&screen, " dark "), "{screen:#?}");
    assert_eq!(cells[2 * 80 + 2].style, tui::DARK.panel);
    on(&mut e, "Esc: close");
    assert_eq!(dialog_of(&e), "NONE");
    // Written when the program's directory is at hand, once.
    assert_eq!(kept_now(&mut e, 10, &mut own).told, ["SETTINGS WRITTEN"]);
    assert!(kept_now(&mut e, 20, &mut own).told.is_empty());
    assert!(settings_of(&own).contains("tab = 3 ") && settings_of(&own).contains("screen = dark ") && settings_of(&own).contains("indent = tab "), "{}", settings_of(&own));

    // The next run has them, and a new text its indentation.
    let mut e = run(b"fn a() {", "data/new.rs", 2);
    assert!(kept_now(&mut e, 0, &mut own).shown);
    assert!(e.settings.dark && e.settings.tab == 3);
    e.key(ctrl_code(KEY_END)); typed(&mut e, "\nb");
    assert_eq!(text(&e), "fn a() {\n\tb");
    // Those of the menu are remembered as well.
    e.command(6, 0); e.command(6, 2);
    kept_now(&mut e, 10, &mut own);
    assert!(settings_of(&own).contains("tab = 4 ") && settings_of(&own).contains("colours = off "));
    // Leaving writes what has not been written yet.
    e.command(6, 2);
    e.leave(&mut own);
    assert!(settings_of(&own).contains("colours = on "));

    // Settings damaged by hand: the rest holds, the line is told.
    own.settings = b"tab = 2\nscreen = pink\n".to_vec();
    let mut e = run(b"a", "data/a.txt", 3);
    let kept = kept_now(&mut e, 0, &mut own);
    assert!(kept.shown && kept.told[0] == "SETTINGS: LINE 2 LEFT OUT: screen is blue or dark", "{:?}", kept);
    assert_eq!((e.settings.tab, e.done), (2, false));
    // A full disk: they hold until the editor is left, which is said once.
    own.room = Some(0);
    e.command(6, 0);
    assert!(kept_now(&mut e, 10, &mut own).told[0].starts_with("SETTINGS NOT WRITTEN: the disk is full") && e.notice.as_ref().unwrap().starts_with("The settings hold until"));
    e.notice = None;
    e.command(6, 0);
    kept_now(&mut e, 20, &mut own);
    assert!(e.notice.is_none() && own.settings.starts_with(b"tab = 2"));
}

#[test]
fn a_save_tidies_the_text_when_that_is_set() {
    let save = |e: &mut Editor| { let Outcome::Save(path) = e.key(f(2)) else { panic!("{:?}", e.notice) }; let bytes = e.file().buffer.text(); e.saved(&path, Ok(bytes.len())); String::from_utf8(bytes).unwrap() };
    let made = |text: &str, trim: bool, end: bool| { let mut e = Editor::new(text.as_bytes().to_vec(), "data/a.txt", false); (e.settings.trim, e.settings.end) = (trim, end); e };
    assert_eq!(save(&mut made("a  \nb \t", false, false)), "a  \nb \t");
    assert_eq!(save(&mut made("a  \n\t\nb \t", true, false)), "a\n\nb");
    assert_eq!(save(&mut made("a  \nb \t", false, true)), "a  \nb \t\n");
    assert_eq!(save(&mut made("a  \r\nb \t", true, true)), "a\r\nb\r\n");
    for text in ["", "a\n", "\n"] { assert_eq!(save(&mut made(text, true, true)), text); }
    // The cursor stays in its line, the change is undone as any other, and what a save did is saved.
    let mut e = made("one  \ntwo", true, true);
    e.key(ctrl_code(KEY_END));
    typed(&mut e, "!");
    assert_eq!(save(&mut e), "one\ntwo!\n");
    assert!(e.status().starts_with("LINE=2 COL=5 ") && !e.file().buffer.modified(), "{}", e.status());
    e.key(ctrl('u')); e.key(ctrl('u'));
    assert_eq!(text(&e), "one  \ntwo!");
    assert!(e.file().buffer.modified());
    // Bytes are never touched.
    let mut e = Editor::new(b"\0a  \nb ".to_vec(), "data/a.bin", false);
    (e.settings.trim, e.settings.end) = (true, true);
    assert!(e.file().hex.is_some());
    assert_eq!(save(&mut e), "\0a  \nb ");
}

#[test]
fn keys_of_the_users_own() {
    let mut own = Kept::default();
    let mut e = own_run(b"one\ntwo\n", "data/a.txt", &mut own);
    let to = |e: &mut Editor, name: &str| { e.command(6, 4); assert_eq!(dialog_of(e), "KEYS"); for _ in 0..commands::all().position(|one| commands::name(one) == name).unwrap() { e.key(code(KEY_DOWN)); } };
    to(&mut e, "duplicate");
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen.iter().any(|line| line.contains(" Lines   Duplicate") && line.contains("Ctrl+D  ")), "{screen:#?}");
    // Keys that type, move, close or open the menu stay as they are.
    for (key, why) in [(chr('q'), "This key types or moves"), (code(KEY_DOWN), "This key types or moves"), (f(9), "F9 opens the menu")] {
        e.key(enter());
        assert_eq!(dialog_of(&e), "NEWKEY");
        assert!(screen_has(&draw(&mut e, 80, 25).0, "Press the key for it, or Esc"));
        e.key(key);
        assert!(dialog_of(&e) == "KEYS" && e.notice.as_ref().unwrap().starts_with(why) && !e.done, "{:?}", e.notice);
    }
    e.key(enter()); e.key(code(KEY_ESC));
    assert!(dialog_of(&e) == "KEYS" && e.settings.keys.is_empty());
    // Ctrl+S, pressed where the Russian layout has another letter.
    e.key(enter()); e.key(Key(event(0, 'ы' as u32, MOD_CTRL)));
    assert_eq!((e.notice.as_deref(), e.done), (Some("Duplicate: Ctrl+S"), true));
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen.iter().any(|line| line.contains(" Lines   Duplicate") && line.contains("Ctrl+S *")), "{screen:#?}");
    e.key(code(KEY_ESC));
    e.key(ctrl('s'));
    assert_eq!(text(&e), "one\none\ntwo\n");
    // The key it had at first goes on working, the menu shows the new one.
    e.key(ctrl('d'));
    assert_eq!(text(&e), "one\none\none\ntwo\n");
    e.key(f(9)); for _ in 0..2 { e.key(code(KEY_RIGHT)); }
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen_has(&screen, "Duplicate  Ctrl+S") && screen_has(&screen, "Delete  Ctrl+K"), "{screen:#?}");
    on(&mut e, "Duplicate  Ctrl+S");
    assert_eq!(text(&e), "one\none\none\none\ntwo\n");
    // F7 for "Go to line": Find says it has none now, and the key bar what F7 does.
    to(&mut e, "go-to-line");
    e.key(enter()); e.key(f(7));
    assert_eq!(e.notice.take().as_deref(), Some("Go to line: F7; Find has none now"));
    e.key(code(KEY_ESC));
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen[24].contains("7Go to l") && !screen[24].contains("Search"), "{}", screen[24]);
    e.key(f(7));
    assert_eq!(dialog_of(&e), "GOTO");
    e.key(code(KEY_ESC));
    e.key(f(9)); for _ in 0..3 { e.key(code(KEY_RIGHT)); }
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen_has(&screen, "Go to line  F7") && !screen_has(&screen, "Find  F7"), "{screen:#?}");
    e.key(code(KEY_ESC));
    // They are kept, and the next run has them.
    kept_now(&mut e, 10, &mut own);
    assert!(settings_of(&own).contains("\nkey Ctrl+S = duplicate\nkey F7 = go-to-line\n"), "{}", settings_of(&own));
    let mut e = own_run(b"one\n", "data/b.txt", &mut own);
    e.key(ctrl('s'));
    assert_eq!(text(&e), "one\none\n");
    // Del gives a command its own key again.
    to(&mut e, "go-to-line");
    e.key(code(KEY_DELETE)); e.key(code(KEY_ESC));
    e.key(f(7));
    assert_eq!(dialog_of(&e), "FIND");
    e.key(code(KEY_ESC));
    // The key given twice: only the last one has it; its own key given to a command again needs no line.
    to(&mut e, "undo");
    e.key(enter()); e.key(ctrl('s')); e.key(code(KEY_ESC));
    assert_eq!(e.settings.keys.iter().count(), 1);
    e.key(ctrl('s'));
    assert_eq!(text(&e), "one\n");
    to(&mut e, "undo");
    e.key(enter()); e.key(ctrl('u')); e.key(code(KEY_ESC));
    assert!(e.settings.keys.is_empty());
    // The keys of a dialog and of the bytes in hex are not touched by one that is not given.
    let mut e = in_hex(b"\0\x01");
    e.settings.keys.put(commands::Chord::read("Ctrl+Right").unwrap(), commands::Does::Command(commands::named("find").unwrap()));
    e.key(ctrl_code(KEY_RIGHT));
    assert_eq!(dialog_of(&e), "FIND");
}

#[test]
fn settings_opened_as_a_text() {
    let mut own = Kept::default();
    let mut e = own_run(b"one", "data/a.txt", &mut own);
    e.command(6, 5);
    assert!(e.status().contains(" FILE=2/2") && text(&e) == e.settings.text(), "{}", e.status());
    assert!(draw(&mut e, 80, 25).0[0].contains("the settings of this editor"));
    // It is one text however often it is asked for.
    e.command(6, 5);
    assert!(e.status().contains(" FILE=2/2"));
    // A mistake: nothing is taken, and the cursor is there.
    e.key(ctrl_code(KEY_END)); typed(&mut e, "tab = 8\nkey Ctrl+G = fly\n");
    let at = text(&e).lines().count();
    assert_eq!(e.key(f(2)), Outcome::Redraw);
    assert_eq!((e.file().line() + 1, e.settings.tab, e.done), (at, 4, false));
    assert_eq!(e.notice.as_ref().unwrap(), &format!("Not taken, line {}: no command is called fly", at));
    // Mended, it is; the text is not kept as one nobody saved.
    e.key(code(KEY_END)); for _ in 0..3 { e.key(code(KEY_BACKSPACE)); } typed(&mut e, "bracket");
    kept_now(&mut e, 100, &mut own); kept_now(&mut e, 90_000, &mut own);
    assert!(own.files.is_empty());
    e.key(f(2));
    assert!((e.settings.tab, e.done, e.file().buffer.modified()) == (8, true, false), "{:?}", e.notice);
    assert_eq!(kept_now(&mut e, 90_010, &mut own).told, ["SETTINGS WRITTEN"]);
    assert!(settings_of(&own).contains("key Ctrl+G = bracket"));
    // Closed with a change: the question saves it, which takes them.
    // Of two lines for one setting the last one holds.
    e.key(ctrl_code(KEY_END)); typed(&mut e, "screen = dark\n");
    e.key(f(8));
    assert_eq!(dialog_of(&e), "UNSAVED");
    e.key(enter());
    assert!(e.settings.dark && !e.status().contains("FILE=") && text(&e) == "one", "{}", e.status());
    // Saved under a name it is a file like others.
    e.command(6, 5); e.key(shift(KEY_F1 + 1)); typed(&mut e, "data/mine.conf");
    assert_eq!(e.key(enter()), Outcome::Save(String::from("data/mine.conf")));
    e.saved("data/mine.conf", Ok(1));
    assert_eq!(e.key(f(2)), Outcome::Save(String::from("data/mine.conf")));
}

#[test]
fn what_is_not_to_be_kept_is_not() {
    let mut own = Kept::default();
    own.stamps.insert(String::from("data/a.txt"), (3, 7));
    let mut e = own_run(b"one", "data/a.txt", &mut own);
    typed(&mut e, "x");
    kept_now(&mut e, 0, &mut own); kept_now(&mut e, 5000, &mut own);
    assert_eq!(own.files.len(), 1);
    assert!(e.keeps_version("data/a.txt", Some(Some((3, 7)))));
    // Turned off: what is there of this text goes, and nothing more is written.
    for row in [7, 8, 9] { let mut settings = e.settings.clone(); settings.turn(row, false); e.settings = settings; }
    e.set_changed();
    typed(&mut e, "y");
    kept_now(&mut e, 6000, &mut own); kept_now(&mut e, 99_000, &mut own);
    assert!(own.files.is_empty() && !e.keeps_version("data/a.txt", Some(Some((3, 7)))));
    e.leave(&mut own);
    assert!(own.places.is_empty());
}

// A macro's keys pressed until it is over; how often the program was asked for something else than drawing.
fn play_on(e: &mut Editor) -> usize {
    let mut asked = 0;
    while e.playing() { if e.play() != Outcome::Redraw { asked += 1; } }
    asked
}
fn keys_of(text: &str) -> Vec<Key> { macros::read(text).unwrap() }

#[test]
fn keys_are_taken_down_and_played() {
    let mut e = Editor::new(b"one\ntwo\nthree\n".to_vec(), "data/a.txt", false);
    // Nothing to play yet.
    e.key(ctrl('e'));
    assert!(!e.playing() && !e.done && e.notice.as_ref().unwrap().starts_with("There is no macro yet"));
    e.key(ctrl('r'));
    assert!(e.status().contains(" MACRO=RECORDING"));
    assert!(draw(&mut e, 80, 25).0[0].contains("KEYS TAKEN DOWN"));
    e.key(code(KEY_END)); typed(&mut e, ";"); e.key(code(KEY_DOWN)); e.key(code(KEY_HOME));
    // It plays nothing while it is made.
    e.key(ctrl('e'));
    assert!(!e.playing() && e.notice.as_ref().unwrap().starts_with("First end the one"));
    e.key(ctrl('r'));
    assert!(!e.status().contains("MACRO") && e.notice.as_ref().unwrap() == "A macro of 5 keys: Ctrl+E plays it" && e.done, "{:?}", e.notice);
    e.macros.last.pop();
    assert_eq!(macros::written(&e.macros.last), "End \";\" Down Home");
    assert_eq!(text(&e), "one;\ntwo\nthree\n");
    // Once: one step of undo, with the cursor where it was.
    e.key(ctrl('e'));
    assert!(e.playing() && e.status().contains(" MACRO=PLAYING"));
    assert_eq!(play_on(&mut e), 0);
    assert_eq!((text(&e).as_str(), e.file().cursor, e.notice.clone()), ("one;\ntwo;\nthree\n", 10, None));
    e.key(ctrl('u'));
    assert_eq!((text(&e).as_str(), e.file().cursor), ("one;\ntwo\nthree\n", 5));
    e.key(ctrl('y'));
    assert_eq!((text(&e).as_str(), e.file().cursor), ("one;\ntwo;\nthree\n", 10));
    e.key(ctrl('u'));
    // To the end: not in the empty line after the last one.
    e.command(5, 3);
    play_on(&mut e);
    assert_eq!((text(&e).as_str(), e.notice.as_deref(), e.done), ("one;\ntwo;\nthree;\n", Some("Played 2 times, until: the end of the text"), true));
    e.key(ctrl('u'));
    assert_eq!(text(&e), "one;\ntwo\nthree\n");
    // A text whose last line has no end: the last step leads nowhere.
    let last = e.macros.last.clone();
    let mut e = Editor::new(b"one\ntwo\nthree".to_vec(), "data/b.txt", false);
    e.macros.last = last;
    e.command(5, 3);
    play_on(&mut e);
    assert_eq!(text(&e), "one;\ntwo;\nthree;");
    e.key(ctrl('u'));
    assert_eq!((text(&e).as_str(), e.file().buffer.modified()), ("one\ntwo\nthree", false));
    // So many times, asked for in a dialog; ended by the text before that.
    let times = |e: &mut Editor, n: &str| { e.command(5, 2); assert_eq!(dialog_of(e), "TIMES"); typed(e, n); e.key(enter()); play_on(e); };
    times(&mut e, "2");
    assert_eq!((text(&e).as_str(), e.notice.as_deref(), e.done), ("one;\ntwo;\nthree", Some("Played 2 times"), true));
    times(&mut e, "5");
    assert_eq!((text(&e).as_str(), e.notice.as_deref(), e.done), ("one;\ntwo;\nthree;", Some("The macro stopped after 1 time: the end of the text"), false));
    e.key(ctrl('u')); times(&mut e, "1");
    assert_eq!((text(&e).as_str(), e.notice.clone()), ("one;\ntwo;\nthree;", None));
    for wrong in ["0", "", "x", "1000001"] { times(&mut e, wrong); assert!(!e.done && e.notice.as_ref().unwrap().starts_with("A number, please"), "{wrong}"); }
}

#[test]
fn a_macro_is_begun_and_ended_from_the_menu() {
    let mut e = Editor::new(b"a\nb\nc\n".to_vec(), "data/a.txt", false);
    draw(&mut e, 80, 25);
    let menu = |e: &mut Editor| { e.key(f(9)); for _ in 0..5 { e.key(code(KEY_RIGHT)); } e.key(enter()); };
    menu(&mut e);
    assert!(e.status().contains("MACRO=RECORDING"));
    typed(&mut e, "- "); e.key(code(KEY_HOME)); e.key(code(KEY_DOWN));
    menu(&mut e);
    // The menu's keys are not its own.
    assert_eq!(macros::written(&e.macros.last), "\"- \" Home Down");
    // Nor is the mouse, which may end it too; one of the menu's commands is.
    e.key(ctrl('r'));
    e.key(f(9)); e.key(code(KEY_RIGHT)); e.key(code(KEY_RIGHT)); for _ in 0..3 { e.key(code(KEY_DOWN)); } e.key(enter());
    assert_eq!(text(&e), "- a\nb\nb\nc\n");
    e.pointer(0, 2, 0, 1);
    e.pointer(0, 3, POINTER_LEFT as u8, 0); e.pointer(0, 3, 0, 0);
    e.key(f(9)); for _ in 0..5 { e.key(code(KEY_RIGHT)); }
    on(&mut e, "Take keys down");
    assert!(!e.status().contains("MACRO"));
    assert_eq!(macros::written(&e.macros.last), "F9 Right Right Down Down Down Enter");
    e.key(ctrl('e')); play_on(&mut e);
    assert_eq!(text(&e), "- a\nb\nb\nb\nc\n");
    // Ended before a key was pressed: the one before stays.
    e.key(ctrl('r')); e.key(ctrl('r'));
    assert!(!e.done && !e.macros.last.is_empty());
    // One that is too long ends by itself.
    e.key(ctrl('r'));
    for _ in 0..macros::KEYS + 1 { e.key(code(KEY_LEFT)); }
    assert!(!e.status().contains("MACRO") && e.macros.last.len() == macros::KEYS && !e.done, "{:?}", e.notice);
}

#[test]
fn a_macro_searches_and_asks() {
    // The dialog's keys are among them: each "x = " goes, to the last one and not round again.
    let mut e = Editor::new(b"int x = 1;\nint y = 2;\nint x = 3;\n// x = 4\n".to_vec(), "data/a.c", false);
    e.macros.last = keys_of("F7 Ctrl+Y \"x = \" Enter Del End Enter");
    e.command(5, 3);
    play_on(&mut e);
    assert_eq!((text(&e).as_str(), e.notice.as_deref(), e.done), ("int 1;\n\nint y = 2;\nint 3;\n\n// 4\n\n", Some("Played 3 times, until: Not found: x = "), true));
    e.key(ctrl('u'));
    assert_eq!(text(&e), "int x = 1;\nint y = 2;\nint x = 3;\n// x = 4\n");
    // One that goes round is stopped there, whatever is found.
    e.macros.last = keys_of("Shift+F7 Right");
    e.command(5, 3);
    play_on(&mut e);
    assert_eq!(e.notice.as_deref(), Some("Played 3 times, until: a search went on from the start"));
    // One that comes no nearer to the end is stopped after it.
    e.key(ctrl_code(KEY_HOME));
    e.macros.last = keys_of("\"y\"");
    e.command(5, 3);
    play_on(&mut e);
    assert_eq!((&text(&e)[..5], e.notice.as_deref()), ("yyint", Some("Played 2 times, until: the end of the text")));
    // What a key asks of the program is done before the next one: a save in the middle.
    let mut e = Editor::new(b"a\nb\n".to_vec(), "data/a.txt", false);
    e.macros.last = keys_of("\"1\" F2 \"2\"");
    e.key(ctrl('e'));
    let Outcome::Save(path) = e.play() else { panic!("{}", e.status()) };
    assert_eq!((path.as_str(), text(&e).as_str()), ("data/a.txt", "1a\nb\n"));
    assert_eq!(e.saved(&path, Ok(5)), Outcome::Redraw);
    assert_eq!(play_on(&mut e), 0);
    assert_eq!((text(&e).as_str(), e.file().buffer.modified()), ("12a\nb\n", true));
    e.key(ctrl('u'));
    assert_eq!(text(&e), "a\nb\n");
    // A save that fails ends it.
    e.key(ctrl('e'));
    let Outcome::Save(path) = e.play() else { panic!() };
    e.saved(&path, Err(String::from("the disk is full")));
    play_on(&mut e);
    assert!(text(&e) == "1a\nb\n" && !e.done && e.notice.as_ref().unwrap().starts_with("The macro stopped at its key 2: "), "{:?}", e.notice);
    // So does a question, which stays for the user.
    e.macros.last = keys_of("F8 Right Enter \"never\"");
    e.key(ctrl('e')); play_on(&mut e);
    assert_eq!((dialog_of(&e).as_str(), text(&e).as_str()), ("UNSAVED", "1a\nb\n"));
    e.key(code(KEY_ESC));
    // Esc between its parts, and in a long one the program's own look for it.
    e.macros.last = keys_of("\"z\"");
    e.command(5, 2); typed(&mut e, "1000000"); e.key(enter());
    assert_eq!(e.play(), Outcome::Redraw);
    assert!(e.playing() && e.notice.as_ref().unwrap().starts_with("Played ") && e.notice.as_ref().unwrap().ends_with("; Esc stops it"));
    assert_eq!((e.key(chr('q')), e.pointer(3, 3, POINTER_LEFT as u8, 0)), (Outcome::Ignored, Outcome::Ignored));
    e.key(code(KEY_ESC));
    assert!(!e.playing() && !text(&e).contains('q') && e.notice.as_ref().unwrap().ends_with(": Esc"));
    e.command(5, 2); typed(&mut e, "1000000"); e.key(enter());
    e.stop = || true;
    play_on(&mut e);
    assert!(text(&e).len() < 5000);
    e.stop = || false;
    e.key(ctrl('u')); e.key(ctrl('u'));
    assert_eq!(text(&e), "1a\nb\n");
}

#[test]
fn macros_have_names_and_keys() {
    let mut own = Kept::default();
    let mut e = own_run(b"one\ntwo\n", "data/a.txt", &mut own);
    e.command(5, 4);
    assert!(!e.done && e.notice.as_ref().unwrap().starts_with("There is no macro yet"));
    e.command(5, 5);
    assert_eq!(dialog_of(&e), "NONE");
    e.macros.last = keys_of(r#"End " // \"\\жук\"" Down"#);
    e.command(5, 4);
    assert_eq!(dialog_of(&e), "NAME");
    typed(&mut e, "a b"); e.key(enter());
    assert!(!e.done && e.settings.macros.is_empty(), "{:?}", e.notice);
    e.command(5, 4); typed(&mut e, "note"); e.key(enter());
    assert!(e.done, "{:?}", e.notice);
    // Its key, given in the list of keys, where it comes after the commands.
    e.command(6, 4);
    e.key(code(KEY_END));
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen_has(&screen, " Macro   note"), "{screen:#?}");
    e.key(enter()); e.key(ctrl('g'));
    assert_eq!(e.notice.as_deref(), Some("note: Ctrl+G"));
    e.key(code(KEY_ESC));
    e.key(ctrl('g')); play_on(&mut e);
    assert_eq!(text(&e), "one // \"\\жук\"\ntwo\n");
    // A function key shows its name.
    e.settings.keys.put(commands::Chord::read("Ctrl+F2").unwrap(), commands::Does::Macro(String::from("note")));
    e.modifiers = MOD_CTRL;
    assert!(draw(&mut e, 80, 25).0[24].contains("2note"));
    e.modifiers = 0;
    // They are there in the next run, as text too.
    e.set_changed();
    kept_now(&mut e, 10, &mut own);
    assert!(settings_of(&own).ends_with("\nmacro note = End \" // \\\"\\\\жук\\\"\" Down\n"), "{}", settings_of(&own));
    let mut e = own_run(b"one\ntwo\n", "data/b.txt", &mut own);
    e.key(ctrl('g')); play_on(&mut e);
    assert_eq!(text(&e), "one // \"\\жук\"\ntwo\n");
    // It is the last one now. Another kept under the name takes its place; the list plays and drops them.
    assert_eq!(e.macros.last, e.settings.macros[0].keys);
    e.macros.last = keys_of("\"x\"");
    e.command(5, 4); typed(&mut e, "ex"); e.key(enter());
    e.command(5, 4); typed(&mut e, "note"); e.key(enter());
    assert_eq!(e.settings.macros.iter().map(|one| (one.name.as_str(), macros::written(&one.keys))).collect::<Vec<_>>(), [("note", String::from("\"x\"")), ("ex", String::from("\"x\""))]);
    e.command(5, 5);
    assert_eq!(dialog_of(&e), "MACROS");
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(screen_has(&screen, " note             \"x\"") && screen_has(&screen, "Del: drop it"), "{screen:#?}");
    e.key(enter()); play_on(&mut e);
    assert!(text(&e).ends_with("\ntwox\n"));
    e.command(5, 5); draw(&mut e, 80, 25);
    on(&mut e, " ex "); play_on(&mut e);
    assert!(text(&e).ends_with("\ntwoxx\n"));
    e.command(5, 5);
    e.key(code(KEY_DELETE));
    assert!(e.settings.macros.len() == 1 && e.settings.keys.is_empty() && dialog_of(&e) == "MACROS");
    e.key(code(KEY_DELETE));
    assert!(e.settings.macros.is_empty() && dialog_of(&e) == "NONE");
    // A macro plays no other, and one that is gone says so.
    let (some, wrong) = settings::Settings::read("macro a = \"1\" Ctrl+B\nmacro b = \"2\"\nkey Ctrl+B = macro b\nkey Ctrl+G = macro c\nmacro d = \"3\" Ctrl+R\n");
    assert_eq!(wrong, None);
    e.settings = some;
    let before = text(&e);
    e.play_named("a"); play_on(&mut e);
    assert!(text(&e).len() == before.len() + 1 && e.notice.as_ref().unwrap() == "The macro stopped at its key 2: A macro does not play another", "{:?}", e.notice);
    e.play_named("d"); play_on(&mut e);
    assert!(!e.status().contains("MACRO") && e.notice.as_ref().unwrap().ends_with(": A macro does not make another"), "{:?}", e.notice);
    e.key(ctrl('g'));
    assert_eq!(e.notice.as_deref(), Some("There is no macro c"));
}

#[test]
fn a_macro_as_a_text() {
    use macros::{read, written};
    let mut random = dice(317);
    let codes = [KEY_ENTER, KEY_TAB, KEY_BACKSPACE, KEY_INSERT, KEY_DELETE, KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_HOME, KEY_END, KEY_PAGE_UP, KEY_PAGE_DOWN, KEY_ESC, KEY_F1, KEY_F1 + 11];
    let letters: Vec<char> = "abc \"\\#=;жЩ\u{1F980}/'".chars().collect();
    for _ in 0..2000 {
        let mut keys = Vec::new();
        for _ in 0..1 + random(12) {
            keys.push(Key(match random(3) {
                0 => event(codes[random(codes.len())], 0, random(8) as u8 & (MOD_CTRL | MOD_ALT | MOD_SHIFT)),
                1 => event(KEY_CHAR, letters[random(letters.len())] as u32, 0),
                _ => event(KEY_CHAR, b"abz/] 1"[random(7)] as u32, [MOD_CTRL, MOD_ALT, MOD_CTRL | MOD_SHIFT][random(3)]),
            }));
        }
        assert_eq!(read(&written(&keys)).as_ref(), Ok(&keys), "{}", written(&keys));
        assert_eq!(read(&format!("  {}  # said of it", written(&keys))), Ok(keys));
    }
    for (text, why) in [("", "a macro is given as `macro name = End \";\" Down`"), ("  # none", "a macro is given as `macro name = End \";\" Down`"), ("End \"abc", "the quotes are not closed"), ("\"ab\\\"", "the quotes are not closed"),
                        ("End Dwn", "Dwn is no key: Ctrl+S, Alt+F5 and Shift+Ins are")] { assert_eq!(read(text), Err(String::from(why)), "{text}"); }
    assert!(read(&format!("\"{}\"", "a".repeat(macros::KEYS))).is_ok() && read(&format!("\"{}\"", "a".repeat(macros::KEYS + 1))).is_err());
    for (line, why) in [("macro a", "a macro is given as `macro name = End \";\" Down`"), ("macro a b = End", "a macro's name has letters, digits, - and _"), ("macro a = Edn", "Edn is no key: Ctrl+S, Alt+F5 and Shift+Ins are")] {
        assert_eq!(settings::Settings::read(line).1, Some((0, String::from(why))), "{line}");
    }
}

// Changes made one: whatever was done, undoing gives the text before it, making again the one after it.
#[test]
fn many_changes_become_one() {
    let mut random = dice(3170);
    for round in 0..300 {
        let first: Vec<u8> = (0..random(60)).map(|_| b"ab\n"[random(3)]).collect();
        let mut buffer = Buffer::new(first.clone());
        let mut change = |buffer: &mut Buffer, random: &mut dyn FnMut(usize) -> usize| {
            let (at, len) = (random(buffer.len() + 1), buffer.len());
            let end = (at + random(6)).min(len);
            buffer.put(at, end, &b"wxyz\n"[..random(5)], [at, at], random(3) == 0).unwrap();
        };
        for _ in 0..random(4) { change(&mut buffer, &mut random); }
        let (before, steps) = (buffer.text(), { let mut n = 0; while buffer.undo().is_some() { n += 1; } for _ in 0..n { buffer.redo(); } n });
        if random(3) == 0 { buffer.mark_saved(); }
        let saved = !buffer.modified();
        buffer.together(true, vec![buffer::Spot::at(3)]);
        let mut same = true;
        for _ in 0..random(40) {
            match random(12) { 0 => { buffer.undo(); same = false; } 1 => { buffer.redo(); } 2 => buffer.gather(vec![buffer::Spot::at(0)]), _ => change(&mut buffer, &mut random) }
        }
        buffer.together(false, vec![buffer::Spot::at(5)]);
        assert_eq!(buffer.apart(), 0);
        let after = buffer.text();
        check_lines(&buffer);
        // Undone to the first text and made again, step by step the same.
        let mut n = 0;
        while buffer.undo().is_some() { n += 1; }
        assert_eq!(buffer.text(), first, "round {round}");
        for _ in 0..n { assert!(buffer.redo().is_some()); }
        assert_eq!(buffer.text(), after);
        if same {
            assert!(n <= steps + 1, "{n} {steps}");
            if after != before { assert_eq!(buffer.undo(), Some(vec![buffer::Spot::at(3)])); assert!(buffer.text() == before && buffer.modified() != saved); assert_eq!(buffer.redo(), Some(vec![buffer::Spot::at(5)])); }
        }
    }
}

// The time and the memory of a macro over a long text: `cargo`-less, by hand.
#[test]
#[ignore]
fn how_fast_a_macro_is() {
    for lines in [10_000, 100_000] {
        let mut e = Editor::new("int value = 1;\n".repeat(lines).into_bytes(), "data/a.c", false);
        e.macros.last = keys_of("Home \"static \" End Backspace \"0;\" Down");
        let since = std::time::Instant::now();
        e.command(5, 3);
        let mut most = 0;
        while e.playing() { e.play(); most = most.max(e.file().buffer.memory()); }
        println!("{lines} lines: {:?}, {} KiB at most, {} after it; {:?}", since.elapsed(), most >> 10, e.file().buffer.memory() >> 10, e.notice);
        assert_eq!(text(&e), "static int value = 10;\n".repeat(lines));
        e.key(ctrl('u'));
        assert!(!e.file().buffer.modified());
    }
}

fn wrapped(text: &[u8]) -> Editor {
    let mut e = Editor::new(text.to_vec(), "ram:a.txt", false);
    draw(&mut e, 20, 10);
    chosen(&mut e, "Long lines wrapped / cut");
    e
}

// 257-APP-0318: long lines in as many rows as they take, a word whole where it can be.
#[test]
fn long_lines_are_shown_in_rows() {
    let mut e = wrapped(b"The quick brown fox jumps over the lazy dog.\n\nabcdefghijklmnopqrstuvwxyz\n\tone two");
    assert!(e.settings.wrap && e.status().ends_with(" WRAP=1"), "{}", e.status());
    let (screen, cells, cursor) = draw(&mut e, 20, 10);
    let shown: Vec<&str> = screen[1..9].iter().map(|row| row.trim_end()).collect();
    assert_eq!(shown, ["The quick brown fox»", "jumps over the lazy»", "dog.", "", "abcdefghijklmnopqrs»", "tuvwxyz", "    one two", ""]);
    assert_eq!((cursor, cells[20 + 19].style), (Some((0, 1)), CLASSIC.dim));
    // Down and up go by rows, Home and End to the ends of the line.
    e.key(code(KEY_END));
    assert_eq!(draw(&mut e, 20, 10).2, Some((4, 3)));
    e.key(code(KEY_UP));
    assert_eq!((e.file().cursor, draw(&mut e, 20, 10).2), (24, Some((4, 2))));
    e.key(code(KEY_UP)); e.key(code(KEY_UP));
    assert_eq!(e.file().cursor, 4);
    for _ in 0..4 { e.key(code(KEY_DOWN)); }
    assert_eq!((e.file().cursor, draw(&mut e, 20, 10).2), (50, Some((4, 5))));
    e.key(code(KEY_DOWN));
    assert_eq!(e.file().cursor, 69);
    e.key(code(KEY_HOME));
    assert_eq!(e.file().cursor, 46);
    // The blank a row ends with is in its last cell; a key puts the cursor there, the next one into the next row.
    e.file_mut().go(19);
    assert_eq!(draw(&mut e, 20, 10).2, Some((19, 1)));
    e.key(code(KEY_RIGHT));
    assert_eq!(draw(&mut e, 20, 10).2, Some((0, 2)));
    e.key(shift(KEY_LEFT));
    let (screen, cells, _) = draw(&mut e, 20, 10);
    assert_eq!((screen[1].chars().last(), cells[20 + 19].style), (Some('»'), CLASSIC.selected));
    // The mouse: the row's own cells, and past its end its last character.
    e.pointer(5, 6, POINTER_LEFT as u8, 0); e.pointer(5, 6, 0, 0);
    assert_eq!(e.file().cursor, 46 + 19 + 5);
    e.pointer(19, 5, POINTER_LEFT as u8, 0); e.pointer(19, 5, 0, 0);
    assert_eq!(e.file().cursor, 46 + 18);
    // Typed letters move the words after them on.
    e.file_mut().go(0);
    typed(&mut e, "See: ");
    assert_eq!(draw(&mut e, 20, 10).0[1..4], ["See: The quick     »", "brown fox jumps    »", "over the lazy dog.  "]);
    // Cut again: one row for a line, from the line that was the first.
    e.key(ctrl_code(KEY_END));
    chosen(&mut e, "Long lines wrapped / cut");
    let (screen, _, cursor) = draw(&mut e, 20, 10);
    assert_eq!((screen[1].trim_end(), screen[4].trim_end(), cursor), ("See: The quick brown", "    one two", Some((11, 4))));
    assert!(!e.status().contains("WRAP"));
}

// The rows of any text: together they are the text, none is wider than the screen, none could have taken the next word too, and
// what is drawn, where the cursor stands and where the mouse points go by them.
#[test]
fn the_rows_of_any_text() {
    let mut random = dice(0x5DEE_CE66_D1CE_4E5B);
    let parts: [&[u8]; 12] = [b"a", b"word", " слово".as_bytes(), b" ", b"  ", b"\t", b"\n", b"\r\n", b"\xD0", "🦀".as_bytes(), b"averylongwordthatisnotbroken", b" of"];
    for round in 0..400 {
        let text: Vec<u8> = (0..random(120)).flat_map(|_| { let part = random(parts.len()); parts[part].iter().copied() }).collect();
        let (cols, height, tab) = (2 + random(30), 3 + random(12), [2, 4, 8][random(3)]);
        let mut e = Editor::new(Buffer::new(text.clone()), "ram:a.txt", false);
        (e.settings.wrap, e.settings.tab) = (true, tab);
        let width = cols - 1;
        let rows = e.file().rows_from(0, usize::MAX >> 1, width, tab);
        let cells_of = |from: usize, to: usize| { let (mut cells, mut i) = (Vec::new(), from); while i < to { let (c, n) = buffer::decode(&text[..to], i); if c == '\t' { let next = (cells.len() / tab + 1) * tab; cells.resize(next, ' '); } else { cells.push(c); } i += n; } cells };
        let gap = |byte: u8| byte == b' ' || byte == b'\t';
        let mut at = 0;
        for (index, row) in rows.iter().enumerate() {
            assert!(row.start == at && row.end >= at && (row.end > at || !row.goes_on), "round {round}: {row:?}");
            let cells = cells_of(row.start, row.end);
            let hangs = row.end > at && gap(text[row.end - 1]);
            assert!(cells.len() <= width || (hangs && cells_of(row.start, row.end - 1).len() <= width), "round {round}: {row:?}");
            at = row.end;
            if row.goes_on {
                // The next word, or the next character of a word that is cut.
                let next = rows[index + 1].start;
                let word = text[next..].iter().position(|&byte| gap(byte) || byte == b'\n' || byte == b'\r').map_or(text.len(), |len| next + len);
                if hangs { assert!(cells_of(row.start, word.max(next + 1)).len() > width, "round {round}: {row:?}"); }
                else { assert!(cells.len() == width && !text[row.start..row.end].iter().skip_while(|&&byte| gap(byte)).any(|&byte| gap(byte)), "round {round}: {row:?}"); }
            } else {
                at += text[at..].iter().position(|&byte| byte == b'\n').map_or(0, |end| end + 1);
            }
        }
        assert_eq!(at, text.len());
        assert_eq!(rows.len(), e.file().rows_from(0, rows.len() + 5, width, tab).len());
        let at_row = |at: usize| rows.partition_point(|row| row.start <= at) - 1;
        for step in 0..40 {
            let before = (e.file().cursor, e.file().goal);
            let (was, column) = (at_row(before.0), before.1.unwrap_or_else(|| cells_of(rows[at_row(before.0)].start, before.0).len()));
            let page = height as isize - 3;
            let lines = match random(5) { 0 => 1, 1 => -1, 2 => page.max(1), 3 => -page.max(1), _ => 0 };
            if step == 0 || lines == 0 { let at = random(text.len() + 1); e.file_mut().go(at); e.file_mut().settle(); } else {
                e.key(code(match lines { 1 if random(2) == 0 || page != 1 => KEY_DOWN, -1 if random(2) == 0 || page != 1 => KEY_UP, lines if lines > 0 => KEY_PAGE_DOWN, _ => KEY_PAGE_UP }));
                let row = &rows[(was as isize + lines).clamp(0, rows.len() as isize - 1) as usize];
                let end = if row.goes_on { e.file().buffer.previous(row.end) } else { row.end };
                let wanted = (row.start..=end).filter(|&at| at == end || at == row.start || e.file().character(at) == at).rfind(|&at| cells_of(row.start, at).len() <= column).unwrap();
                assert_eq!(e.file().cursor, wanted, "round {round}, step {step}: {lines} from {before:?}, {cols} by {height}, a tab of {tab}, {text:?}");
            }
            let (screen, _, cursor) = draw(&mut e, cols, height);
            let first = at_row(e.file().first());
            assert_eq!(rows[first].start, e.file().first());
            for y in 0..height - 2 {
                let mut wanted = rows.get(first + y).map_or(Vec::new(), |row| cells_of(row.start, row.end));
                for c in &mut wanted { if c.is_control() { *c = '\u{FFFD}'; } }
                wanted.resize(cols, ' ');
                if rows.get(first + y).is_some_and(|row| row.goes_on) { wanted[cols - 1] = '»'; }
                assert_eq!(screen[1 + y], wanted.iter().collect::<String>(), "round {round}, step {step}, row {y}");
            }
            let own = at_row(e.file().cursor);
            assert_eq!(cursor, Some((cells_of(rows[own].start, e.file().cursor).len().min(cols - 1), 1 + own - first)), "round {round}, step {step}");
            // A press on a cell puts the cursor there, or at the character that has the cell.
            let (x, y) = (random(cols), random(height - 2));
            let row = &rows[(first + y).min(rows.len() - 1)];
            let end = if row.goes_on { e.file().buffer.previous(row.end) } else { row.end };
            e.pointer(x, 1 + y, POINTER_LEFT as u8, 0); e.pointer(x, 1 + y, 0, 0);
            let at = e.file().cursor;
            assert!(at >= row.start && at <= end && cells_of(row.start, at).len() <= x, "round {round}, step {step}");
            assert!(at == end || cells_of(row.start, e.file().buffer.next(at)).len() > x, "round {round}, step {step}");
        }
    }
}

// A line of megabytes is cut into rows in pieces: a key at its end does not go through all of it.
#[test]
fn the_rows_of_a_very_long_line() {
    let mut random = dice(0x0123_4567_89AB_CDEF);
    let text: Vec<u8> = (0..60_000).flat_map(|_| [b"a".as_slice(), b"bc ", "жук".as_bytes(), "🦀".as_bytes(), b"\t"][random(5)].iter().copied()).collect();
    for windowed in [false, true] {
        let mut e = if windowed { Editor::new(OnDisk::new(&text).window(), "ram:a.txt", false) } else { Editor::new(text.clone(), "ram:a.txt", false) };
        e.settings.wrap = true;
        let rows = e.file().rows_from(0, usize::MAX >> 1, 39, 4);
        assert!(rows.windows(2).all(|pair| pair[0].end == pair[1].start && pair[0].goes_on) && rows.last().unwrap().end == text.len());
        assert!(rows.iter().all(|row| e.file().character(row.start) == row.start));
        draw(&mut e, 40, 12);
        for _ in 0..rows.len() - 1 { e.key(code(KEY_DOWN)); }
        assert_eq!(e.file().cursor, rows.last().unwrap().start);
        for row in rows.iter().rev().skip(1) { e.key(code(KEY_UP)); assert_eq!(e.file().cursor, row.start); }
        // From the end of the row above, whichever piece it is in.
        for _ in 0..2000 {
            let (index, count) = (random(rows.len()), random(rows.len()));
            assert_eq!(e.file().row_from(rows[index].start, count as isize - index as isize, 39, 4), rows[count]);
        }
    }
    let disk = OnDisk::new(&[b'a'; 8 << 20]);
    let mut e = Editor::new(disk.window(), "ram:a.json", false);
    e.settings.wrap = true;
    draw(&mut e, 80, 25);
    e.key(code(KEY_END));
    draw(&mut e, 80, 25);
    let started = std::time::Instant::now();
    for _ in 0..100 { typed(&mut e, "b"); draw(&mut e, 80, 25); }
    for _ in 0..50 { e.key(code(KEY_UP)); draw(&mut e, 80, 25); }
    println!("150 keys at the end of 8 MiB in one line: {:?}", started.elapsed());
}

// Both panes show one file, each in rows of its own width and from a row of its own.
#[test]
fn rows_in_two_panes() {
    let text: String = (0..400).map(|word| format!("word{word} ")).collect();
    let mut e = wrapped(text.as_bytes());
    e.key(f(5));
    draw(&mut e, 61, 12);
    e.key(code(KEY_END));
    let (screen, _, cursor) = draw(&mut e, 61, 12);
    // The left pane went to the end, the right one stayed at the start.
    assert_eq!(cursor.unwrap().1, 10);
    assert!(screen[10].contains("word399") && screen[2].chars().skip(31).collect::<String>().starts_with("word0 word1"), "{screen:?}");
    e.key(f(6));
    for _ in 0..12 { e.key(code(KEY_DOWN)); }
    let (screen, _, _) = draw(&mut e, 61, 12);
    let left = |screen: &[String]| screen.iter().map(|row| row.chars().take(30).collect::<String>()).collect::<Vec<_>>();
    let was = left(&screen);
    assert!(was[10].contains("word399") && !screen[2].contains("word0 "));
    // A change above the other pane's first row keeps what that shows.
    typed(&mut e, "x");
    assert_eq!(left(&draw(&mut e, 61, 12).0)[2..11], was[2..11]);
    // Bytes, and back to the row they began in.
    e.key(fmod(4, MOD_SHIFT)); draw(&mut e, 61, 12);
    e.key(fmod(4, MOD_SHIFT)); draw(&mut e, 61, 12);
    assert_eq!(e.file().hex, None);
}

// Columns with the mouse go by the lines, whatever rows these are in.
#[test]
fn columns_and_several_cursors_in_rows() {
    let mut e = wrapped(b"aaaa bbbb cccc dddd eeee ffff\naaaa bbbb cccc dddd eeee ffff\nend");
    draw(&mut e, 20, 10);
    // From the second row of the first line to the second row of the second one.
    e.modifiers = MOD_CTRL;
    e.pointer(0, 2, POINTER_LEFT as u8, 0); e.pointer(4, 4, POINTER_LEFT as u8, 0); e.pointer(4, 4, 0, 0);
    e.modifiers = 0;
    assert_eq!(e.file().spots().iter().map(|spot| spot.range()).collect::<Vec<_>>(), [(50, 54), (20, 24)]);
    typed(&mut e, "E");
    assert_eq!(text(&e), "aaaa bbbb cccc dddd E ffff\naaaa bbbb cccc dddd E ffff\nend");
    let (_, cells, _) = draw(&mut e, 20, 10);
    let standing = Style::new(CLASSIC.panel.bg, CLASSIC.panel.fg);
    assert_eq!([2, 4].map(|y| cells[20 * y + 1].style), [standing; 2]);
    e.key(code(KEY_UP));
    assert_eq!(e.file().spots().iter().map(|spot| spot.cursor).collect::<Vec<_>>(), [28, 1]);
}

// 257-APP-0319: what a file names, as a list to go to one from.
const PARTS: &str = "// fn no() {}\nmod outer {\n    pub fn first(x: usize) -> usize {\n        fn inner() {}\n        let s = \"\nfn not() {}\";\n    }\n\n    impl Thing for Vec<u8> {\n        fn second(&self) {\n        }\n    }\n}\n#[test]\nfn проверка() {\n}\n";

#[test]
fn the_outline_of_a_file() {
    let mut e = Editor::new(PARTS.as_bytes().to_vec(), "ram:a.rs", false);
    let (all, more) = e.file_mut().headings().unwrap();
    assert_eq!(all.iter().map(|one| (one.line, one.level, one.text.as_str())).collect::<Vec<_>>(), [
        (1, 0, "mod outer"), (2, 1, "pub fn first(x: usize) -> usize"), (3, 2, "fn inner() {}"), (8, 1, "impl Thing for Vec<u8>"), (9, 2, "fn second(&self)"), (14, 0, "fn проверка()")]);
    assert!(!more);
    // The one the cursor is in is chosen, and Esc leaves the cursor.
    for _ in 0..10 { e.key(code(KEY_DOWN)); }
    e.key(fmod(8, MOD_CTRL));
    assert!(e.status().ends_with("DIALOG=OUTLINE MENU=0 PLACE=5/6"), "{}", e.status());
    let (screen, _, cursor) = draw(&mut e, 100, 25);
    for text in ["Functions and headings: 6", "     2  mod outer", "     4      fn inner() {}", "    15  fn проверка()"] { assert!(screen_has(&screen, text), "{text}: {screen:#?}"); }
    assert!(cursor.is_some());
    e.key(code(KEY_ESC));
    assert_eq!((e.file().line(), e.status().contains("OUTLINE")), (10, false));
    // Typed letters leave only the lines that have them, in any case; the choice goes to the next one that stays.
    e.key(fmod(8, MOD_CTRL)); typed(&mut e, "F");
    assert!(e.status().contains("PLACE=4/5"), "{}", e.status());
    typed(&mut e, "N ");
    assert!(e.status().contains("PLACE=3/4"), "{}", e.status());
    assert!(screen_has(&draw(&mut e, 100, 25).0, "Functions and headings: 4 of 6"));
    typed(&mut e, "ПРО");
    assert!(e.status().contains("PLACE=1/1"), "{}", e.status());
    e.key(enter());
    assert_eq!((e.file().line(), e.file().cursor), (14, PARTS.find("fn проверка").unwrap()));
    // The cursor goes past the indentation, and nothing found leads nowhere.
    e.key(fmod(8, MOD_CTRL)); typed(&mut e, "second"); e.key(enter());
    assert_eq!(e.file().cursor, PARTS.find("fn second").unwrap());
    e.key(fmod(8, MOD_CTRL)); typed(&mut e, "zz"); e.key(enter());
    assert!(e.status().ends_with("DIALOG=OUTLINE MENU=0 PLACE=0/0"), "{}", e.status());
    draw(&mut e, 100, 25);
    e.key(ctrl('y')); e.key(code(KEY_PAGE_UP)); e.key(code(KEY_DOWN)); e.key(enter());
    assert_eq!(e.file().line(), 2);
}

#[test]
fn an_outline_by_the_mouse() {
    let mut e = Editor::new((0..100).map(|n| format!("# Part {n}\n\ntext\n\n")).collect::<String>().into_bytes(), "ram:a.md", false);
    draw(&mut e, 80, 25);
    e.command(3, 8);
    let (screen, _, _) = draw(&mut e, 80, 25);
    let y = screen.iter().position(|row| row.contains("  Part 0 ")).unwrap();
    let x = screen[y].chars().position(|ch| ch == 'P').unwrap();
    e.pointer(x, y, 0, 2);
    let (screen, _, _) = draw(&mut e, 80, 25);
    assert!(e.status().contains("PLACE=7/100") && screen[y + 6].contains("Part 6 "), "{} {screen:#?}", e.status());
    e.pointer(x, y + 9, POINTER_LEFT as u8, 0); e.pointer(x, y + 9, 0, 0);
    assert_eq!((e.file().line(), e.file().top), (36, 36 - 23 / 4), "{}", e.status());
    // The words at its foot.
    e.command(3, 8);
    let (screen, _, _) = draw(&mut e, 80, 25);
    let y = screen.iter().position(|row| row.contains("Esc: close")).unwrap();
    e.pointer(screen[y].chars().collect::<String>().find("Esc").map(|at| screen[y][..at].chars().count()).unwrap(), y, POINTER_LEFT as u8, 0);
    assert!(!e.status().contains("OUTLINE"));
}

#[test]
fn texts_without_an_outline() {
    for (name, text, says) in [("ram:a.txt", &b"fn a() {}"[..], "not known"), ("ram:a.json", b"{}", "not known"), ("ram:a.rs", b"let a = 1;", "no functions"), ("ram:a.rs", b"fn a() {}\0\0", "Shift+F4")] {
        let mut e = Editor::new(text.to_vec(), name, false);
        e.key(fmod(8, MOD_CTRL));
        assert!(!e.status().contains("OUTLINE"), "{name}");
        assert!(screen_has(&draw(&mut e, 120, 25).0, says), "{name}: {says}");
    }
    // At most so many are listed, which is said.
    let mut e = Editor::new("fn a() {}\n".repeat(outline::MOST + 1).into_bytes(), "ram:a.rs", false);
    e.key(fmod(8, MOD_CTRL));
    assert!(screen_has(&draw(&mut e, 120, 25).0, &format!("{} of {}, and more", outline::MOST, outline::MOST)));
    let mut e = Editor::new("fn a() {}\n".repeat(outline::MOST).into_bytes(), "ram:a.rs", false);
    e.key(fmod(8, MOD_CTRL));
    assert!(screen_has(&draw(&mut e, 120, 25).0, &format!("headings: {} ", outline::MOST)));
}

// 257-APP-0320: what a line names, in the ways programs write it.
#[test]
fn files_named_in_a_line() {
    // The first name for the cursor at `^`.
    let first = |line: &str| { let at = line.find('^').unwrap_or(0); named::named(&line.replacen('^', "", 1), at).into_iter().next().map(|(path, place)| (path, place.unwrap_or((0, 0)))) };
    for (line, path, line_, column) in [
        ("^src/a.rs:10:fn main() {", "src/a.rs", 10, 0),
        ("  --> ^src/x.rs:10:5", "src/x.rs", 10, 5),
        ("^src/x.c:10:5: error: expected ';' before 'b.h:3'", "src/x.c", 10, 5),
        ("src/x.c:10:5: note: in ex^pansion of b.h:3", "expansion", 0, 0),
        ("src/x.c:10:5: note: in expansion of ^b.h:3", "b.h", 3, 0),
        ("^a.cs(12,7): warning CS0168", "a.cs", 12, 7),
        ("^a.ts(12): x", "a.ts", 12, 0),
        ("  File \"tools/^run.py\", line 42, in <module>", "tools/run.py", 42, 0),
        ("  File \"my tools/^run.py\", line 42, in <module>", "my tools/run.py", 42, 0),
        ("^ram:a.txt:3:text", "ram:a.txt", 3, 0),
        ("^ram:12:5:text", "ram", 12, 5),
        ("See [the issue](../issues/^257-x.md).", "../issues/257-x.md", 0, 0),
        ("see `docs/a^.md`, and more", "docs/a.md", 0, 0),
        ("^Makefile", "Makefile", 0, 0),
        ("^a.rs:use core::fmt;", "a.rs:use", 0, 0),
        ("^a.rs:12", "a.rs", 12, 0),
        ("thread 'main' panicked at src/^main.rs:4:5:", "src/main.rs", 4, 5),
        ("«docs/^читай.md:7»", "docs/читай.md", 7, 0),
    ] { assert_eq!(first(line), Some((String::from(path), (line_, column))), "{line}"); }
    // All that a line may mean, and each once.
    let all = |line: &str| named::named(line, 0).into_iter().map(|(path, _)| path).collect::<Vec<_>>();
    assert_eq!(all("a.rs:use core::fmt;"), ["a.rs:use", "a.rs", "a.rs:use core::fmt;", "core::fmt", "core"]);
    assert!(all("+++ b/src/x.rs").contains(&String::from("src/x.rs")));
    assert!(all("My files/a b.txt:12:some text").starts_with(&[String::from("My"), String::from("My files/a b.txt")]));
    assert!(all("").is_empty() && all("  \t ").is_empty());
    assert!(named::named(&"a.b ".repeat(500), 3).len() <= 16);
    // Beside the text, then above it.
    assert_eq!(named::places("data/out/log", "src/a.rs"), ["data/out/log/src/a.rs", "data/out/src/a.rs", "data/src/a.rs", "src/a.rs"]);
    assert_eq!(named::places("ram:out", "../a.rs"), ["ram:a.rs", "../a.rs"]);
    assert_eq!(named::places("data", "ram:a.rs"), ["ram:a.rs"]);
    assert_eq!(named::places("data", "/a.rs"), ["a.rs"]);
    let mut random = dice(0xA0761D6478BD642F);
    let parts = ["a", "/", ":", "12", "(", ")", "\"", ", line ", " ", ".", "--> ", "ж", "b/", ",", "\t", "0"];
    for _ in 0..20_000 {
        let line: String = (0..random(14)).map(|_| parts[random(parts.len())]).collect();
        let at = (0..=line.len()).filter(|&at| line.is_char_boundary(at)).nth(random(line.chars().count() + 1)).unwrap();
        for (path, place) in named::named(&line, at) { assert!(!path.is_empty() && place.is_none_or(|(line, _)| line > 0), "{line}"); }
    }
}

// What the program does with a line's names: `there` are the files on the disk.
fn sought(e: &mut Editor, there: &[&str]) -> Outcome {
    match e.key(fmod(8, MOD_SHIFT)) { Outcome::Seek(places) => e.sought(places, &mut |path| there.contains(&path)), other => other }
}

#[test]
fn a_named_file_is_opened_at_its_line() {
    let list = "src/a.rs:3:  let x\nsrc/b.rs:2:4: error\nno.rs:1:gone\nplain words\n";
    let there = ["data/src/a.rs", "data/src/b.rs"];
    let (a, b) = ("fn one() {}\nfn two() {\n    let x = 1;\n}\n", "first\n    second жук\n");
    let mut e = Editor::new(list.as_bytes().to_vec(), "data/out/list.txt", false);
    draw(&mut e, 100, 25);
    assert_eq!(sought(&mut e, &there), Outcome::Open("data/src/a.rs".into()));
    e.open(a.as_bytes().to_vec(), "data/src/a.rs", false);
    // No character was said: the line's text.
    assert_eq!((e.file().path.as_str(), e.file().line(), e.file().cursor), ("data/src/a.rs", 2, a.find("let").unwrap()));
    // The place kept from last time does not take the cursor away.
    assert!(e.file().placed);
    // In two panes the list stays in sight: the file goes to the other one.
    e.key(fmod(4, 0)); e.key(code(KEY_ESC));
    let mut e = Editor::new(list.as_bytes().to_vec(), "data/out/list.txt", false);
    e.key(f(5)); draw(&mut e, 100, 25);
    assert_eq!(sought(&mut e, &there), Outcome::Open("data/src/a.rs".into()));
    e.open(a.as_bytes().to_vec(), "data/src/a.rs", false);
    let (screen, _, _) = draw(&mut e, 100, 25);
    assert!(screen_has(&screen, "src/b.rs:2:4: error") && screen_has(&screen, "fn two() {"));
    e.key(f(6)); e.key(code(KEY_DOWN));
    assert_eq!(sought(&mut e, &there), Outcome::Open("data/src/b.rs".into()));
    e.open(b.as_bytes().to_vec(), "data/src/b.rs", false);
    assert_eq!((e.file().line(), e.file().cursor), (1, b.find(" second").unwrap()));
    // One that is open is shown, also when the disk does not have it, and the cursor goes to the place.
    e.key(ctrl_code(KEY_HOME)); e.key(f(6));
    assert_eq!(e.file().path, "data/out/list.txt");
    assert_eq!(sought(&mut e, &[]), Outcome::Redraw);
    assert_eq!((e.file().path.as_str(), e.file().line()), ("data/src/b.rs", 1));
    e.key(f(6)); e.key(code(KEY_DOWN));
    assert_eq!(sought(&mut e, &there), Outcome::Redraw);
    assert_eq!(e.file().path, "data/out/list.txt");
    assert!(screen_has(&draw(&mut e, 120, 25).0, "No file named in this line is there"));
    e.key(code(KEY_DOWN)); e.key(code(KEY_DOWN));
    assert_eq!(sought(&mut e, &there), Outcome::Redraw);
    assert!(screen_has(&draw(&mut e, 120, 25).0, "No file is named in this line"));
    // A place past the end, and one past its line's end.
    for (at, cursor) in [("src/a.rs:99", a.len()), ("src/a.rs:1:99", "fn one() {}".len()), ("src/b.rs:2:13", b.find("ук").unwrap())] {
        let (path, text) = if at.contains("a.rs") { ("data/src/a.rs", a) } else { ("data/src/b.rs", b) };
        let mut e = Editor::new(at.as_bytes().to_vec(), "data/x", false);
        assert_eq!(sought(&mut e, &there), Outcome::Open(path.into()));
        e.open(text.as_bytes().to_vec(), path, false);
        assert_eq!(e.file().cursor, cursor, "{at}");
    }
    // What is selected is the name, a text without a name looks in the editor's directory, and bytes name nothing.
    let mut e = Editor::new(b"in src/a.rs here".to_vec(), "", false);
    e.root = "data".into();
    e.file_mut().select(3, 11);
    assert_eq!(sought(&mut e, &there), Outcome::Open("data/src/a.rs".into()));
    let mut e = Editor::new(b"src/a.rs\0".to_vec(), "data/x", false);
    assert_eq!(e.key(fmod(8, MOD_SHIFT)), Outcome::Redraw);
}

#[test]
fn a_line_and_a_character_to_go_to() {
    let text = "one\n  two three\nжук\n".repeat(30);
    let mut e = Editor::new(text.as_bytes().to_vec(), "ram:a.txt", false);
    draw(&mut e, 80, 25);
    for (typed_, line, column) in [("5", 4, 1), ("5:7", 4, 7), ("6:2", 5, 2), (" 6 : 99 ", 5, 4), ("999", 90, 1), ("1:1", 0, 1)] {
        e.key(fmod(8, MOD_ALT)); typed(&mut e, typed_); e.key(enter());
        assert!(e.status().starts_with(&format!("LINE={} COL={column} ", line + 1)), "{typed_}: {}", e.status());
    }
    for typed_ in ["0", "x", "5:", "5:0", ":5", "5:x", ""] {
        e.key(fmod(8, MOD_ALT)); typed(&mut e, typed_); e.key(enter());
        assert!(e.status().starts_with("LINE=1 COL=1 ") && screen_has(&draw(&mut e, 80, 25).0, "A line number, please"), "{typed_}");
    }
}

#[test]
fn words_that_are_looked_up() {
    let all = |text: &str| { let mut found = Vec::new(); spell::words(text.as_bytes(), |at, word| { assert_eq!(&text[at..at + word.len()], word); found.push(String::from(word)); }); found.join(" ") };
    assert_eq!(all("The first line, and (the second) \"one\": don't stop."), "The first line and the second one don't stop");
    assert_eq!(all("Пишется слово — «ещё одно», кое-как, по-русски; и/или нет!"), "Пишется слово ещё одно кое как по русски и или нет");
    // The marks of stress are of the word, the marks of Markdown are not.
    assert_eq!(all("за\u{301}мок _слово_ **word** *одно*"), "за\u{301}мок слово word одно");
    assert_eq!(all("a pre-war Pre-war, pre-1.0 and pre - de"), "a war war and pre de");
    // So are those that make `й` and `ё` of other letters, as a Mac names files.
    assert_eq!(all("мои\u{306} е\u{308}ж"), "мои\u{306} е\u{308}ж");
    // Names of a program and what else is written for one.
    assert_eq!(all("a camelCase and snake_case HTTPServer x86 utf8 mp3 10-го v2 call(it) obj.field a::b $HOME #tag --option -rf key=value .txt `code`"), "a and it");
    assert_eq!(all("see https://example.org/a/b or mail me@example.org or www.example.org at docs/tools/README.md, C:\\dir"), "see or mail or at");
    assert_eq!(all("[the text](docs/tools/README.md) and [another](https://example.org/a_(b)c) (or docs/x)"), "the text and another or");
    assert_eq!(all("файл docs/tools открыт, Ctrl+S сохраняет, <b>жирно</b> и т. д. 5 руб. etc."), "файл открыт Ctrl сохраняет жирно и");
    // What is not a text: bytes that are no characters, and more in a row than anyone reads.
    assert_eq!(all(&"abc,".repeat(100)), "");
    let mut found = 0;
    spell::words(b"one \xFF\xFEtwo three\r\n\r\nfour", |at, word| { found += 1; assert!(matches!((at, word), (0, "one") | (10, "three") | (19, "four")), "{} {}", at, word); });
    assert_eq!(found, 3);
}

fn note(text: &str, path: &str) -> Editor { Editor::new(text.as_bytes().to_vec(), path, false) }
fn speller() -> spell::Speller { spell::Speller::new(include_bytes!("../third_party/spell/ru.words"), include_bytes!("../third_party/spell/en.words")).unwrap() }

#[test]
fn unknown_words_of_a_part_are_those_of_the_whole() {
    let speller = speller();
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n.max(1) as u64) as usize };
    let words = ["слово", "слвоо", "word", "wrod", "опечатака", "teh", "a", "и", "\u{A0}", "—", "qwrtz,", "(малако)"];
    for round in 0..60 {
        let mut line = String::new();
        for _ in 0..random(if round % 10 == 0 { 4000 } else { 60 }) { line += words[random(words.len())]; line += if random(9) == 0 { "" } else { " " }; if random(40) == 0 { line += &"xqz".repeat(random(120)); line.push(' '); } }
        let file = document::Document::new(line.clone().into_bytes(), "a.txt", false);
        let mut whole = Vec::new();
        spell::words(line.as_bytes(), |at, word| if !speller.knows(word) { whole.push((at, at + word.len())); });
        for _ in 0..20 {
            let from = random(line.len() + 1);
            let to = from + random(line.len() - from + 1).min(300);
            let part: Vec<_> = file.unknown(0, from, to, &speller).into_iter().filter(|word| word.0 >= from && word.0 < to).collect();
            let expected: Vec<_> = whole.iter().copied().filter(|word| word.0 >= from && word.0 < to).collect();
            assert_eq!(part, expected, "{}..{} of {:?}", from, to, line);
        }
    }
}

#[test]
fn the_spelling_is_gone_through() {
    let shift_f1 = || fmod(1, MOD_SHIFT);
    let mut e = note("Првиет, мир!\nThis is teh text, and teh end.\nПоследняя строка с ашибкой\n", "ram:a.txt");
    assert_eq!(e.key(shift_f1()), Outcome::Redraw);
    assert!(e.status().contains("DIALOG=SPELLING") && e.status().contains(" WORD=Првиет PLACE=1/"), "{}", e.status());
    assert_eq!(e.file().selection(), Some((0, 12)));
    let (screen, cells, cursor) = draw(&mut e, 80, 25);
    let row = screen.iter().position(|line| line.contains("Not in the dictionaries")).unwrap() + 1;
    // The line it is in, the word marked in it, and what may be put in its place.
    assert!(screen[row].contains("Првиет, мир!"), "{}", screen[row]);
    let x = screen[row].chars().position(|c| c == 'П').unwrap();
    assert_eq!((cells[row * 80 + x].style, cells[row * 80 + x + 6].style), (CLASSIC.error, CLASSIC.dialog));
    assert!(screen[row + 2].contains("Привет") && screen[row + 4].contains("Привет"));
    assert_eq!(cursor.unwrap().1, row + 2);
    assert!(screen_has(&screen, "Enter: change it") && screen_has(&screen, "F2: my word"));
    // Changed for the first one; the next one is asked about.
    e.key(enter());
    assert!(text(&e).starts_with("Привет, мир!\n") && e.status().contains(" WORD=teh PLACE=1/"), "{}", e.status());
    // Written by hand.
    e.key(ctrl('y'));
    typed(&mut e, "a");
    e.key(enter());
    assert!(text(&e).contains("This is a text, and teh end."), "{}", text(&e));
    // The other place of it: chosen with the arrows.
    assert!(e.status().contains(" WORD=teh PLACE=1/"));
    e.key(code(KEY_DOWN));
    let (screen, _, _) = draw(&mut e, 80, 25);
    let row = screen.iter().position(|line| line.contains("Not in the dictionaries")).unwrap() + 3;
    let second = screen[row + 3].trim_matches(|c: char| !c.is_alphabetic()).to_string();
    assert!(screen[row].contains(&second), "{:?}", &screen[row..row + 4]);
    e.key(code(KEY_UP));
    e.key(enter());
    assert!(text(&e).contains("This is a text, and the end."), "{}", text(&e));
    assert!(e.status().contains(" WORD=ашибкой PLACE=1/"), "{}", e.status());
    e.key(enter());
    assert!(text(&e).ends_with("строка с ошибкой\n") && e.status().contains("DIALOG=NONE"));
    assert_eq!((e.notice.as_deref(), e.done), (Some("All words are gone through, 4 changed"), true));
    // Each change is undone by itself.
    e.key(ctrl('u'));
    assert!(text(&e).ends_with("строка с ашибкой\n") && text(&e).contains("the end"));
    e.key(ctrl('u'));
    assert!(text(&e).contains("teh end"));
}

#[test]
fn words_passed_over_and_words_of_ones_own() {
    let mut own = Kept::default();
    let mut e = note("Qwrtz one. Кракозябер два.\nqwrtz and кракозябера, abvgd", "ram:a.txt");
    kept_now(&mut e, 0, &mut own);
    // From the cursor on, and round the text's end.
    e.key(code(KEY_DOWN));
    e.key(fmod(1, MOD_SHIFT));
    assert!(e.status().contains("LINE=2 COL=6 ") && e.status().contains(" WORD=qwrtz "), "{}", e.status());
    e.key(f(7));
    assert!(e.status().contains(" WORD=кракозябера "), "{}", e.status());
    e.key(fmod(1, MOD_SHIFT)); // the key that began it goes on as well
    assert!(e.status().contains(" WORD=abvgd "));
    e.key(f(7));
    assert!(e.status().contains("LINE=1 COL=6 ") && e.status().contains(" WORD=Qwrtz "), "{}", e.status());
    // None like it is asked about again; one of the user's is kept.
    e.key(f(8));
    assert!(e.status().contains(" WORD=Кракозябер "));
    e.key(f(2));
    assert_eq!((e.status().contains("DIALOG=NONE"), e.notice.as_deref()), (true, Some("All words are gone through")));
    kept_now(&mut e, 0, &mut own);
    assert!(settings_of(&own).contains("\nwords = кракозябер\n"), "{}", settings_of(&own));
    // Left with Esc the word stays selected, and is the first one again.
    e.key(fmod(1, MOD_SHIFT));
    assert!(e.status().contains(" WORD=кракозябера "), "{}", e.status());
    e.key(code(KEY_ESC));
    let (start, end) = e.file().selection().unwrap();
    assert_eq!((e.status().contains("DIALOG=NONE"), &text(&e)[start..end]), (true, "кракозябера"));
    e.key(fmod(1, MOD_SHIFT));
    assert!(e.status().contains(" WORD=кракозябера "));
    e.key(code(KEY_ESC));
    // The next editor knows the user's words, not those passed over.
    let mut e = note("Qwrtz КРАКОЗЯБЕР", "ram:b.txt");
    kept_now(&mut e, 0, &mut own);
    e.key(fmod(1, MOD_SHIFT));
    assert!(e.status().contains(" WORD=Qwrtz "));
    e.key(f(7));
    assert!(e.status().contains("DIALOG=NONE"));
}

#[test]
fn the_spelling_round_a_text_with_changes_before_its_beginning() {
    // Changes before the place where it began move that place: nothing is asked about twice, nothing left out.
    let mut e = note("teh teh teh teh", "ram:a.txt");
    e.key(ctrl_code(KEY_RIGHT)); e.key(ctrl_code(KEY_RIGHT));
    let mut asked = 0;
    e.key(fmod(1, MOD_SHIFT));
    while e.status().contains("DIALOG=SPELLING") {
        asked += 1;
        assert!(asked < 9, "{}", text(&e));
        e.key(ctrl('y'));
        typed(&mut e, "qqzzqq");
        e.key(enter());
    }
    assert_eq!((asked, text(&e).as_str()), (4, "qqzzqq qqzzqq qqzzqq qqzzqq"));
    assert!(e.notice.as_deref().unwrap().contains("4 changed"));
}

#[test]
fn the_spelling_of_programs_and_of_markdown() {
    // Of a program its comments.
    let mut e = note("fn maen() {} // a wrod\n/* secnod\n   thrid */ let teh = \"strnig\";\n", "ram:a.rs");
    let mut asked = Vec::new();
    e.key(fmod(1, MOD_SHIFT));
    while e.status().contains("DIALOG=SPELLING") { let (start, end) = e.file().selection().unwrap(); asked.push(text(&e)[start..end].to_string()); e.key(f(7)); }
    assert_eq!(asked, ["wrod", "secnod", "thrid"]);
    // Of Markdown all but code and where links lead.
    let mut e = note("# Zagolvok\n\nTeh `kod vnutri` [ssylko](put/kudato) tekst\n\n```\nkoda blok\n```\n> tsitatka\n", "ram:a.md");
    let mut asked = Vec::new();
    e.key(fmod(1, MOD_SHIFT));
    while e.status().contains("DIALOG=SPELLING") { let (start, end) = e.file().selection().unwrap(); asked.push(text(&e)[start..end].to_string()); e.key(f(7)); }
    assert_eq!(asked, ["Zagolvok", "Teh", "ssylko", "tekst", "tsitatka"]);
}

#[test]
fn unknown_words_are_marked() {
    let marked = |cells: &[Cell], x: usize, y: usize| cells[y * 60 + x].style == spelling::marked(&CLASSIC, cells[y * 60 + x].style) ;
    let mut e = note("Првиет и мир teh\nfine\n", "ram:a.txt");
    e.key(code(KEY_DOWN));
    let (_, cells, _) = draw(&mut e, 60, 12);
    assert!((0..60).all(|x| !marked(&cells, x, 1)));
    // The menu View turns them on.
    let last = commands::named("mark-words").unwrap();
    e.command(last.0, last.1);
    assert!(e.settings.spelling);
    let (_, cells, _) = draw(&mut e, 60, 12);
    let row: String = (0..18).map(|x| if marked(&cells, x, 1) { '#' } else { '.' }).collect();
    assert_eq!(row, "######.......###..");
    // The word that is being written is not judged until it is left.
    typed(&mut e, "wrodd");
    let (_, cells, _) = draw(&mut e, 60, 12);
    assert!((0..60).all(|x| !marked(&cells, x, 2)));
    e.key(code(KEY_LEFT));
    let (_, cells, _) = draw(&mut e, 60, 12);
    assert_eq!((0..60).filter(|&x| marked(&cells, x, 2)).count(), 9);
    e.key(code(KEY_RIGHT));
    typed(&mut e, " ");
    let (_, cells, _) = draw(&mut e, 60, 12);
    assert_eq!((0..60).filter(|&x| marked(&cells, x, 2)).count(), 5);
    // A word cut by the row's end and one that is written over two rows are judged whole.
    e.settings.wrap = true;
    let mut e = note(&format!("{}опечатака\n", "сл ".repeat(18)), "ram:a.txt");
    e.settings.spelling = true;
    e.key(Key(event(KEY_END, 0, MOD_CTRL)));
    let (screen, cells, _) = draw(&mut e, 60, 12);
    assert!(screen[1].contains("опечат") && marked(&cells, 54, 1) && marked(&cells, 58, 1), "{}", screen[1]);
    // In a program what is no comment stays as it is, and the colours of the language are kept, or left off.
    let mut e = note("let wrod = 1; // teh\n\n", "ram:a.rs");
    e.settings.spelling = true;
    e.key(Key(event(KEY_END, 0, MOD_CTRL)));
    let (_, cells, _) = draw(&mut e, 60, 12);
    let row: String = (0..22).map(|x| if marked(&cells, x, 1) { '#' } else { '.' }).collect();
    assert_eq!(row, ".................###..");
    assert_eq!(cells[60].style.fg, 0xFFFFFF);
    assert_eq!(cells[60 + 17].style.fg, 0xAAAAAA);
    e.settings.colours = false;
    let (_, cells, _) = draw(&mut e, 60, 12);
    assert_eq!((cells[60].style, cells[60 + 17].style.fg, marked(&cells, 17, 1)), (CLASSIC.panel, CLASSIC.panel.fg, true));
}

#[test]
fn the_spelling_dialog_by_the_mouse() {
    let mut e = note("teh one, teh two, teh three", "ram:a.txt");
    e.key(fmod(1, MOD_SHIFT));
    let (screen, _, _) = draw(&mut e, 80, 25);
    let place = |screen: &[String], words: &str| { let y = screen.iter().position(|line| line.contains(words)).unwrap(); (screen[y][..screen[y].find(words).unwrap()].chars().count() + 1, y) };
    let title = place(&screen, "Not in the dictionaries").1;
    // A press on one of the list puts it there.
    let (x, y) = (12, title + 5);
    assert!(screen[y].contains("the"), "{}", screen[y]);
    e.pointer(x, y, POINTER_LEFT, 0); e.pointer(x, y, 0, 0);
    assert!(text(&e).starts_with("the one, teh two"), "{}", text(&e));
    let (screen, _, _) = draw(&mut e, 80, 25);
    let (x, y) = place(&screen, "F7: skip");
    e.pointer(x, y, POINTER_LEFT, 0); e.pointer(x, y, 0, 0);
    assert_eq!(e.file().selection(), Some((18, 21)));
    let (screen, _, _) = draw(&mut e, 80, 25);
    let (x, y) = place(&screen, "Esc: close");
    e.pointer(x, y, POINTER_LEFT, 0); e.pointer(x, y, 0, 0);
    assert!(e.status().contains("DIALOG=NONE") && text(&e) == "the one, teh two, teh three");
}

#[test]
fn a_text_that_cannot_be_changed_and_one_without_mistakes() {
    let mut e = Editor::new("teh text".as_bytes().to_vec(), "ram:a.txt", true);
    e.key(fmod(1, MOD_SHIFT));
    assert!(e.status().contains(" WORD=teh "));
    e.key(enter());
    assert_eq!((text(&e).as_str(), e.status().contains("DIALOG=NONE"), e.done), ("teh text", true, false));
    let mut e = note("Всё хорошо.\r\nAll is fine.\r\n", "ram:a.txt");
    e.key(fmod(1, MOD_SHIFT));
    assert_eq!((e.notice.as_deref(), e.done), (Some("All words are gone through"), true));
    let mut e = note("", "ram:a.txt");
    e.key(fmod(1, MOD_SHIFT));
    assert_eq!(e.notice.as_deref(), Some("All words are gone through"));
    // Given up in the middle.
    let mut e = note(&"Всё хорошо.\n".repeat(50), "ram:a.txt");
    e.stop = || true;
    e.key(fmod(1, MOD_SHIFT));
    assert_eq!((e.notice.as_deref(), e.done), (Some("Stopped"), false));
    // The bytes of a file are no words.
    let mut e = note("teh", "ram:a.txt");
    e.key(fmod(4, MOD_SHIFT));
    e.key(fmod(1, MOD_SHIFT));
    assert!(e.status().contains("DIALOG=NONE"));
}

// ---- encodings, line ends and the byte order mark (257-APP-0322) ----

use charset::Charset;
use forms::{Form, PLAIN};

const STORY: &str = "Старый смотритель поднимался на маяк каждый вечер, когда солнце касалось воды.\r\nЛестница была крутая, ступени стёрлись, и он давно знал каждую из них.\r\n\r\nНочью пришёл туман: корабль шёл из-за мыса медленно, 12 узлов. Depth 40 m.\r\n";

/// The bytes of a file with this text.
fn in_charset(text: &str, charset: Charset, mark: bool) -> Vec<u8> {
    let coder = charset.coder();
    let mut bytes = if mark { charset.mark().to_vec() } else { Vec::new() };
    for ch in text.chars() { let (some, len) = coder.bytes(ch).unwrap_or_else(|| panic!("{} lacks {ch:?}", charset.name())); bytes.extend_from_slice(&some[..len]); }
    bytes
}
/// What a save writes.
fn file_of(e: &mut Editor) -> Vec<u8> {
    let mut out = Vec::new();
    e.file_mut().buffer.write(&mut |at, part| { assert_eq!(at, out.len()); out.extend_from_slice(part); Ok(()) }, &mut |_, _| true).unwrap();
    assert_eq!(e.file().buffer.raw().unwrap(), out);
    out
}
fn form(e: &Editor) -> Form { e.file().buffer.form() }
fn plain_or(charset: Charset, mark: bool) -> Form { Form { charset, mark, bytes: false } }

#[test]
fn each_encoding_gives_its_bytes_back() {
    // Every byte of a page, every character of UTF-16 and UTF-8.
    let every: Vec<u8> = (0..=255).collect();
    for charset in [Charset::Windows1251, Charset::Koi8R, Charset::Cp866, Charset::Windows1252] {
        let text = charset.whole(&every).unwrap();
        assert_eq!((text.chars().count(), in_charset(&text, charset, false)), (256, every.clone()), "{charset:?}");
        assert!(charset.coder().bytes('漢').is_none() && charset.coder().bytes('\u{FFFD}').is_none());
        for byte in 0x80..=0xFF { if let Some(ch) = charset.letter(byte) { assert_eq!(charset.coder().bytes(ch), Some(([byte, 0, 0, 0], 1))); } }
    }
    let all: String = ('\0'..=char::MAX).collect();
    for charset in [Charset::Utf8, Charset::Utf16Le, Charset::Utf16Be] { assert_eq!(charset.whole(&in_charset(&all, charset, false)).as_deref(), Some(&all[..]), "{charset:?}"); }
    // Half of a pair, half of a character, the second half first.
    for bad in [&b"a\0b"[..], &[0x3D, 0xD8], &[0x3D, 0xD8, 0x20, 0], &[0x00, 0xDE]] { assert_eq!(Charset::Utf16Le.whole(bad), None, "{bad:?}"); }
    assert_eq!(Charset::Utf8.whole(b"a\xD0"), None);
}

#[test]
fn a_file_in_another_encoding_is_known_by_its_words() {
    let known = |bytes: &[u8]| Buffer::from(bytes.to_vec());
    for charset in charset::ALL.into_iter().filter(|&charset| charset != Charset::Windows1252) {
        for text in [STORY, "Привет, мир! Как дела?", "ГЛАВА ПЕРВАЯ. НАЧАЛО ПУТИ", "а) цена: 120 руб.\nб) срок: 3 дня\n", "int main() { return 0; } // точка входа\n", "Имя;Город;Год\r\nАнна;Псков;1991\r\n"] {
            let buffer = known(&in_charset(text, charset, false));
            assert_eq!((buffer.form(), String::from_utf8(buffer.text()).unwrap()), (plain_or(charset, false), text.into()), "{charset:?} {text}");
            assert!(!buffer.modified());
        }
        // A mark says it, whatever the text; it is not a part of it.
        if charset.mark().is_empty() { continue; }
        for text in ["", "x", "漢字", STORY] { let buffer = known(&in_charset(text, charset, true)); assert_eq!((buffer.form(), buffer.text()), (plain_or(charset, true), text.as_bytes().to_vec()), "{charset:?} {text}"); }
    }
    // What is not clear stays the bytes it is: UTF-8 with damage, Western and Chinese pages, a table of numbers, a program.
    let mut damaged = STORY.as_bytes().to_vec();
    damaged[7] = 0xFF;
    let numbers: Vec<u8> = (0..500u16).flat_map(|n| (n * 37 % 9000).to_le_bytes()).collect();
    for bytes in [&damaged[..], b"", b"plain", b"\xFF", b"caf\xE9 au lait, d\xE9j\xE0 vu, no\xEBl, gar\xE7on, \xEAtre\n", b"Gr\xFC\xDFe aus M\xFCnchen, sch\xF6ne Stra\xDFe, \xC4pfel\n", b"\xC4\xE3\xBA\xC3\xA3\xAC\xCA\xC0\xBD\xE7 \xCE\xD2\xC3\xC7\xBA\xDC\xBA\xC3\n",
                  b"\x7FELF\x02\x01\x01\0\0\0\0\0\xE0\xE1\xE2\xE3", &numbers, b"\x01\x02\xEF\xF0\xE8\xE2\xE5\xF2 \xEC\xE8\xF0"] {
        let buffer = known(bytes);
        assert_eq!((buffer.form(), buffer.text()), (PLAIN, bytes.to_vec()), "{bytes:02X?}");
    }
}

#[test]
fn any_text_in_any_encoding_is_changed_and_saved_in_it() {
    let mut random = dice(0x2570_3220);
    let letters: Vec<char> = "абвгдежзийклмнопрстуфхцчшщъыьэюяАБВЯёЁ abc.,\t\n№".chars().collect();
    for round in 0..600 {
        let (charset, mark) = (charset::ALL[random(6)], random(2) == 0);
        let mark = mark && !charset.mark().is_empty();
        let letters: Vec<char> = letters.iter().copied().filter(|&ch| charset.coder().bytes(ch).is_some()).chain((charset.unit() == 2 || charset == Charset::Utf8).then_some('🦀')).collect();
        let words: Vec<&str> = STORY.split_inclusive([' ', '\n']).collect();
        let start: String = (0..5 + random(60)).map(|_| words[random(words.len())]).collect();
        let bytes = in_charset(&start, charset, mark);
        let mut e = Editor::new(bytes.clone(), "a.txt", false);
        assert_eq!((text(&e), form(&e)), (start.clone(), plain_or(charset, mark)), "round {round}");
        assert_eq!(file_of(&mut e), bytes, "round {round}");
        // Changed at places that are characters, looked at in hex between.
        let mut now: Vec<char> = start.chars().collect();
        for _ in 0..1 + random(6) {
            let (from, count, new) = (random(now.len() + 1), random(20), { let most = 1 + random(20); (0..random(most)).map(|_| letters[random(letters.len())]).collect::<String>() });
            let to = (from + count).min(now.len());
            let at = |index: usize| now[..index].iter().map(|ch| ch.len_utf8()).sum::<usize>();
            let (start, end) = (at(from), at(to));
            e.file_mut().buffer.replace(start, end, new.as_bytes()).unwrap();
            now.splice(from..to, new.chars());
            if random(3) == 0 {
                e.file_mut().move_to(start, false);
                let (before, changed) = (text(&e), e.file().buffer.modified());
                e.key(fmod(4, MOD_SHIFT));
                assert_eq!((e.file().buffer.text(), e.file().hex.is_some(), form(&e)), (in_charset(&before, charset, mark), true, Form { bytes: !plain_or(charset, mark).plain(), ..plain_or(charset, mark) }), "round {round}");
                assert_eq!(e.file().buffer.modified(), changed);
                e.key(fmod(4, MOD_SHIFT));
                assert_eq!((text(&e), e.file().cursor, e.file().hex.is_some(), form(&e)), (before, start, false, plain_or(charset, mark)), "round {round}");
                assert_eq!(e.file().buffer.modified(), changed);
            }
        }
        let now: String = now.into_iter().collect();
        assert_eq!((text(&e), file_of(&mut e)), (now.clone(), in_charset(&now, charset, mark)), "round {round}");
        check_lines(&e.file().buffer);
        while e.file().buffer.undoable(false) { e.key(ctrl('u')); }
        assert_eq!((text(&e), file_of(&mut e), e.file().buffer.modified()), (start, bytes, false), "round {round}");
        while e.file().buffer.undoable(true) { e.key(ctrl('y')); }
        assert_eq!((text(&e), form(&e)), (now, plain_or(charset, mark)), "round {round}");
    }
}

#[test]
fn bytes_of_an_encoded_file_changed_in_hex() {
    let mut e = Editor::new(in_charset("Смотритель поднимался на маяк.\n", Charset::Windows1251, false), "a.txt", false);
    draw(&mut e, 80, 25);
    e.file_mut().move_to("Смотр".len(), false);
    e.key(fmod(4, MOD_SHIFT));
    assert_eq!((e.file().cursor, e.file().buffer.len(), e.file().buffer.modified()), (5, 31, false));
    // Its letters stand at the right.
    let (screen, ..) = draw(&mut e, 100, 25);
    assert!(screen[1].contains("D1 EC EE F2") && screen[1].contains("Смотритель·подни") || screen[1].contains("Смотритель подни"), "{}", screen[1]);
    typed(&mut e, "c8");
    // Among the letters one typed is the byte it has there.
    e.key(code(KEY_TAB));
    typed(&mut e, "Т漢");
    assert_eq!((told(&e), e.file().cursor), ("There is no “漢” in Windows-1251", 7));
    e.key(fmod(4, MOD_SHIFT));
    assert_eq!((text(&e), form(&e), e.file().buffer.modified()), ("СмотрИТель поднимался на маяк.\n".into(), plain_or(Charset::Windows1251, false), true));
    // The steps are taken back one after another, each with its view.
    e.key(ctrl('u'));
    e.key(ctrl('u'));
    assert!(e.file().hex.is_some() && form(&e).bytes);
    e.key(ctrl('u'));
    e.key(ctrl('u'));
    assert_eq!((text(&e), e.file().hex.is_some(), e.file().buffer.modified()), ("Смотритель поднимался на маяк.\n".into(), false, false));
    e.key(ctrl('y'));
    assert!(e.file().hex.is_some());
    // Two bytes to a character: without one of them it is no text any more, and its bytes are what is shown.
    let mut e = Editor::new(in_charset("Туман над морем.\n", Charset::Utf16Le, true), "a.txt", false);
    draw(&mut e, 80, 25);
    e.key(fmod(4, MOD_SHIFT));
    assert_eq!(e.file().buffer.bytes(0, 4), [0xFF, 0xFE, 0x22, 0x04]);
    e.key(code(KEY_DELETE));
    let left = e.file().buffer.text();
    e.key(fmod(4, MOD_SHIFT));
    assert_eq!((e.file().buffer.text(), form(&e), e.file().hex.is_some()), (left, PLAIN, false));
    assert_eq!(e.notice.as_deref(), Some("These bytes are no longer UTF-16 LE with a BOM: they are shown as they are"));
    e.key(ctrl('u'));
    assert!(e.file().hex.is_some() && form(&e).bytes);
    // A read-only file is looked at too.
    let mut e = Editor::new(in_charset(STORY, Charset::Cp866, false), "a.txt", true);
    e.key(fmod(4, MOD_SHIFT));
    assert_eq!(e.file().buffer.len(), STORY.chars().count());
    e.key(fmod(4, MOD_SHIFT));
    assert_eq!((text(&e), e.file().buffer.modified()), (STORY.into(), false));
}

#[test]
fn a_table_of_the_old_days_is_known_by_its_few_words() {
    let line = |left: char, across: char, right: char| format!("{left}{}{right}\r\n", String::from(across).repeat(60));
    let text = line('╔', '═', '╗') + "║ Наименование           │ Цена      │ Остаток             ║\r\n" + &line('╟', '─', '╢') + "║ Гвозди                 │ 12        │ 400                 ║\r\n"
        + &(line('╟', '─', '╢') + "║                        │           │                     ║\r\n").repeat(10) + &line('╚', '═', '╝');
    for charset in [Charset::Cp866, Charset::Koi8R] {
        let bytes = in_charset(&text, charset, false);
        let mut e = Editor::new(bytes.clone(), "a.txt", false);
        assert_eq!((form(&e), self::text(&e) == text), (plain_or(charset, false), true), "{charset:?}");
        assert_eq!(file_of(&mut e), bytes);
    }
}

fn encoding(e: &mut Editor, down: usize) -> Vec<String> {
    chosen(e, "Encoding");
    assert!(e.status().contains("DIALOG=ENCODING"), "{}", e.status());
    e.key(code(KEY_HOME));
    for _ in 0..down { e.key(code(KEY_DOWN)); }
    draw(e, 100, 30).0
}
fn told(e: &Editor) -> &str { e.notice.as_deref().unwrap_or("") }

#[test]
fn an_encoding_is_chosen_by_what_the_text_looks_like() {
    // Too short to be sure of: it is opened as bytes of UTF-8 with damage.
    let bytes = in_charset("ab\nЯ + 1\n", Charset::Cp866, false);
    let mut e = Editor::new(bytes.clone(), "a.txt", false);
    assert_eq!((form(&e), &e.file().buffer.text()), (PLAIN, &bytes));
    let screen = encoding(&mut e, 5);
    // The line with the letter, as each encoding has it.
    for row in ["*  UTF-8         \u{FFFD} + 1", "   Windows-1251  џ + 1", "   KOI8-R        ÷ + 1", "   CP866         Я + 1"] { assert!(screen_has(&screen, row), "{row}: {screen:#?}"); }
    e.key(enter());
    assert_eq!((text(&e), form(&e), e.file().buffer.modified(), told(&e)), ("ab\nЯ + 1\n".into(), plain_or(Charset::Cp866, false), false, "Read as CP866; Ctrl+U takes it back"));
    assert!(e.status().contains(" CHARSET=CP866") && draw(&mut e, 80, 25).0[0].contains("CP866 LF"), "{}", e.status());
    assert_eq!(file_of(&mut e), bytes);
    // Another one after it, and the first again: the bytes are the same all along.
    encoding(&mut e, 3);
    e.key(enter());
    assert_eq!((text(&e), form(&e), e.file().buffer.modified()), ("ab\nџ + 1\n".into(), plain_or(Charset::Windows1251, false), false));
    encoding(&mut e, 0);
    e.key(enter());
    assert_eq!((e.file().buffer.text(), form(&e)), (bytes.clone(), PLAIN));
    encoding(&mut e, 0);
    e.key(enter());
    assert_eq!(told(&e), "It is read as UTF-8 already");
    e.key(ctrl('u'));
    e.key(ctrl('u'));
    assert_eq!((text(&e), form(&e), e.file().buffer.modified()), ("ab\nЯ + 1\n".into(), plain_or(Charset::Cp866, false), false));
    // Nine bytes are not pairs.
    encoding(&mut e, 1);
    e.key(enter());
    assert_eq!((told(&e), form(&e)), ("It is not in UTF-16 LE: some of its bytes are no characters there", plain_or(Charset::Cp866, false)));
    // What was typed is read with the rest.
    typed(&mut e, "Ю");
    encoding(&mut e, 3);
    e.key(enter());
    assert!(text(&e).contains('ћ') && e.file().buffer.modified(), "{}", text(&e));
    // Esc leaves it; a click on a row reads it so.
    encoding(&mut e, 4);
    e.key(code(KEY_ESC));
    assert!(e.status().contains("DIALOG=NONE") && form(&e).charset == Charset::Windows1251);
    let screen = encoding(&mut e, 0);
    let row = screen.iter().position(|line| line.contains(" CP866 ")).unwrap();
    e.pointer(50, row, POINTER_LEFT as u8, 0);
    assert_eq!(form(&e).charset, Charset::Cp866);
}

#[test]
fn a_text_is_saved_in_another_encoding() {
    let start = "Смотритель поднимался на маяк.\nТуман — и «Колокол».\n";
    let mut e = Editor::new(start.as_bytes().to_vec(), "a.txt", false);
    draw(&mut e, 80, 25);
    let mut into = |e: &mut Editor, down: usize, key: Key| { encoding(e, down); e.key(key); (e.file().buffer.modified(), told(e).to_string()) };
    assert_eq!(into(&mut e, 3, f(2)), (true, "F2 saves it as Windows-1251".into()));
    assert_eq!((text(&e), file_of(&mut e)), (start.into(), in_charset(start, Charset::Windows1251, false)));
    assert_eq!(e.key(f(2)), Outcome::Save("a.txt".into()));
    e.saved("a.txt", Ok(10));
    // UTF-16 with its mark, and without.
    assert_eq!(into(&mut e, 1, f(2)), (true, "F2 saves it as UTF-16 LE with a BOM".into()));
    assert_eq!(file_of(&mut e), in_charset(start, Charset::Utf16Le, true));
    assert!(encoding(&mut e, 1).iter().any(|line| line.contains("*+ UTF-16 LE")));
    e.key(code(KEY_ESC));
    assert_eq!(into(&mut e, 0, f(3)), (true, "F2 saves it as UTF-16 LE".into()));
    assert_eq!(file_of(&mut e), in_charset(start, Charset::Utf16Le, false));
    assert_eq!(into(&mut e, 0, f(2)).1, "F2 saves it as UTF-8");
    assert_eq!(into(&mut e, 0, f(3)).1, "F2 saves it as UTF-8 with a BOM");
    assert_eq!(file_of(&mut e), in_charset(start, Charset::Utf8, true));
    assert!(draw(&mut e, 80, 25).0[0].contains("UTF-8 BOM LF"));
    assert_eq!(into(&mut e, 0, f(2)).1, "It is saved as UTF-8 with a BOM already");
    // Each of them is a step of undo; the saved one is not modified.
    for _ in 0..4 { e.key(ctrl('u')); }
    assert_eq!((form(&e), e.file().buffer.modified()), (plain_or(Charset::Windows1251, false), false));
    assert_eq!(into(&mut e, 0, f(3)).1, "There is no BOM in Windows-1251");
    // Among bytes and in a file that cannot be changed it is refused.
    e.key(fmod(4, MOD_SHIFT));
    assert_eq!(into(&mut e, 5, f(2)).1, "This is done in the text: Shift+F4 shows it");
    let mut e = Editor::new(b"abc\n".to_vec(), "a.txt", true);
    assert_eq!(into(&mut e, 5, f(2)).0, false);
    assert_eq!(form(&e), PLAIN);
}

#[test]
fn characters_that_an_encoding_lacks_are_asked_about() {
    let start = "Смотритель поднимался на маяк.\nТуман — и «Колокол».\n";
    let mut e = Editor::new(start.as_bytes().to_vec(), "a.txt", false);
    draw(&mut e, 80, 25);
    encoding(&mut e, 5);
    e.key(f(2));
    assert_eq!(told(&e), "CP866 lacks 3 of its characters, the first in line 2");
    // F2 does not lose them.
    assert_eq!(e.key(f(2)), Outcome::Redraw);
    let (screen, ..) = draw(&mut e, 80, 25);
    assert!(e.status().contains("DIALOG=LACKING") && screen_has(&screen, "Line 2 has “—” (U+2014), and 2 more.") && screen_has(&screen, "There is no such thing in CP866."), "{screen:#?}");
    e.key(code(KEY_RIGHT));
    e.key(enter());
    assert_eq!((e.file().cursor, e.status().contains("DIALOG=NONE")), (start.find('—').unwrap(), true));
    // The bytes cannot be shown either.
    e.key(fmod(4, MOD_SHIFT));
    assert!(e.file().hex.is_none() && told(&e).contains("lacks"), "{}", told(&e));
    e.key(f(2));
    e.key(code(KEY_ESC));
    assert_eq!((form(&e).charset, e.status().contains("DIALOG=NONE")), (Charset::Cp866, true));
    // Asked at the end too, and saved in UTF-8 before it.
    typed(&mut e, "x");
    e.key(f(10));
    assert!(e.status().contains("DIALOG=UNSAVED"), "{}", e.status());
    assert_eq!(e.key(enter()), Outcome::Redraw);
    assert!(e.status().contains("DIALOG=LACKING"));
    assert_eq!(e.key(enter()), Outcome::Save("a.txt".into()));
    assert_eq!((form(&e), file_of(&mut e)), (PLAIN, start.replace('—', "x—").into_bytes()));
    assert_eq!(e.saved("a.txt", Ok(10)), Outcome::Quit);
    // A byte that is no character is lacked by all.
    let mut e = Editor::new(b"ab\xFFc\n".to_vec(), "a.txt", false);
    encoding(&mut e, 1);
    e.key(f(2));
    e.key(f(2));
    assert!(screen_has(&draw(&mut e, 80, 25).0, "Line 1 has a byte that is no character."));
}

#[test]
fn line_ends_are_turned() {
    let mut e = Editor::new(b"one\r\ntwo\nthree\r\nfour".to_vec(), "a.txt", false);
    draw(&mut e, 80, 25);
    e.file_mut().move_to(6, false);
    chosen(&mut e, "Line ends");
    assert_eq!((text(&e).as_str(), e.file().cursor, told(&e)), ("one\ntwo\nthree\nfour", 5, "2 lines changed to LF"));
    chosen(&mut e, "Line ends");
    assert_eq!((text(&e).as_str(), told(&e)), ("one\r\ntwo\r\nthree\r\nfour", "3 lines changed to CRLF"));
    e.key(ctrl('u'));
    e.key(ctrl('u'));
    assert_eq!((text(&e).as_str(), e.file().buffer.modified()), ("one\r\ntwo\nthree\r\nfour", false));
    let mut e = Editor::new(b"one".to_vec(), "a.txt", false);
    draw(&mut e, 80, 25);
    chosen(&mut e, "Line ends");
    assert_eq!((text(&e).as_str(), told(&e)), ("one", "There is one line, without an end"));
    // Any text: as a plain list of lines has it.
    let mut random = dice(0x2570_3221);
    for round in 0..300 {
        let start: Vec<u8> = (0..random(60)).map(|_| b"a\r\n\n\r\nb"[random(7)]).collect();
        let mut e = Editor::new(Buffer::new(start.clone()), "a.txt", false);
        let crlf = !start.split(|&b| b == b'\n').next().unwrap().ends_with(b"\r") || !start.contains(&b'\n');
        let mut lines: Vec<Vec<u8>> = start.split(|&b| b == b'\n').map(<[u8]>::to_vec).collect();
        let last = lines.pop().unwrap();
        let wanted: Vec<u8> = lines.into_iter().flat_map(|mut line| { if line.last() == Some(&b'\r') { line.pop(); } line.extend_from_slice(if crlf { b"\r\n" } else { b"\n" }); line }).chain(last).collect();
        e.file_mut().turn_ends().unwrap();
        assert_eq!(e.file().buffer.text(), wanted, "{round}: {start:?}");
        check_lines(&e.file().buffer);
    }
}

#[test]
fn files_in_other_encodings_are_searched_and_kept_as_they_are() {
    let mut disk = tree(&[("d/a.txt", "маяк\n")]);
    disk.files.push(("d/b.txt".into(), in_charset(STORY, Charset::Windows1251, false)));
    disk.files.push(("d/c.txt".into(), in_charset(STORY, Charset::Utf16Le, true)));
    disk.files.push(("d/d.bin".into(), b"\x01\0\xD0\xBC\xD0\xB0\xD1\x8F\xD0\xBA".to_vec()));
    let found = searched(&mut disk, query("маяк", false), "", "d");
    assert_eq!(places(&found).iter().map(|place| &place[..9]).collect::<Vec<_>>(), ["d/a.txt:1", "d/b.txt:1", "d/c.txt:1"]);
    assert_eq!(found.told(), "3 lines in 3 of 3 files; 1 not text");
    // A text not saved comes back with its encoding.
    let bytes = in_charset(STORY, Charset::Windows1251, false);
    let mut own = Kept::default();
    let mut e = run(&bytes, "data/a.txt", 1);
    kept_now(&mut e, 0, &mut own);
    e.file_mut().move_to(0, false);
    typed(&mut e, "Ю");
    encoding(&mut e, 5);
    e.key(f(2));
    for now in [1000, 5000, 9000, 13_000, 20_000] { for _ in 0..50 { kept_now(&mut e, now, &mut own); } }
    assert_eq!(own.files.len(), 1);
    let mut e = run(&bytes, "data/a.txt", 2);
    own.fresh = false;
    for _ in 0..3 { kept_now(&mut e, 0, &mut own); }
    assert!(dialog_of(&e).contains("KEPT"), "{}", e.status());
    e.key(enter());
    kept_now(&mut e, 10, &mut own);
    assert_eq!((form(&e), file_of(&mut e)), (plain_or(Charset::Cp866, false), in_charset(&("Ю".to_string() + STORY), Charset::Cp866, false)));
    e.key(ctrl('u'));
    assert_eq!((form(&e), file_of(&mut e), e.file().buffer.modified()), (plain_or(Charset::Windows1251, false), bytes, false));
}

#[test]
fn a_file_that_changed_its_encoding_is_read_again() {
    let mut disk = Others::default();
    let (one, two) = (in_charset(STORY, Charset::Windows1251, false), in_charset(STORY, Charset::Koi8R, false));
    let mut e = Editor::new(one.clone(), "a.txt", false);
    disk.write("a.txt", &one);
    disk.settle(&mut e, 0);
    e.file_mut().move_to(STORY.find("Ночью").unwrap(), false);
    let at = e.file().cursor;
    disk.write("a.txt", &two);
    disk.settle(&mut e, 5000);
    assert_eq!((text(&e), form(&e), e.file().cursor, e.file().buffer.modified()), (STORY.into(), plain_or(Charset::Koi8R, false), at, false));
    // Among its bytes, those of the new one.
    e.key(fmod(4, MOD_SHIFT));
    disk.write("a.txt", &one);
    disk.settle(&mut e, 10_000);
    assert_eq!((e.file().buffer.text(), form(&e), e.file().hex.is_some()), (one, Form { charset: Charset::Windows1251, mark: false, bytes: true }, true));
    e.key(fmod(4, MOD_SHIFT));
    assert_eq!((text(&e), e.file().buffer.modified()), (STORY.into(), false));
}

#[test]
fn a_marked_text_with_broken_bytes_is_saved_as_it_was() {
    let file = b"\xEF\xBB\xBFone \xFF\xD0 two\r\n".to_vec();
    let mut e = Editor::new(file.clone(), "a.txt", false);
    assert_eq!((form(&e).name(), file_of(&mut e)), (String::from("UTF-8 with a BOM"), file.clone()));
    typed(&mut e, "Ж");
    assert_eq!((file_of(&mut e), e.file().buffer.lacking()), ([&file[..3], "Ж".as_bytes(), &file[3..]].concat(), None));
    // The bytes and the text again, and a mark taken away.
    e.key(fmod(4, MOD_SHIFT));
    e.key(fmod(4, MOD_SHIFT));
    e.file_mut().write_as(PLAIN).unwrap();
    assert_eq!(file_of(&mut e), ["Ж".as_bytes(), &file[3..]].concat());
}

#[test]
fn a_closed_window_asks_about_what_is_not_saved() {
    // Nothing to ask about: it ends, whatever is open.
    let open = |keys: &[Key]| { let mut e = Editor::new(b"one two\n".to_vec(), "data/a.txt", false); for &key in keys { e.key(key); } e };
    for keys in [&[][..], &[f(7)], &[f(9)], &[f(1)], &[f(4)], &[ctrl('r')], &[fmod(8, MOD_SHIFT)]] { assert_eq!(open(keys).closes(), Outcome::Quit); }
    // Changed: the question F10 asks, once, over whatever was open, and the answers it has there.
    for keys in [&[][..], &[f(7)], &[f(9)], &[f(8)], &[fmod(2, MOD_SHIFT)]] {
        let asked = || { let mut e = open(&[]); typed(&mut e, "x"); for &key in keys { e.key(key); } assert_eq!((e.closes(), e.waits(), dialog_of(&e)), (Outcome::Redraw, true, String::from("UNSAVED"))); e };
        let mut e = asked();
        assert_eq!((e.key(enter()), e.saved("data/a.txt", Ok(9))), (Outcome::Save(String::from("data/a.txt")), Outcome::Quit));
        let mut e = asked();
        e.key(code(KEY_RIGHT));
        // Closed again while it asks: the same question, the answer chosen stays.
        assert_eq!((e.closes(), e.key(enter())), (Outcome::Redraw, Outcome::Quit));
        let mut e = asked();
        assert_eq!((e.key(code(KEY_ESC)), e.waits(), text(&e).as_str()), (Outcome::Redraw, false, "xone two\n"));
        // A save that failed keeps it open.
        let mut e = asked();
        e.key(enter());
        assert_eq!((e.saved("data/a.txt", Err(String::from("the disk is full"))), e.waits()), (Outcome::Redraw, false));
    }
    // A macro that plays is ended.
    let mut e = open(&[ctrl('r'), chr('x'), ctrl('r'), ctrl('e')]);
    assert!(e.playing());
    assert_eq!((e.closes(), e.playing(), dialog_of(&e)), (Outcome::Redraw, false, String::from("UNSAVED")));
}
