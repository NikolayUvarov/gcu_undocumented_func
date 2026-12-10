//! Host tests of the VT100/xterm emulator (libmind/src/vt.rs, 265-APP-0167): sequences to cells, cursor and replies,
//! keys to bytes, bounds, and screens recorded from programs on a Linux host. The fuzz target is vt_fuzz_host.rs.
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
#[path = "../libmind/src/vt.rs"]
mod vt;
use abi::*;
use keys::{event, Key};
use tui::{Cell, Grid, Style};
use vt::{Vt, OSC_MAX, REPLY_MAX, SCROLLBACK, TAIL, XTERM};

const FG: u32 = XTERM[7];
const BG: u32 = XTERM[0];

fn vt(cols: usize, rows: usize, bytes: &[u8]) -> Vt { let mut t = Vt::new(cols, rows); t.feed(bytes); t }
fn trimmed(t: &Vt, y: usize) -> String { t.text(y).trim_end().to_string() }
fn screen(t: &Vt) -> Vec<String> { (0..t.rows()).map(|y| trimmed(t, y)).collect() }
fn k(code: u16, mods: u8) -> Key { Key(event(code, 0, mods)) }
fn c(ch: char, mods: u8) -> Key { Key(event(0, ch as u32, mods)) }
fn sent(t: &Vt, key: Key) -> Vec<u8> { t.key(key).as_slice().to_vec() }

#[test]
fn text_moves_the_cursor_and_wraps_after_the_last_column() {
    let mut t = vt(5, 3, b"hello");
    assert_eq!(trimmed(&t, 0), "hello");
    assert_eq!(t.cursor(), Some((4, 0)), "the cursor stays on the last column until the next character");
    t.feed(b"!");
    assert_eq!(screen(&t), ["hello", "!", ""]);
    assert_eq!(t.cursor(), Some((1, 1)));
    t.feed(b"\r\nab\x08c");
    assert_eq!(trimmed(&t, 2), "ac");
}

#[test]
fn the_last_column_with_autowrap_off_is_written_over() {
    let t = vt(4, 2, b"\x1b[?7labcdef");
    assert_eq!(screen(&t), ["abcf", ""]);
    let t = vt(4, 2, b"abcd\r\n");
    assert_eq!(screen(&t), ["abcd", ""], "CR LF after a full line makes no empty line");
    assert_eq!(t.cursor(), Some((0, 1)));
}

#[test]
fn cursor_moves_and_erasing() {
    let mut t = vt(10, 4, b"0123456789\r\nabcdefghij\r\nABCDEFGHIJ");
    t.feed(b"\x1b[2;4H\x1b[K");
    assert_eq!(screen(&t), ["0123456789", "abc", "ABCDEFGHIJ", ""]);
    t.feed(b"\x1b[1;5H\x1b[1K");
    assert_eq!(trimmed(&t, 0), "     56789");
    t.feed(b"\x1b[3;3H\x1b[J");
    assert_eq!(screen(&t), ["     56789", "abc", "AB", ""]);
    t.feed(b"\x1b[2J\x1b[HX\x1b[3BY\x1b[10CZ\x1b[2AW\x1b[3DV");
    assert_eq!(screen(&t), ["X", "      V  W", "", " Y       Z"]);
    assert_eq!(t.cell(9, 3).ch, 'Z');
    assert_eq!(t.cell(9, 1).ch, 'W');
    assert_eq!(t.cell(6, 1).ch, 'V');
    t.feed(b"\x1b[G\x1b[5`Q\x1b[d\x1b[2eR");
    assert_eq!(t.cell(4, 1).ch, 'Q');
    assert_eq!(t.cell(5, 2).ch, 'R');
}

#[test]
fn erasing_takes_the_pens_background() {
    let t = vt(4, 1, b"abcd\x1b[44m\x1b[2K");
    assert_eq!(t.cell(0, 0), Cell { ch: ' ', style: Style::new(FG, XTERM[4]) });
}

#[test]
fn colours_sgr() {
    let t = vt(20, 1, b"\x1b[31ma\x1b[1mb\x1b[0;42mc\x1b[38;5;196md\x1b[38;2;1;2;3me\x1b[38:2::4:5:6mf\x1b[38:5:21mg\x1b[48;5;232mh\x1b[0;7mi\x1b[27;94;103mj\x1b[mk");
    let s = |x| t.cell(x, 0).style;
    assert_eq!(s(0), Style::new(XTERM[1], BG));
    assert_eq!(s(1), Style::new(XTERM[9], BG), "bold makes the 8 colours bright");
    assert_eq!(s(2), Style::new(FG, XTERM[2]));
    assert_eq!(s(3).fg, 0xff0000, "colour 196 of the cube");
    assert_eq!(s(4).fg, 0x010203);
    assert_eq!(s(5).fg, 0x040506, "the colon form with a colour space");
    assert_eq!(s(6).fg, 0x0000ff);
    assert_eq!(s(7).bg, 0x080808, "the first grey");
    assert_eq!(s(8), Style::new(BG, FG), "reverse");
    assert_eq!(s(9), Style::new(XTERM[12], XTERM[11]));
    assert_eq!(s(10), Style::new(FG, BG));
}

#[test]
fn a_truncated_extended_colour_takes_the_rest() {
    let t = vt(4, 1, b"\x1b[31;38;5mx");
    assert_eq!(t.cell(0, 0).style.fg, XTERM[1]);
}

#[test]
fn the_scroll_region_scrolls_alone() {
    let mut t = vt(3, 5, b"a\r\nb\r\nc\r\nd\r\ne");
    t.feed(b"\x1b[2;4r");
    assert_eq!(t.cursor(), Some((0, 0)), "DECSTBM homes the cursor");
    t.feed(b"\x1b[4;1H\nX");
    assert_eq!(screen(&t), ["a", "c", "d", "X", "e"]);
    assert_eq!(t.history_len(), 0, "a region below the top keeps no scrollback");
    t.feed(b"\x1b[2;1H\x1bMY");
    assert_eq!(screen(&t), ["a", "Y", "c", "d", "e"]);
    t.feed(b"\x1b[?6h\x1b[1;1HO\x1b[10;1HP");
    assert_eq!(screen(&t), ["a", "O", "c", "P", "e"], "origin mode counts from the region and stays in it");
    t.feed(b"\x1b[6n");
    assert_eq!(t.take_replies(), b"\x1b[3;2R");
}

#[test]
fn lines_off_the_top_go_to_the_scrollback() {
    let mut t = vt(4, 2, b"one\r\ntwo\r\nthree\r\nfour");
    assert_eq!(screen(&t), ["e", "four"]);
    assert_eq!(t.history_len(), 3);
    assert_eq!(t.row(3, 0).iter().map(|c| c.ch).collect::<String>(), "one");
    assert_eq!(t.row(1, 0).iter().map(|c| c.ch).collect::<String>(), "thre", "the wrapped line's first part");
    t.feed(b"\x1b[3J");
    assert_eq!(t.history_len(), 0);
    let mut many = Vt::new(2, 1);
    for _ in 0..SCROLLBACK + 50 { many.feed(b"x\n"); }
    assert_eq!(many.history_len(), SCROLLBACK, "the scrollback is bounded");
}

#[test]
fn the_alternate_screen_and_back() {
    let mut t = vt(5, 2, b"main\x1b[2;3H");
    t.feed(b"\x1b[?1049h");
    assert_eq!(screen(&t), ["", ""], "1049 clears the alternate screen");
    assert!(t.alternate());
    t.feed(b"\x1b[Hvi\r\n1\r\n2\r\n3");
    assert_eq!(t.history_len(), 0, "the alternate screen keeps no scrollback");
    t.feed(b"\x1b[?1049l");
    assert!(!t.alternate());
    assert_eq!(screen(&t), ["main", ""]);
    assert_eq!(t.cursor(), Some((2, 1)), "1049 restores the cursor");
    t.feed(b"\x1b[?47hX\x1b[?47l");
    assert_eq!(screen(&t), ["main", ""]);
    t.feed(b"\x1b[?47h");
    assert_eq!(trimmed(&t, 1), "3 X", "47 switches without clearing");
}

#[test]
fn inserting_and_deleting_cells_and_lines() {
    let mut t = vt(6, 4, b"abcdef\r\nghijkl\r\nmnopqr\r\nstuvwx");
    t.feed(b"\x1b[1;3H\x1b[2@");
    assert_eq!(trimmed(&t, 0), "ab  cd");
    t.feed(b"\x1b[3P");
    assert_eq!(trimmed(&t, 0), "abd");
    t.feed(b"\x1b[2;2H\x1b[L");
    assert_eq!(screen(&t), ["abd", "", "ghijkl", "mnopqr"]);
    assert_eq!(t.cursor(), Some((0, 1)));
    t.feed(b"\x1b[2M");
    assert_eq!(screen(&t), ["abd", "mnopqr", "", ""]);
    t.feed(b"\x1b[2;2H\x1b[3X");
    assert_eq!(trimmed(&t, 1), "m   qr");
    t.feed(b"\x1b[4h\x1b[2;1HZ\x1b[4l");
    assert_eq!(trimmed(&t, 1), "Zm   q", "insert mode");
    t.feed(b"\x1b[1;1HA\x1b[3b");
    assert_eq!(trimmed(&t, 0), "AAAA", "REP repeats the last character");
    t.feed(b"\x1b[S");
    assert_eq!(trimmed(&t, 0), "Zm   q");
    t.feed(b"\x1b[T");
    assert_eq!(trimmed(&t, 0), "");
}

#[test]
fn tab_stops() {
    let mut t = vt(20, 1, b"a\tb");
    assert_eq!(t.cell(8, 0).ch, 'b');
    t.feed(b"\x1b[3g\r\x1b[4C\x1bH\rc\td\te");
    assert_eq!(trimmed(&t, 0), format!("c   d   b{}e", " ".repeat(10)), "one stop at 4, then the last column");
    t.feed(b"\x1b[ZX");
    assert_eq!(t.cell(4, 0).ch, 'X');
}

#[test]
fn line_drawing_and_shifts() {
    let t = vt(6, 2, b"\x1b(0lqqk\x1b(B\r\n\x1b)0a\x0eqx\x0fq");
    assert_eq!(screen(&t), ["┌──┐", "a─│q"]);
    let t = vt(4, 1, b"\x1b(A#1");
    assert_eq!(trimmed(&t, 0), "£1");
}

#[test]
fn utf8_in_any_pieces_and_bad_bytes() {
    let text = "Привет, 世界 ✓".as_bytes();
    let whole = vt(20, 1, text);
    let mut pieces = Vt::new(20, 1);
    for b in text { pieces.feed(&[*b]); }
    assert_eq!(whole.text(0), pieces.text(0));
    assert_eq!(trimmed(&whole, 0), "Привет, 世界 ✓");
    assert_eq!(whole.cursor(), Some((14, 0)), "the wide characters take two cells each");
    let bad = vt(40, 1, b"a\xffb\xc3(c\xe0\x80d\xed\xa0\x80e\xf4\x90\x80\x80f\xc3");
    assert_eq!(trimmed(&bad, 0), "a\u{FFFD}b\u{FFFD}(c\u{FFFD}\u{FFFD}d\u{FFFD}\u{FFFD}\u{FFFD}e\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}f");
    let cut = vt(4, 1, b"\xd0\x1b[Ca");
    assert_eq!(cut.text(0), "\u{FFFD} a ", "an ESC inside a character ends it");
}

#[test]
fn wide_characters_are_not_cut_in_two() {
    let mut t = vt(6, 2, "a世b".as_bytes());
    assert_eq!(t.cell(2, 0).ch, TAIL);
    t.feed(b"\x1b[1;3Hx");
    assert_eq!(trimmed(&t, 0), "a xb");
    assert_eq!(t.cell(1, 0).ch, ' ', "writing over the second half blanks the first");
    let t = vt(4, 2, "abc世".as_bytes());
    assert_eq!(screen(&t), ["abc", "世"], "a wide character that does not fit wraps whole");
    let t = vt(4, 1, "世界\x1b[1;2H\x1b[P".as_bytes());
    assert_eq!(trimmed(&t, 0), " 界", "deleting the second half of a wide character blanks it whole");
}

#[test]
fn replies_to_the_remotes_questions() {
    let mut t = vt(10, 5, b"\x1b[3;4H\x1b[6n\x1b[5n\x1b[c\x1b[>c\x1b[0c");
    assert_eq!(t.take_replies(), b"\x1b[3;4R\x1b[0n\x1b[?62;22c\x1b[>1;10;0c\x1b[?62;22c");
    assert!(t.take_replies().is_empty());
    let mut flood = Vt::new(10, 5);
    for _ in 0..1000 { flood.feed(b"\x1b[6n"); }
    assert!(flood.take_replies().len() <= REPLY_MAX, "replies are bounded");
    let mut t = vt(10, 2, b"\x1b]0;secret\x07\x1b[21t\x1b]l\x1b\\");
    assert!(t.take_replies().is_empty(), "the title is never reported back");
}

#[test]
fn the_title_from_osc_bounded() {
    let t = vt(10, 1, "\x1b]2;Заголовок\x07x".as_bytes());
    assert_eq!(t.title(), "Заголовок");
    assert_eq!(trimmed(&t, 0), "x");
    let t = vt(10, 1, b"\x1b]0;one\x1b\\y");
    assert_eq!(t.title(), "one");
    assert_eq!(trimmed(&t, 0), "y");
    let mut long = b"\x1b]0;".to_vec();
    long.extend(std::iter::repeat(b'a').take(10 * OSC_MAX));
    long.push(7);
    let t = vt(10, 1, &long);
    assert!(t.title().len() < OSC_MAX);
    let t = vt(10, 1, b"\x1b]0;x\x18z\x1bPq#0;1;2\x1b\\w");
    assert_eq!(t.title(), "", "CAN drops the string");
    assert_eq!(trimmed(&t, 0), "zw", "a DCS string is read and dropped");
}

#[test]
fn modes_reset_and_soft_reset() {
    let mut t = vt(5, 2, b"\x1b[?25l\x1b[?1h\x1b[31mab");
    assert_eq!(t.cursor(), None);
    assert_eq!(sent(&t, k(KEY_UP, 0)), b"\x1bOA");
    t.feed(b"\x1b[!p");
    assert_eq!(t.cursor().is_some(), true);
    assert_eq!(sent(&t, k(KEY_UP, 0)), b"\x1b[A");
    assert_eq!(trimmed(&t, 0), "ab", "DECSTR keeps the screen");
    t.feed(b"\x1bc");
    assert_eq!(screen(&t), ["", ""]);
    t.feed(b"\x1b#8");
    assert_eq!(screen(&t), ["EEEEE", "EEEEE"]);
    t.feed(b"\x1b[20h\n");
    assert_eq!(t.cursor(), Some((0, 1)), "LNM: LF also returns");
    assert_eq!(sent(&t, k(KEY_ENTER, 0)), b"\r\n");
}

#[test]
fn keys_to_bytes() {
    let t = Vt::new(80, 24);
    assert_eq!(sent(&t, c('a', 0)), b"a");
    assert_eq!(sent(&t, c('ж', 0)), "ж".as_bytes());
    assert_eq!(sent(&t, c('c', MOD_CTRL)), b"\x03");
    assert_eq!(sent(&t, c('с', MOD_CTRL)), b"\x03", "Ctrl with a Cyrillic letter by its US key");
    assert_eq!(sent(&t, c('[', MOD_CTRL)), b"\x1b");
    assert_eq!(sent(&t, c(' ', MOD_CTRL)), b"\x00");
    assert_eq!(sent(&t, c('x', MOD_ALT)), b"\x1bx");
    assert_eq!(sent(&t, k(KEY_ENTER, 0)), b"\r");
    assert_eq!(sent(&t, k(KEY_BACKSPACE, 0)), b"\x7f");
    assert_eq!(sent(&t, k(KEY_ESC, 0)), b"\x1b");
    assert_eq!(sent(&t, k(KEY_TAB, MOD_SHIFT)), b"\x1b[Z");
    assert_eq!(sent(&t, k(KEY_LEFT, 0)), b"\x1b[D");
    assert_eq!(sent(&t, k(KEY_UP, MOD_SHIFT)), b"\x1b[1;2A");
    assert_eq!(sent(&t, k(KEY_RIGHT, MOD_CTRL)), b"\x1b[1;5C");
    assert_eq!(sent(&t, k(KEY_HOME, 0)), b"\x1b[H");
    assert_eq!(sent(&t, k(KEY_DELETE, 0)), b"\x1b[3~");
    assert_eq!(sent(&t, k(KEY_PAGE_UP, MOD_ALT)), b"\x1b[5;3~");
    assert_eq!(sent(&t, k(KEY_F1, 0)), b"\x1bOP");
    assert_eq!(sent(&t, k(KEY_F1 + 3, MOD_SHIFT)), b"\x1b[1;2S");
    assert_eq!(sent(&t, k(KEY_F1 + 4, 0)), b"\x1b[15~");
    assert_eq!(sent(&t, k(KEY_F1 + 11, 0)), b"\x1b[24~");
    let app = vt(80, 24, b"\x1b[?1h");
    assert_eq!(sent(&app, k(KEY_DOWN, 0)), b"\x1bOB");
    assert_eq!(sent(&app, k(KEY_END, 0)), b"\x1bOF");
}

#[test]
fn pasted_text() {
    let t = Vt::new(80, 24);
    assert_eq!(t.paste("a\r\nb\nc\x1b[31m"), b"a\rb\rc[31m");
    let t = vt(80, 24, b"\x1b[?2004h");
    assert_eq!(t.paste("ls\n"), b"\x1b[200~ls\r\x1b[201~");
}

#[test]
fn resizing_keeps_what_fits() {
    let mut t = vt(6, 4, b"1\r\n2\r\n3\r\n4 abcd");
    t.resize(4, 2);
    assert_eq!(screen(&t), ["3", "4 ab"]);
    assert_eq!(t.history_len(), 2, "the lines above the cursor that no longer fit");
    assert_eq!(t.cursor(), Some((3, 1)));
    t.resize(12, 3);
    assert_eq!(screen(&t), ["3", "4 ab", ""]);
    t.feed(b"\x1b[3;1H\x1b[6GX\tY");
    assert_eq!(trimmed(&t, 2), "     X  Y", "a tab stop beyond the old width");
    let t = { let mut t = Vt::new(10_000, 10_000); t.resize(0, 0); t };
    assert_eq!((t.cols(), t.rows()), (1, 1));
    assert_eq!((Vt::new(10_000, 10_000).cols(), Vt::new(10_000, 10_000).rows()), (vt::MAX_COLS, vt::MAX_ROWS));
}

#[test]
fn drawing_into_a_grid() {
    let mut t = vt(4, 2, "a世\r\nxy".as_bytes());
    t.feed(b"\n");
    let mut cells = vec![Cell::BLANK; 4 * 2];
    let mut grid = Grid::new(&mut cells, 4, 2);
    t.draw(&mut grid, 1);
    let row = |g: &Grid, y| (0..4).map(|x| g.get(x, y).ch).collect::<String>();
    assert_eq!(row(&grid, 0), "a世  ", "a scrollback line padded, the wide character's second cell blank");
    assert_eq!(row(&grid, 1), "xy  ");
}

/// A program's bytes recorded with script on a Linux host, and the screen and cursor tmux drew from them (tests/vt_record.sh).
fn recorded(name: &str, raw: &[u8], screen: &str, cursor: &str) {
    let mut whole = Vt::new(80, 24);
    whole.feed(raw);
    let lines: Vec<&str> = screen.lines().collect();
    assert_eq!(lines.len(), 24, "{name}: tmux gave 24 lines");
    for (y, line) in lines.iter().enumerate() {
        assert_eq!(trimmed(&whole, y), line.trim_end(), "{name}: line {y}");
    }
    let at: Vec<usize> = cursor.split_whitespace().map(|n| n.parse().unwrap()).collect();
    assert_eq!(whole.cursor(), if at[2] == 1 { Some((at[0], at[1])) } else { None }, "{name}: the cursor");
    let mut pieces = Vt::new(80, 24);
    for piece in raw.chunks(7) { pieces.feed(piece); }
    for y in 0..24 { assert_eq!(pieces.row(0, y), whole.row(0, y), "{name}: line {y} in pieces"); }
}

#[test]
fn recorded_top() { recorded("top", include_bytes!("data/vt/top.raw"), include_str!("data/vt/top.screen"), include_str!("data/vt/top.cursor")); }

#[test]
fn recorded_htop() { recorded("htop", include_bytes!("data/vt/htop.raw"), include_str!("data/vt/htop.screen"), include_str!("data/vt/htop.cursor")); }

#[test]
fn recorded_vi() { recorded("vi", include_bytes!("data/vt/vi.raw"), include_str!("data/vt/vi.screen"), include_str!("data/vt/vi.cursor")); }

#[test]
fn recorded_mc() { recorded("mc", include_bytes!("data/vt/mc.raw"), include_str!("data/vt/mc.screen"), include_str!("data/vt/mc.cursor")); }
