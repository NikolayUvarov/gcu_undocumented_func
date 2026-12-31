//! Host tests of the window manager's desktop (wm/src/desk.rs, issue 088): where new windows go, focus and z-order,
//! halves, quarters, maximize, moving, resizing and snapping, what the mouse hits and drags, the keys wm keeps and
//! the ones it passes on, and what each cell of the screen shows (text content, frames, pixel windows below others).
#![allow(dead_code)]
extern crate alloc;
#[path = "../shell/src/desktop.rs"]
mod shell_desktop;
#[path = "../common/poco_panel.rs"]
mod poco_panel;
#[path = "../wm/src/panel_sleep.rs"]
mod panel_sleep;
#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/keys.rs"]
mod keys;
#[path = "../libmind/src/util.rs"]
mod util;
#[path = "../libmind/src/tui/mod.rs"]
mod tui;
#[path = "../wm/src/desk.rs"]
mod desk;
#[path = "../wm/src/menu.rs"]
mod menu;
#[path = "../wm/src/launcher.rs"]
mod launcher;
#[path = "../wm/src/keyboard.rs"]
mod keyboard;
#[path = "../wm/src/shortcuts.rs"]
mod shortcuts;
#[path = "../libmind/src/bmp.rs"]
mod bmp;
#[allow(dead_code)]
#[path = "../libmind/src/gif.rs"]
mod gif;
#[path = "../libmind/src/webp.rs"]
mod webp;
#[path = "../libmind/src/vp8.rs"]
mod vp8;
#[path = "../libmind/src/vp8_tables.rs"]
mod vp8_tables;
#[path = "../libmind/src/vp8l.rs"]
mod vp8l;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/png.rs"]
mod png;
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[path = "../wm/src/background.rs"]
mod background;
#[path = "../shell/src/proxymode.rs"]
mod proxymode;
#[path = "../wm/src/settings.rs"]
mod settings;
#[path = "../wm/src/scale.rs"]
mod scale;
#[path = "../wm/src/pointer.rs"]
mod pointer;
#[path = "../improve/app/src/waiting.rs"]
mod waiting;
#[path = "../wm/src/screens.rs"]
mod screens;
#[path = "../wm/src/damage.rs"]
mod damage;
#[path = "../common/font16.rs"]
mod font16;
#[allow(dead_code)]
#[path = "../libmind/src/window.rs"]
mod window;
#[path = "../wm/src/aquarium/mod.rs"]
mod aquarium;
#[path = "../wm/src/reefrun.rs"]
mod reefrun;
#[path = "../wm/src/phases.rs"]
mod phases;
#[path = "../wm/src/latency.rs"]
mod latency;
#[path = "../wm/src/bands.rs"]
mod bands;
#[path = "../wm/src/cellpaint.rs"]
mod cellpaint;
#[path = "../wm/src/closing.rs"]
mod closing;

use abi::*;
use desk::{is_unset, Action, Content, Desk, Hit, Mode, Win, Wm, UNSET_MS};
use menu::{catalogue, Item, Kind};
use keys::{event, Key};
use tui::{Cell, Grid, Rect, DARK};

fn text(id: u32, title: &str) -> Win { Win::new(id, 100 + id as u64, Content::Text, (80, 25), title) }
fn pixels(id: u32, title: &str, w: usize, h: usize) -> Win { Win::new(id, 100 + id as u64, Content::Pixels, (w, h), title) }
fn rect(desk: &Desk, id: u32) -> (usize, usize, usize, usize) { let r = desk.get(id).unwrap().rect; (r.x, r.y, r.w, r.h) }
fn alt(code: u16, ch: char) -> Key { Key(event(code, ch as u32, MOD_ALT)) }
fn alt_char(ch: char) -> Key { alt(0, ch) }
fn key(code: u16) -> Key { Key(event(code, 0, 0)) }
fn chr(ch: char) -> Key { Key(event(0, ch as u32, 0)) }

// The desktop of a 1280 × 800 screen: 160 × 50 cells, windows between the top bar and the status line.
fn desk_of_four() -> Desk {
    let mut desk = Desk::new(160, 50);
    desk.add(text(1, "fm"));
    desk.add(text(2, "fm"));
    desk.add(pixels(3, "clock", 320, 176));
    desk.add(pixels(4, "dzen-clock", 400, 320));
    desk
}

#[test]
fn new_windows_take_the_quarters_then_cascade() {
    let mut desk = desk_of_four();
    assert_eq!(desk.area(), Rect::new(0, 1, 160, 48));
    assert_eq!(rect(&desk, 1), (0, 1, 80, 24), "a text window fills its quarter");
    assert_eq!(rect(&desk, 2), (80, 1, 80, 24));
    assert_eq!(rect(&desk, 3), (0, 25, 42, 13), "a pixel window gets the frame its pixels need");
    assert_eq!(rect(&desk, 4), (80, 25, 52, 22));
    desk.add(text(5, "top"));
    assert_eq!(rect(&desk, 5), (0, 1, 82, 27), "the fifth cascades from the top left");
    desk.add(text(6, "edit"));
    assert_eq!(rect(&desk, 6), (2, 3, 82, 27));
    assert_eq!(desk.focus(), Some(6), "a new window has the focus");
    // A saved place is kept (only moved inside the screen).
    let mut saved = text(7, "load");
    saved.rect = Rect::new(150, 45, 40, 10);
    desk.add(saved);
    assert_eq!(rect(&desk, 7), (120, 39, 40, 10));
    // A small screen: pixel windows are cut to their quarter.
    let mut small = Desk::new(80, 25);
    small.add(pixels(1, "dzen-clock", 400, 320));
    assert_eq!(rect(&small, 1), (0, 1, 40, 11));
}

// 000-APP-0302, 0334: a window just made is not placed before its program says its title, which it does after its size.
#[test]
fn a_new_window_waits_for_its_programs_title_and_size() {
    assert!(is_unset("", 0));
    assert!(is_unset("", UNSET_MS - 1));
    assert!(!is_unset("", UNSET_MS), "a program that says none gets its window all the same");
    assert!(!is_unset("clock", 0));
}

#[test]
fn focus_z_order_and_removal() {
    let mut desk = desk_of_four();
    assert_eq!(desk.focus(), Some(4));
    desk.raise(1);
    assert_eq!((desk.focus(), desk.windows.iter().map(|w| w.id).collect::<Vec<_>>()), (Some(1), vec![2, 3, 4, 1]));
    desk.cycle(false);
    assert_eq!(desk.focus(), Some(2), "Alt+Tab brings the bottom window to the front");
    desk.cycle(true);
    assert_eq!(desk.focus(), Some(1), "Alt+Shift+Tab sends the front one to the bottom");
    desk.remove(1);
    assert_eq!(desk.focus(), Some(4));
    assert!(desk.status().starts_with("FOCUS=4 WINDOWS=2@80,1,80x24 3@0,25,42x13 4@80,25,52x22"), "{}", desk.status());
}

#[test]
fn halves_quarters_maximize_and_snapping() {
    let mut desk = desk_of_four();
    desk.half(1, 0);
    assert_eq!(rect(&desk, 1), (0, 1, 80, 48));
    desk.half(1, 1);
    assert_eq!(rect(&desk, 1), (80, 1, 80, 48));
    desk.half(1, 2);
    assert_eq!(rect(&desk, 1), (0, 1, 160, 24));
    desk.half(1, 3);
    assert_eq!(rect(&desk, 1), (0, 25, 160, 24));
    desk.quarter(1, 4);
    assert_eq!(rect(&desk, 1), (80, 25, 80, 24));
    desk.maximize(1);
    assert_eq!(rect(&desk, 1), (0, 1, 160, 48));
    desk.maximize(1);
    assert_eq!(rect(&desk, 1), (80, 25, 80, 24), "Alt+Enter again: back where it was");
    // Moving and resizing stay on the screen and keep a minimum.
    desk.place(2, Rect::new(40, 10, 30, 10));
    desk.move_by(2, -100, -100);
    assert_eq!(rect(&desk, 2), (0, 1, 30, 10));
    desk.move_by(2, 500, 500);
    assert_eq!(rect(&desk, 2), (130, 39, 30, 10));
    desk.resize_by(2, -100, -100);
    assert_eq!(rect(&desk, 2), (130, 39, 16, 4), "not below the minimum");
    desk.resize_by(2, 100, 100);
    assert_eq!(rect(&desk, 2), (130, 39, 30, 10), "not past the screen");
    // Snapping after a move: an edge, a corner, the top; the middle stays.
    let snapped = |desk: &mut Desk, at: Rect| { desk.place(2, at); desk.snap(2); rect(desk, 2) };
    assert_eq!(snapped(&mut desk, Rect::new(1, 10, 30, 10)), (0, 1, 80, 48), "left edge: left half");
    assert_eq!(snapped(&mut desk, Rect::new(129, 10, 30, 10)), (80, 1, 80, 48), "right edge: right half");
    assert_eq!(snapped(&mut desk, Rect::new(2, 2, 30, 10)), (0, 1, 80, 24), "top left corner: a quarter");
    assert_eq!(snapped(&mut desk, Rect::new(130, 38, 30, 10)), (80, 25, 80, 24), "bottom right corner: a quarter");
    assert_eq!(snapped(&mut desk, Rect::new(50, 25, 30, 24)), (0, 25, 160, 24), "bottom edge: bottom half");
    assert_eq!(snapped(&mut desk, Rect::new(50, 2, 30, 10)), (0, 1, 160, 48), "top edge: the whole screen");
    desk.maximize(2);
    assert_eq!(rect(&desk, 2), (50, 2, 30, 10), "restored to where it was before snapping to the top");
    assert_eq!(snapped(&mut desk, Rect::new(50, 20, 30, 10)), (50, 20, 30, 10), "the middle: no snapping");
    assert!(desk.take_changed().contains(&2));
    assert!(desk.take_changed().is_empty());
}

#[test]
fn what_the_mouse_hits() {
    let desk = desk_of_four();
    // Window 2 is at (80, 1) 80 × 24: the title row, the [×] mark near its right end, the ◆ corner, the border.
    assert_eq!(desk.hit(100, 1), Hit::Title(2));
    assert_eq!(desk.hit(156, 1), Hit::Close(2));
    assert_eq!(desk.hit(155, 1), Hit::Close(2));
    assert_eq!(desk.hit(158, 1), Hit::Title(2));
    assert_eq!(desk.hit(159, 24), Hit::Corner(2));
    assert_eq!(desk.hit(80, 10), Hit::Border(2));
    assert_eq!(desk.hit(100, 10), Hit::Content(2));
    assert_eq!(desk.hit(100, 0), Hit::Desktop, "the top bar");
    assert_eq!(desk.hit(150, 40), Hit::Desktop);
    // Overlap: the window in front decides.
    let mut desk = desk;
    desk.place(3, Rect::new(70, 5, 42, 13));
    desk.raise(3);
    assert_eq!(desk.hit(100, 10), Hit::Content(3));
    desk.raise(2);
    assert_eq!(desk.hit(100, 10), Hit::Content(2));
}

#[test]
fn keys_wm_keeps_and_passes_on() {
    let mut wm = Wm::new(160, 50);
    // An empty desktop: Enter asks for a program.
    assert_eq!(wm.key(key(KEY_ENTER)), Action::Redraw);
    for ch in "fm data".chars() { wm.key(chr(ch)); }
    assert_eq!(wm.key(key(KEY_ENTER)), Action::Run("fm data".into()));
    wm.desk = desk_of_four();
    assert_eq!(wm.key(chr('x')), Action::Forward, "plain keys go to the window in front");
    assert_eq!(wm.key(key(KEY_F1)), Action::Forward);
    assert_eq!(wm.key(Key(event(KEY_F1, 0, MOD_ALT))), Action::Forward, "Alt+F1 is fm's (the left panel's volume)");
    assert_eq!(wm.key(Key(event(KEY_F1 + 1, 0, MOD_ALT))), Action::Forward);
    assert_eq!(wm.key(Key(event(KEY_F1 + 6, 0, MOD_ALT))), Action::Forward, "fm's Alt+F7");
    assert_eq!(wm.key(Key(event(KEY_F1 + 7, 0, MOD_ALT))), Action::Forward, "edit's Alt+F8");
    assert_eq!(wm.key(Key(event(KEY_BACKSPACE, 8, MOD_ALT))), Action::Forward, "edit's Alt+Backspace");
    assert_eq!(wm.key(alt_char('h')), Action::Redraw, "Alt+H: wm's keys");
    assert!(wm.status().starts_with("MODE=HELP"));
    wm.key(key(KEY_ESC));
    assert_eq!(wm.key(alt(KEY_TAB, '\t')), Action::Redraw);
    assert_eq!(wm.desk.focus(), Some(1));
    assert_eq!(wm.key(Key(event(KEY_TAB, '\t' as u32, MOD_ALT | MOD_SHIFT))), Action::Redraw);
    assert_eq!(wm.desk.focus(), Some(4));
    wm.key(alt(KEY_LEFT, '\0'));
    assert_eq!(rect(&wm.desk, 4), (0, 1, 80, 48));
    wm.key(alt_char('2'));
    assert_eq!(rect(&wm.desk, 4), (80, 1, 80, 24));
    wm.key(alt(KEY_ENTER, '\n'));
    assert_eq!(rect(&wm.desk, 4), (0, 1, 160, 48));
    wm.key(alt(KEY_ENTER, '\n'));
    assert_eq!(rect(&wm.desk, 4), (80, 1, 80, 24));
    // Alt+M: arrows move, Shift+arrows resize, Esc goes back, Enter snaps.
    wm.key(alt_char('m'));
    assert!(wm.status().starts_with("MODE=MOVE"));
    assert_eq!(wm.key(chr('q')), Action::Redraw, "nothing reaches the program while moving");
    wm.key(key(KEY_DOWN));
    wm.key(Key(event(KEY_LEFT, 0, MOD_SHIFT)));
    assert_eq!(rect(&wm.desk, 4), (80, 2, 79, 24));
    wm.key(key(KEY_ESC));
    assert_eq!(rect(&wm.desk, 4), (80, 1, 80, 24));
    wm.key(alt_char('m'));
    for _ in 0..10 { wm.key(key(KEY_DOWN)); }
    for _ in 0..3 { wm.key(Key(event(KEY_RIGHT, 0, MOD_CTRL))); }
    assert_eq!(rect(&wm.desk, 4), (80, 11, 80, 24), "stays on the screen");
    for _ in 0..90 { wm.key(key(KEY_LEFT)); }
    wm.key(key(KEY_ENTER));
    assert_eq!(rect(&wm.desk, 4), (0, 1, 80, 48), "at the left edge it snaps to the left half");
    assert!(wm.status().starts_with("MODE=NORMAL FOCUS=4"));
    // Close, run, leave, close all; the Russian layout gives the same letters.
    assert_eq!(wm.key(alt_char('w')), Action::Close(4));
    assert_eq!(wm.key(Key(event(KEY_F1 + 3, 0, MOD_ALT))), Action::Close(4));
    assert_eq!(wm.key(alt_char('ц')), Action::Close(4));
    wm.key(alt_char('к'));
    assert!(wm.status().starts_with("MODE=RUN"));
    for ch in "clock".chars() { wm.key(chr(ch)); }
    assert_eq!(wm.key(key(KEY_ENTER)), Action::Run("clock".into()));
    assert_eq!(wm.key(alt_char('q')), Action::Detach);
    assert_eq!(wm.key(alt_char('x')), Action::CloseAll);
    assert_eq!(wm.key(alt_char('z')), Action::Forward, "other Alt keys are the program's");
}

#[test]
fn the_mouse_drags_titles_and_corners() {
    let mut wm = Wm::new(160, 50);
    wm.desk = desk_of_four();
    // A click in window 1 brings it to the front and goes to its program, at the cell of its content.
    assert_eq!(rect(&wm.desk, 1), (0, 1, 80, 24));
    assert_eq!(wm.pointer(10, 10, 1, 0), Action::Pointer { id: 1, x: 9, y: 8, buttons: 1, wheel: 0, across: 0 });
    assert_eq!(wm.pointer(10, 10, 0, 0), Action::Pointer { id: 1, x: 9, y: 8, buttons: 0, wheel: 0, across: 0 });
    assert_eq!(wm.desk.focus(), Some(1));
    // Drag window 2's title to the left edge: it follows, then snaps to the left half.
    wm.pointer(100, 1, 0, 0);
    wm.pointer(100, 1, 1, 0);
    assert_eq!(wm.desk.focus(), Some(2));
    wm.pointer(60, 20, 1, 0);
    assert_eq!(rect(&wm.desk, 2), (40, 20, 80, 24));
    wm.pointer(20, 20, 1, 0);
    assert_eq!(rect(&wm.desk, 2), (0, 20, 80, 24));
    wm.pointer(20, 20, 0, 0);
    assert_eq!(rect(&wm.desk, 2), (0, 1, 80, 48));
    // The corner resizes.
    wm.desk.place(2, Rect::new(40, 10, 30, 10));
    wm.pointer(69, 19, 1, 0);
    wm.pointer(89, 24, 1, 0);
    wm.pointer(89, 24, 0, 0);
    assert_eq!(rect(&wm.desk, 2), (40, 10, 50, 15));
    // [×] closes.
    assert_eq!(wm.pointer(86, 10, 1, 0), Action::Close(2));
    wm.pointer(86, 10, 0, 0);
    assert_eq!(wm.pointer.unwrap(), (86, 10));
}

#[test]
fn snapped_windows_give_their_size_back() {
    let mut wm = Wm::new(160, 50);
    wm.desk = desk_of_four();
    let title = |wm: &mut Wm, id: u32| {
        let mut cells = vec![Cell::BLANK; 160 * 50];
        let mut grid = Grid::new(&mut cells, 160, 50);
        let mut text = |_: u32, _: usize, _: usize| None;
        wm.draw(&mut grid, &DARK, &mut text, None);
        let r = wm.desk.get(id).unwrap().rect;
        (r.x..r.right()).map(|x| grid.get(x, r.y).ch).collect::<String>()
    };
    // Window 2 floats at (80, 1) 80 × 24: [▲] maximizes it, [⇕] gives its frame back.
    assert!(title(&mut wm, 2).contains("[▲][×]"), "{}", title(&mut wm, 2));
    assert_eq!(wm.desk.hit(153, 1), Hit::Zoom(2));
    wm.pointer(153, 1, 1, 0);
    wm.pointer(153, 1, 0, 0);
    assert_eq!(rect(&wm.desk, 2), (0, 1, 160, 48));
    assert!(title(&mut wm, 2).contains("[⇕][×]"));
    wm.pointer(153, 1, 1, 0);
    wm.pointer(153, 1, 0, 0);
    assert_eq!((rect(&wm.desk, 2), wm.desk.get(2).unwrap().restore), ((80, 1, 80, 24), None));
    // A window snapped to the left half by a key: [⇕] gives back the frame it floated in.
    wm.key(alt(KEY_LEFT, '\0'));
    assert_eq!(rect(&wm.desk, 2), (0, 1, 80, 48));
    assert!(title(&mut wm, 2).contains("[⇕][×]"));
    // A click on its title does not move it ...
    wm.pointer(30, 1, 1, 0);
    wm.pointer(30, 1, 0, 0);
    assert_eq!(rect(&wm.desk, 2), (0, 1, 80, 48));
    // ... a drag does: it leaves the edge with that frame, held at the same share of its width, and floats.
    wm.pointer(40, 1, 1, 0);
    wm.pointer(60, 10, 1, 0);
    assert_eq!(rect(&wm.desk, 2), (20, 10, 80, 24));
    wm.pointer(60, 10, 0, 0);
    assert_eq!((rect(&wm.desk, 2), wm.desk.get(2).unwrap().restore), ((20, 10, 80, 24), None));
    // Maximized by Alt+Enter, then dragged by the title: the same.
    wm.key(alt(KEY_ENTER, '\n'));
    assert_eq!(rect(&wm.desk, 2), (0, 1, 160, 48));
    wm.pointer(80, 1, 1, 0);
    wm.pointer(80, 6, 1, 0);
    wm.pointer(80, 6, 0, 0);
    assert_eq!(rect(&wm.desk, 2), (40, 6, 80, 24));
    // Snapped again at the right edge, then given back with [⇕]; Alt+M and Esc keep what [⇕] gives back.
    wm.pointer(80, 6, 1, 0);
    wm.pointer(158, 6, 1, 0);
    wm.pointer(158, 6, 0, 0);
    assert_eq!(rect(&wm.desk, 2), (80, 1, 80, 48));
    wm.key(alt_char('m'));
    wm.key(key(KEY_LEFT));
    wm.key(key(KEY_ESC));
    assert_eq!(rect(&wm.desk, 2), (80, 1, 80, 48));
    wm.pointer(153, 1, 1, 0);
    wm.pointer(153, 1, 0, 0);
    assert_eq!(rect(&wm.desk, 2), (80, 6, 80, 24), "where it was let go (kept on the screen)");
}

#[test]
fn the_mouse_goes_to_the_programs() {
    let mut wm = Wm::new(160, 50);
    wm.desk = desk_of_four();
    let inner = wm.desk.get(2).unwrap().rect.inner();
    // Moves with no button held stay with wm.
    assert_eq!(wm.pointer(inner.x + 3, inner.y + 2, 0, 0), Action::Redraw);
    // The wheel goes to the window under the mouse, which stays where it is in the stack.
    assert_eq!(wm.pointer(inner.x + 3, inner.y + 2, 0, -1), Action::Pointer { id: 2, x: 3, y: 2, buttons: 0, wheel: -1, across: 0 });
    assert_eq!(wm.desk.focus(), Some(4));
    assert_eq!(wm.pointer(0, 0, 0, 1), Action::Redraw, "not over a window's content");
    // A horizontal step (a trackpad's swipe, 211-APP-0090) goes where the wheel goes, and nowhere else.
    assert_eq!(wm.pointer_scroll(inner.x + 3, inner.y + 2, 0, 0, 2), Action::Pointer { id: 2, x: 3, y: 2, buttons: 0, wheel: 0, across: 2 });
    assert_eq!(wm.pointer_scroll(inner.x + 3, inner.y + 2, 0, 0, -1), Action::Pointer { id: 2, x: 3, y: 2, buttons: 0, wheel: 0, across: -1 });
    assert_eq!(wm.pointer_scroll(0, 0, 0, 0, 3), Action::Redraw, "not over a window's content either");
    assert_eq!(wm.desk.focus(), Some(4), "nor does it raise the window");
    // A press grabs the mouse: the window gets the moves and the release, at the nearest cell when outside it.
    assert_eq!(wm.pointer(inner.x, inner.y, 2, 0), Action::Pointer { id: 2, x: 0, y: 0, buttons: 2, wheel: 0, across: 0 }, "the right button too");
    assert_eq!(wm.desk.focus(), Some(2));
    assert_eq!(wm.pointer(5, 40, 2, 0), Action::Pointer { id: 2, x: 0, y: inner.h - 1, buttons: 2, wheel: 0, across: 0 });
    assert_eq!(wm.pointer(5, 40, 0, 0), Action::Pointer { id: 2, x: 0, y: inner.h - 1, buttons: 0, wheel: 0, across: 0 });
    assert_eq!(wm.pointer(5, 40, 0, 0), Action::Redraw, "released");
    // A right click on a frame raises the window; no drag starts.
    let title = wm.desk.get(3).unwrap().rect;
    assert_eq!(wm.pointer(title.x + 2, title.y, 2, 0), Action::Redraw);
    assert_eq!(wm.desk.focus(), Some(3));
    let before = rect(&wm.desk, 3);
    wm.pointer(title.x + 10, title.y + 5, 2, 0);
    wm.pointer(title.x + 10, title.y + 5, 0, 0);
    assert_eq!(rect(&wm.desk, 3), before);
    // While wm's run line is open the mouse goes to no window (issue u008), and a press outside it closes it
    // (100005-APP-0209); the help closes on a click.
    wm.key(alt_char('r'));
    assert_eq!(wm.pointer(inner.x + 3, inner.y + 2, 0, 1), Action::Redraw);
    assert!(wm.status().starts_with("MODE=RUN"));
    assert_eq!(wm.pointer(inner.x + 3, inner.y + 2, 1, 0), Action::Redraw);
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    wm.pointer(inner.x + 3, inner.y + 2, 0, 0);
    wm.key(alt_char('h'));
    assert_eq!(wm.pointer(inner.x + 3, inner.y + 2, 1, 0), Action::Redraw);
    wm.pointer(inner.x + 3, inner.y + 2, 0, 0);
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
}

#[test]
fn the_top_bar_can_be_clicked() {
    // A host that keeps Alt+Tab and the like for itself: the bar's items do what their keys do (issue u008).
    let mut wm = Wm::new(160, 50);
    wm.desk = desk_of_four();
    wm.programs = catalogue(&programs(false));
    let items = desk::bar_items(160);
    assert_eq!(items[0], (0, 3, desk::Bar::Programs), "\"wm\" at the left");
    assert_eq!(items[1..].iter().map(|i| (i.0, i.1)).collect::<Vec<_>>(), [(5, 14), (20, 16), (37, 11), (49, 12), (62, 13), (76, 12), (89, 13), (103, 15), (119, 12), (132, 11), (144, 16)]);
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    let mut text = |_: u32, _: usize, _: usize| None;
    wm.draw(&mut grid, &DARK, &mut text, None);
    let bar: String = (0..102).map(|x| grid.get(x, 0).ch).collect();
    assert_eq!(bar, " wm │ Alt+Tab next │ Alt+P programs │ Alt+R run │ Alt+M move │ Alt+W close │ Alt+H help │ Alt+Q leave ");
    let click = |wm: &mut Wm, x: usize| { let action = wm.pointer(x, 0, 1, 0); wm.pointer(x, 0, 0, 0); action };
    // The item under the mouse is lit.
    wm.pointer(80, 0, 0, 0);
    wm.draw(&mut grid, &DARK, &mut text, None);
    assert_ne!(grid.get(80, 0).style, grid.get(65, 0).style);
    assert_eq!(wm.desk.focus(), Some(4));
    click(&mut wm, 10);
    assert_eq!(wm.desk.focus(), Some(1), "next");
    click(&mut wm, 25);
    assert!(wm.status().starts_with("MODE=MENU"), "{}", wm.status());
    let Mode::Menu(open) = &wm.mode else { panic!() };
    assert_eq!((open.x, open.y), (20, 1), "the programs below their item");
    click(&mut wm, 25);
    assert!(wm.status().starts_with("MODE=NORMAL"), "clicked again: closed");
    click(&mut wm, 1);
    assert!(wm.status().starts_with("MODE=MENU"), "\"wm\": the programs");
    click(&mut wm, 40);
    assert!(wm.status().starts_with("MODE=RUN"), "{}", wm.status());
    click(&mut wm, 50);
    assert!(wm.status().starts_with("MODE=MOVE"), "{}", wm.status());
    click(&mut wm, 80);
    assert!(wm.status().starts_with("MODE=HELP"), "{}", wm.status());
    click(&mut wm, 80);
    assert!(wm.status().starts_with("MODE=NORMAL"));
    assert_eq!(click(&mut wm, 65), Action::Close(1));
    assert_eq!(click(&mut wm, 95), Action::Detach);
    assert_eq!(click(&mut wm, 4), Action::Redraw, "a separator");
    assert_eq!(click(&mut wm, 120), Action::Redraw, "past the items");
}

#[test]
fn a_recorded_window_is_marked() {
    // Issue u014: while wm lends a recorder a lease of a window, " ● REC " is on its frame's top, at the left.
    let mut desk = desk_of_four();
    desk.place(3, Rect::new(70, 5, 42, 13));
    desk.raise(3);
    let index = desk.index(3).unwrap();
    desk.windows[index].recording = true;
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    let mut text = |_: u32, _: usize, _: usize| Some(('.', 0xFFFFFF, 0x0000AA));
    desk.draw(&mut grid, &DARK, &mut text);
    let top: String = (70..112).map(|x| grid.get(x, 5).ch).collect();
    assert!(top.starts_with("╔ ● REC ═") && top.contains(" clock "), "{}", top);
    assert_eq!(grid.get(73, 5).style.bg, 0xC02020);
    // Not on a frame too narrow for it and the title, nor once the recording ends.
    desk.place(3, Rect::new(70, 5, 20, 13));
    desk.draw(&mut grid, &DARK, &mut text);
    assert!(!(70..90).map(|x| grid.get(x, 5).ch).collect::<String>().contains("REC"));
    desk.place(3, Rect::new(70, 5, 42, 13));
    desk.windows[index].recording = false;
    desk.draw(&mut grid, &DARK, &mut text);
    assert!(!(70..112).map(|x| grid.get(x, 5).ch).collect::<String>().contains("REC"));
}

#[test]
fn full_screen_and_back() {
    // Alt+F (211-APP-0014): the window in front covers the whole screen, without the frame or the bars; its frame is
    // kept, and Alt+F gives it back.
    let mut wm = Wm::new(160, 50);
    wm.desk = desk_of_four();
    let before = rect(&wm.desk, 4);
    wm.desk.take_changed();
    assert_eq!(wm.key(alt_char('f')), Action::Redraw);
    assert!(wm.status().contains(" FULL=4"), "{}", wm.status());
    assert_eq!(wm.desk.content(4), Rect::new(0, 0, 160, 50), "a pixel window gets the screen's size");
    assert_eq!(rect(&wm.desk, 4), before, "its frame is kept");
    assert_eq!(wm.desk.take_changed(), [4], "the program is asked for the new size");
    assert_eq!(wm.desk.hit(80, 0), Hit::Content(4), "no top bar to click");
    assert_eq!(wm.pointer(5, 0, 1, 0), Action::Pointer { id: 4, x: 5, y: 0, buttons: 1, wheel: 0, across: 0 }, "a click goes to the program");
    wm.pointer(5, 0, 0, 0);
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    let mut text = |_: u32, x: usize, y: usize| Some((if (x, y) == (0, 0) { 'A' } else { '.' }, 0xFFFFFF, 0x0000AA));
    let (owner, _) = wm.draw(&mut grid, &DARK, &mut text, None);
    let tag = wm.desk.index(4).unwrap() as u16 + 1;
    assert!(owner.iter().all(|&o| o == tag), "every cell shows its pixels: no frame, no top bar, no status line");
    // Alt+Tab from it: the next window in front on the desktop as it was; back again, full screen again.
    wm.key(alt(KEY_TAB, '\t'));
    assert_eq!(wm.desk.focus(), Some(1));
    assert!(!wm.status().contains("FULL="), "{}", wm.status());
    let (owner, _) = wm.draw(&mut grid, &DARK, &mut text, None);
    assert_eq!(owner[0], 0, "the top bar is back");
    assert!((0..160).map(|x| grid.get(x, 0).ch).collect::<String>().starts_with(" wm │"));
    wm.key(Key(event(KEY_TAB, '\t' as u32, MOD_ALT | MOD_SHIFT)));
    assert!(wm.status().contains(" FULL=4"), "{}", wm.status());
    assert_eq!(wm.key(alt_char('f')), Action::Redraw);
    assert!(!wm.status().contains("FULL="));
    assert_eq!(wm.desk.content(4), Rect::new(81, 26, 50, 20), "inside its frame again");
    // A text window: the whole cell grid; its cursor where the program has it.
    wm.desk.raise(2);
    wm.key(alt_char('а')); // the Russian layout's letter on the F key
    assert_eq!(wm.desk.content(2), Rect::new(0, 0, 160, 50));
    let (_, cursor) = wm.draw(&mut grid, &DARK, &mut text, Some((3, 1)));
    assert_eq!((grid.get(0, 0).ch, grid.get(159, 49).ch, cursor), ('A', ' ', Some((3, 1))), "its content from the top left, past its size blank");
    // Snapping or maximizing a full-screen window ends full screen first.
    wm.key(alt(KEY_LEFT, '\0'));
    assert!(!wm.status().contains("FULL="));
    assert_eq!(rect(&wm.desk, 2), (0, 1, 80, 48));
}

#[test]
fn the_window_list() {
    // Alt+L (211-APP-0014): every window with its program's PID and state; arrows and Enter or a click bring one to
    // the front, Alt+W closes the selected one, and the list follows windows that close.
    let mut wm = Wm::new(160, 50);
    wm.desk = desk_of_four();
    wm.key(alt(KEY_ENTER, '\n')); // window 4 maximized: the others are under it
    assert_eq!(wm.key(alt_char('l')), Action::Redraw);
    assert!(wm.status().starts_with("MODE=LIST") && wm.status().ends_with("LIST=4"), "{}", wm.status());
    let listing = wm.desk.listing();
    assert_eq!(listing.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [1, 2, 3, 4], "in the order they opened");
    assert_eq!(listing[3].1, "in front, maximized");
    assert_eq!(listing[0].1, "hidden");
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    let mut text = |_: u32, _: usize, _: usize| None;
    wm.draw(&mut grid, &DARK, &mut text, None);
    let area = wm.list_area();
    let row = |grid: &Grid, y: usize| -> String { (area.x..area.right()).map(|x| grid.get(x, y).ch).collect() };
    assert!(row(&grid, area.y).starts_with(" fm ") && row(&grid, area.y).contains("PID 101") && row(&grid, area.y).contains("hidden"), "{}", row(&grid, area.y));
    assert!(row(&grid, area.y + 3).contains("dzen-clock") && row(&grid, area.y + 3).contains("PID 104") && row(&grid, area.y + 3).contains("in front, maximized"));
    assert_eq!(grid.get(area.x, area.y + 3).style, DARK.selected, "the window in front is selected");
    assert_eq!(wm.key(chr('x')), Action::Redraw, "nothing reaches the program while the list is shown");
    wm.key(key(KEY_UP));
    wm.key(key(KEY_UP));
    assert!(wm.status().ends_with("LIST=2"));
    wm.key(key(KEY_ENTER));
    assert!(wm.status().starts_with("MODE=NORMAL FOCUS=2"), "{}", wm.status());
    // A click on an entry; a click elsewhere only closes the list.
    wm.key(alt_char('l'));
    let area = wm.list_area();
    wm.pointer(area.x + 5, area.y + 2, 1, 0);
    wm.pointer(area.x + 5, area.y + 2, 0, 0);
    assert!(wm.status().starts_with("MODE=NORMAL FOCUS=3"), "{}", wm.status());
    wm.key(alt_char('l'));
    wm.pointer(2, 30, 1, 0);
    wm.pointer(2, 30, 0, 0);
    assert!(wm.status().starts_with("MODE=NORMAL FOCUS=3"), "{}", wm.status());
    // The top bar's item opens it too; Alt+W closes the selected window, and the list follows it out.
    let windows = desk::bar_items(160).iter().find(|i| i.2 == desk::Bar::List).unwrap().0;
    wm.pointer(windows + 2, 0, 1, 0);
    wm.pointer(windows + 2, 0, 0, 0);
    assert!(wm.status().starts_with("MODE=LIST"), "{}", wm.status());
    wm.key(key(KEY_HOME));
    assert_eq!(wm.key(alt_char('w')), Action::Close(1));
    wm.desk.remove(1);
    assert!(wm.status().starts_with("MODE=LIST") && wm.status().ends_with("LIST=2"), "{}", wm.status());
    assert_eq!(wm.desk.listing().len(), 3);
    wm.key(key(KEY_ESC));
    assert!(wm.status().starts_with("MODE=NORMAL FOCUS=3"), "{}", wm.status());
}

#[test]
fn what_each_cell_shows() {
    let mut desk = desk_of_four();
    desk.place(3, Rect::new(70, 5, 42, 13)); // the clock under window 2's corner
    desk.raise(2);
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    let mut text = |id: u32, x: usize, y: usize| Some((if id == 2 && y == 0 { "A:/data".chars().nth(x).unwrap_or(' ') } else { '.' }, 0xFFFFFF, 0x0000AA));
    let owner = desk.draw(&mut grid, &DARK, &mut text);
    let row = |y: usize| -> String { (0..160).map(|x| grid.get(x, y).ch).collect() };
    assert!(row(1).starts_with("┌") && row(1).contains(" fm ") && row(1).contains("╔"), "{}", row(1));
    assert!(row(1).contains("[×]═╗"), "the focused window: a double frame and its close mark: {}", row(1));
    assert!(row(2)[row(2).char_indices().nth(81).unwrap().0..].starts_with("A:/data"), "text content: {}", row(2));
    assert_eq!(grid.get(1, 2).style.bg, 0x0000AA, "the program's colours");
    assert_eq!(grid.get(159, 24).ch, '◆');
    // Pixel windows: their content cells, minus what is in front of them.
    let clock = desk.index(3).unwrap() as u16 + 1;
    assert_eq!(owner[6 * 160 + 71], clock);
    assert_eq!(owner[6 * 160 + 81], 0, "covered by window 2");
    assert_eq!(owner[5 * 160 + 71], 0, "its own frame");
    let dzen = desk.index(4).unwrap() as u16 + 1;
    assert_eq!(owner[30 * 160 + 90], dzen);
    assert_eq!(grid.get(150, 40).ch, '░', "the desktop");
    // The whole manager: the top bar, the status line, the run dialog's cursor.
    let mut wm = Wm::new(160, 50);
    wm.desk = desk;
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    let (_, cursor) = wm.draw(&mut grid, &DARK, &mut text, Some((3, 0)));
    let row = |grid: &Grid, y: usize| -> String { (0..160).map(|x| grid.get(x, y).ch).collect() };
    assert!(row(&grid, 0).starts_with(" wm │ Alt+Tab next") && row(&grid, 0).trim_end().ends_with("fm"), "{}", row(&grid, 0));
    assert!(row(&grid, 49).starts_with("4 windows; keys go to \"fm\""), "{}", row(&grid, 49));
    assert_eq!(cursor, Some((84, 2)), "the focused text window's cursor, inside its frame");
    wm.key(alt_char('r'));
    let (_, cursor) = wm.draw(&mut grid, &DARK, &mut text, Some((3, 0)));
    assert!(cursor.is_some() && cursor != Some((84, 2)));
    // A dialog over a pixel window (Alt+H over the clocks): the cells it covers are not the window's, so its pixels
    // are not copied over the dialog; the rest of the window still shows them.
    wm.key(key(KEY_ESC));
    let mut clocks = Wm::new(160, 50);
    let mut big = pixels(1, "dzen-clock", 1200, 700);
    big.rect = Rect::new(10, 5, 140, 40);
    clocks.desk.add(big);
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    let (owner, _) = clocks.draw(&mut grid, &DARK, &mut text, None);
    assert_eq!((owner[25 * 160 + 80], owner[6 * 160 + 11]), (1, 1));
    clocks.key(alt_char('h'));
    let (owner, _) = clocks.draw(&mut grid, &DARK, &mut text, None);
    assert_eq!(owner[25 * 160 + 80], 0, "under the help dialog");
    assert_eq!(owner[6 * 160 + 11], 1, "outside the dialog");
    clocks.key(key(KEY_ESC));
    let (owner, _) = clocks.draw(&mut grid, &DARK, &mut text, None);
    assert_eq!(owner[25 * 160 + 80], 1, "the dialog closed: the pixels come back");
    // Every size draws.
    for (cols, rows) in [(20, 6), (40, 12), (100, 30)] {
        let mut wm = Wm::new(cols, rows);
        wm.desk = desk_of_four_on(cols, rows);
        let mut cells = vec![Cell::BLANK; cols * rows];
        let mut grid = Grid::new(&mut cells, cols, rows);
        let _ = wm.draw(&mut grid, &DARK, &mut text, None);
    }
}

fn desk_of_four_on(cols: usize, rows: usize) -> Desk {
    let mut desk = Desk::new(cols, rows);
    desk.add(text(1, "fm"));
    desk.add(pixels(2, "clock", 320, 176));
    desk.add(text(3, "top"));
    desk.add(pixels(4, "dzen-clock", 400, 320));
    desk.add(text(5, "edit"));
    desk
}

fn programs(with_console: bool) -> Vec<(String, Kind)> {
    let mut list: Vec<(String, Kind)> = [("fm", Kind::Window), ("edit", Kind::Window), ("top", Kind::Window), ("clock", Kind::Window), ("uptime", Kind::Console),
                                         ("wm", Kind::Manager), ("app", Kind::Window), ("zzz", Kind::Console)].iter().map(|&(n, k)| (n.to_string(), k)).collect();
    if with_console { list.push(("console".to_string(), Kind::Window)); }
    list
}

fn labels(items: &[Item]) -> Vec<String> { items.iter().map(|i| i.label.clone()).collect() }

#[test]
fn image_program_hints_cannot_add_a_service_or_an_ambiguous_entry() {
    let found = menu::image_programs("console=w,wm=m,clock=c").unwrap();
    assert_eq!(found, vec![(String::from("console"), Kind::Window), (String::from("wm"), Kind::Manager), (String::from("clock"), Kind::Console)]);
    let items = menu::catalogue(&found);
    let commands: Vec<_> = items.iter().flat_map(|i| &i.children).filter_map(|c| c.command.as_deref()).collect();
    assert!(commands.contains(&"console clock") && !commands.contains(&"wm"));
    for bad in ["", "init=c", "kernel=w", "../app=w", "a=b", "a=c,a=w", "=c", "x=c,", "name longer than sixteen=w"] {
        assert!(menu::image_programs(bad).is_none(), "{}", bad);
    }
}

#[test]
fn the_programs_by_category() {
    // Console programs need `console` to run in a window; window managers never go in the menu.
    let menu = catalogue(&programs(false));
    assert_eq!(labels(&menu), ["Files", "System", "Clocks", "Other"]);
    assert_eq!(labels(&menu[0].children), ["fm", "edit"]);
    assert_eq!(labels(&menu[1].children), ["top"]);
    assert_eq!(labels(&menu[2].children), ["clock", "clock --text"]);
    assert_eq!(menu[2].children[1].command.as_deref(), Some("clock --text"));
    assert_eq!(labels(&menu[3].children), ["app"]);
    let menu = catalogue(&programs(true));
    assert_eq!(labels(&menu[1].children), ["console", "top", "uptime"]);
    assert_eq!(menu[1].children[2].command.as_deref(), Some("console uptime"));
    assert_eq!(labels(&menu[3].children), ["app", "zzz"]);
    assert_eq!(labels(&catalogue(&[])), ["No programs found"]);
    // The self-test and the benchmarks have a category of their own, each run in console (176-APP-0051).
    let mut with_tests = programs(true);
    with_tests.extend([("memtest", Kind::Console), ("netbench", Kind::Console), ("check", Kind::Console), ("netcheck", Kind::Console), ("panelgrid", Kind::Window)].iter().map(|&(n, k)| (n.to_string(), k)));
    let menu = catalogue(&with_tests);
    assert_eq!(labels(&menu), ["Files", "System", "Clocks", "Network", "Tests and performance", "Other"]);
    assert_eq!(labels(&menu[4].children), ["check", "netbench", "memtest", "panelgrid"]);
    assert_eq!(menu[4].children.iter().map(|i| i.command.as_deref().unwrap()).collect::<Vec<_>>(), ["console check", "console netbench", "console memtest", "panelgrid"]);
    // Where wm holds the shell's commands, the shell's window comes first (211-APP-0044); Enter on it runs `shell`.
    let menu = menu::with_shell(catalogue(&programs(true)));
    assert_eq!(labels(&menu), ["Shell", "Files", "System", "Clocks", "Other"]);
    assert_eq!(menu[0].command.as_deref(), Some(menu::SHELL));
    // Restart and Turn off at the end of System, through console to the shell, which asks first (000-APP-0065); not
    // without console to pass them on.
    assert_eq!(labels(&menu[2].children), ["console", "top", "uptime", "Restart", "Turn off"]);
    assert_eq!(menu[2].children[3..].iter().map(|i| i.command.as_deref().unwrap()).collect::<Vec<_>>(), ["console reboot", "console poweroff"]);
    assert_eq!(labels(&menu::with_shell(catalogue(&programs(false)))[2].children), ["top"]);
    let mut open = menu::Menu::new(10, 5);
    assert_eq!(open.key(&menu, key(KEY_DOWN)), menu::Outcome::Stay);
    assert_eq!(open.key(&menu, key(KEY_ENTER)), menu::Outcome::Run(String::from("shell")));
}

#[test]
fn the_desktop_menu() {
    let mut wm = Wm::new(160, 50);
    wm.programs = catalogue(&programs(false));
    wm.desk.add(text(1, "fm"));
    // A right click on the desktop opens it there; a left click there does not.
    assert_eq!(wm.desk.hit(100, 30), Hit::Desktop);
    wm.pointer(100, 30, 1, 0);
    wm.pointer(100, 30, 0, 0);
    assert!(wm.status().starts_with("MODE=NORMAL"));
    assert_eq!(wm.pointer(100, 30, 2, 0), Action::Redraw);
    wm.pointer(100, 30, 0, 0);
    assert!(wm.status().starts_with("MODE=MENU") && wm.status().ends_with("MENU="), "{}", wm.status());
    // The categories below the click; the mouse on one opens its programs beside it.
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    let mut text = |_: u32, _: usize, _: usize| None;
    wm.draw(&mut grid, &DARK, &mut text, None);
    let row = |grid: &Grid, y: usize| (0..160).map(|x| grid.get(x, y).ch).collect::<String>();
    assert!(row(&grid, 31).contains("│ Files"), "{}", row(&grid, 31));
    assert!(row(&grid, 32).contains(" System ►"), "{}", row(&grid, 32));
    wm.pointer(103, 32, 0, 0);
    assert!(wm.status().ends_with("MENU=System"), "{}", wm.status());
    wm.draw(&mut grid, &DARK, &mut text, None);
    let at = row(&grid, 32).find("top").expect("the System programs beside it");
    let x = row(&grid, 32)[..at].chars().count();
    assert!(x > 110, "{}", row(&grid, 32));
    wm.pointer(x, 32, 0, 0);
    assert!(wm.status().ends_with("MENU=System>top"), "{}", wm.status());
    // A click on a program starts it in a window and closes the menu.
    assert_eq!(wm.pointer(x, 32, 1, 0), Action::Run("top".into()));
    assert!(wm.status().starts_with("MODE=NORMAL"));
    wm.pointer(x, 32, 0, 0);
    // A click elsewhere closes it; the keys: Alt+P opens it, ↓ → ↓ Enter start the second program of the first category.
    wm.pointer(100, 30, 2, 0);
    wm.pointer(100, 30, 0, 0);
    assert_eq!(wm.pointer(10, 40, 1, 0), Action::Redraw);
    assert!(wm.status().starts_with("MODE=NORMAL"));
    wm.pointer(10, 40, 0, 0);
    wm.key(alt_char('p'));
    assert!(wm.status().starts_with("MODE=MENU"));
    wm.key(key(KEY_DOWN));
    wm.key(key(KEY_RIGHT));
    assert!(wm.status().ends_with("MENU=Files>fm"), "{}", wm.status());
    wm.key(key(KEY_DOWN));
    assert_eq!(wm.key(key(KEY_ENTER)), Action::Run("edit".into()));
    // ← goes back a level, Esc closes.
    wm.key(alt_char('p'));
    wm.key(key(KEY_UP));
    wm.key(key(KEY_RIGHT));
    assert!(wm.status().ends_with("MENU=Other>app"), "{}", wm.status());
    wm.key(key(KEY_LEFT));
    assert!(wm.status().ends_with("MENU=Other"), "{}", wm.status());
    wm.key(key(KEY_ESC));
    assert!(wm.status().starts_with("MODE=NORMAL"));
    // Near the bottom right corner the menu stays on the screen and its programs open to the left.
    wm.pointer(158, 47, 2, 0);
    wm.pointer(158, 47, 0, 0);
    let Mode::Menu(open) = &wm.mode else { panic!("{}", wm.status()) };
    let rects = open.rects(&wm.programs, 160, 50);
    assert!(rects[0].right() <= 160 && rects[0].bottom() <= 49, "{:?}", rects);
    let first = rects[0];
    wm.pointer(first.x + 2, first.y + 1, 0, 0);
    let Mode::Menu(open) = &wm.mode else { panic!() };
    let rects = open.rects(&wm.programs, 160, 50);
    assert!(rects.len() == 2 && rects[1].x < first.x && rects[1].bottom() <= 49, "{:?}", rects);
}

// 211-APP-0037: the window the pointer holds by its title or corner is marked (its frame in the accent colour, its
// title inverted) until the button is released, for a mouse and a trackpad's drag lock alike.
#[test]
fn a_dragged_window_is_marked() {
    let mut wm = Wm::new(160, 50);
    wm.desk = desk_of_four();
    let frame_style = |wm: &mut Wm, x: usize, y: usize| -> tui::Style {
        let mut cells = vec![Cell::BLANK; 160 * 50];
        let mut grid = Grid::new(&mut cells, 160, 50);
        wm.draw(&mut grid, &DARK, &mut |_, _, _| None, None);
        grid.get(x, y).style
    };
    let calm = frame_style(&mut wm, 80, 10); // window 2's left edge, at rest
    wm.pointer(100, 1, 1, 0);
    assert!(wm.status().contains(" DRAG=2"), "{}", wm.status());
    let held = frame_style(&mut wm, 80, 10);
    assert_ne!(held, calm);
    assert_eq!(held.fg, DARK.accent.fg);
    let inverted = (80..160).any(|x| frame_style(&mut wm, x, 1) == DARK.selected.inverse());
    assert!(inverted, "the title inverted");
    wm.pointer(110, 5, 1, 0); // moved while held
    assert!(wm.status().contains(" DRAG=2"));
    wm.pointer(110, 5, 0, 0);
    assert!(!wm.status().contains("DRAG="), "{}", wm.status());
    let (x, y, _, _) = rect(&wm.desk, 2);
    assert_ne!(frame_style(&mut wm, x, y + 2).fg, DARK.accent.fg, "no mark after the release");
    // The resize corner holds it too.
    wm.desk.place(2, Rect::new(40, 10, 30, 10));
    wm.pointer(69, 19, 1, 0);
    assert!(wm.status().contains(" DRAG=2"));
    wm.pointer(69, 19, 0, 0);
    assert!(!wm.status().contains("DRAG="));
    // A click in a window's content holds nothing.
    wm.pointer(50, 15, 1, 0);
    assert!(!wm.status().contains("DRAG="));
    wm.pointer(50, 15, 0, 0);
}

// The desktop background (000-APP-0047, 000-APP-0050).
#[test]
fn keyboard_placement_marks_the_target_until_enter_or_escape() {
    for content in [Content::Text, Content::Pixels] {
        let mut wm = Wm::new(160, 50);
        wm.desk.add(Win::new(1, 101, content, (80, 25), "target"));
        wm.desk.place(1, Rect::new(20, 10, 40, 20));
        let styles = |wm: &mut Wm| {
            let mut cells = vec![Cell::BLANK; 160 * 50];
            let mut grid = Grid::new(&mut cells, 160, 50);
            wm.draw(&mut grid, &DARK, &mut |_, _, _| None, None);
            let r = wm.desk.get(1).unwrap().rect;
            (grid.get(r.x, r.y + 2).style, (r.x..r.right()).any(|x| grid.get(x, r.y).style == DARK.selected.inverse()))
        };
        let normal = styles(&mut wm);
        let before = wm.desk.get(1).unwrap().rect;
        for exit in [KEY_ESC, KEY_ENTER] {
            wm.key(alt_char('m'));
            let active = styles(&mut wm);
            assert_eq!(active.0.fg, DARK.accent.fg);
            assert!(active.1, "the placement title is inverted before moving");
            wm.pointer(5, 5, 0, 0);
            assert_eq!(styles(&mut wm), active, "pointer motion must not clear keyboard placement");
            wm.key(key(KEY_RIGHT));
            wm.key(Key(event(KEY_DOWN, 0, MOD_SHIFT)));
            assert_eq!(styles(&mut wm), active, "moving and resizing retain the highlight");
            wm.key(key(exit));
            assert_eq!(styles(&mut wm), normal, "the frame returns to its ordinary focused style");
            assert!(matches!(wm.mode, Mode::Normal));
            if exit == KEY_ESC { assert_eq!(wm.desk.get(1).unwrap().rect, before); }
        }
    }
}

#[test]
fn full_screen_placement_overlays_a_frame_without_resizing_content() {
    for content in [Content::Text, Content::Pixels] {
        let mut wm = Wm::new(160, 50);
        wm.desk.add(Win::new(1, 101, content, (160, 50), "target"));
        wm.desk.place(1, Rect::new(20, 10, 40, 20));
        wm.key(alt_char('f'));
        let before = wm.desk.get(1).unwrap().clone();
        wm.desk.take_changed();
        let mut cells = vec![Cell::BLANK; 160 * 50];
        let mut grid = Grid::new(&mut cells, 160, 50);
        let mut text = |_: u32, _: usize, _: usize| Some(('.', 0xFFFFFF, 0x0000AA));
        for exit in [KEY_ENTER, KEY_ESC] {
            wm.key(alt_char('m'));
            let (owner, cursor) = wm.draw(&mut grid, &DARK, &mut text, Some((0, 0)));
            assert_eq!(wm.desk.get(1), Some(&before), "entering placement changes no window geometry or flags");
            assert!(wm.desk.take_changed().is_empty(), "no resize request on entry");
            assert_eq!(wm.desk.content(1), Rect::new(0, 0, 160, 50));
            assert_eq!(grid.get(0, 2).style.fg, DARK.accent.fg);
            assert!((0..160).any(|x| grid.get(x, 0).style == DARK.selected.inverse()));
            assert_eq!(owner[0], 0, "the frame covers full-screen pixels");
            assert_eq!(cursor, None, "a text cursor cannot paint over the placement frame");
            if content == Content::Pixels { assert_eq!(owner[160 + 1], 1, "interior pixels stay visible"); }
            else { assert_eq!(grid.get(1, 1).ch, '.', "text content keeps its coordinates"); }
            wm.pointer(5, 5, 0, 0);
            wm.key(key(exit));
            let (owner, cursor) = wm.draw(&mut grid, &DARK, &mut text, Some((0, 0)));
            assert_eq!(wm.desk.get(1), Some(&before), "finishing without movement preserves full screen");
            assert!(wm.desk.take_changed().is_empty());
            if content == Content::Pixels { assert!(owner.iter().all(|&tag| tag == 1)); }
            else { assert_eq!((grid.get(0, 0).ch, cursor), ('.', Some((0, 0)))); }
        }
        wm.key(alt_char('m'));
        wm.key(key(KEY_RIGHT));
        assert_eq!(wm.desk.full_screen(), None, "an actual move still leaves full screen");
        wm.key(key(KEY_ESC));
        assert_eq!(wm.desk.get(1), Some(&before), "cancel restores the original full-screen state");
    }
}

use background::{colours, combined, cover, gains, ink, layout, overlay, pattern, used_percent, Backdrop, Config, Face, Info, Pattern, Picture, Place};

fn glyph(ch: char) -> [u8; 16] { *font16::glyph(ch) }

#[test]
fn the_background_configuration_is_read_and_written() {
    assert_eq!(Config::parse("").0, Config::default());
    let d = Config::default();
    assert_eq!((d.picture.clone(), d.time, d.date, d.cpu, d.memory, d.net, d.place), (Picture::Abstract, true, true, true, true, false, Place::BottomRight));
    assert_eq!((d.pattern, d.speed, d.contrast, d.complexity, d.info), (Pattern::Waves, 1, 20, 2, 30));
    let (c, problems) = Config::parse("# a comment\nbackground = image data/sky.bmp\nshow = cpu, time\nplace = top-left  # here\n");
    assert!(problems.is_empty(), "{:?}", problems);
    assert_eq!(c.picture, Picture::Image("data/sky.bmp".into()));
    assert_eq!((c.time, c.date, c.cpu, c.net, c.place), (true, false, true, false, Place::TopLeft));
    assert_eq!(Config::parse("background = none").0.picture, Picture::None);
    // The image under the pattern (000-APP-0100), read back as it was written.
    let both = Config::parse("background = combined data/sky.png").0;
    assert_eq!((both.picture.clone(), both.picture.file()), (Picture::Combined("data/sky.png".into()), Some("data/sky.png")));
    assert_eq!(Config::parse(&both.format()).0, both);
    assert!(both.format().contains("background = combined data/sky.png\n"), "{}", both.format());
    assert_eq!(Config::parse("background = combined").1.len(), 1, "a file is named");
    assert_eq!(Config::parse("show = none").0.time, false);
    // The free memory (000-APP-0064): `memory` among `show`'s words; a file that never names it, written before it
    // could be chosen, shows it; `none` hides it too.
    assert!(c.memory, "an old show line");
    assert!(!Config::parse("show = none").0.memory);
    assert!(Config::parse("show = time, memory").0.memory);
    let off = Config { memory: false, ..Config::default() };
    assert!(off.format().contains("show = time, seconds, date, cpu\n") && !Config::parse(&off.format()).0.memory, "{}", off.format());
    assert!(Config::default().format().contains("show = time, seconds, date, cpu, memory\n"));
    // The seconds apart from the time, and the sizes (000-APP-0068): an old file shows the seconds; each is kept.
    assert!(c.seconds && Config::parse("show = time, memory").0.seconds, "a file that never named the seconds");
    let no_seconds = Config::parse("show = time, date").0;
    assert!(no_seconds.time && no_seconds.seconds, "no `seconds` word anywhere: an old file");
    let written = Config { seconds: false, time_size: 200, text_size: 50, ..Config::default() };
    assert!(written.format().contains("show = time, date, cpu, memory\ntime-size = 200\ntext-size = 50\n"), "{}", written.format());
    assert_eq!(Config::parse(&written.format()).0, written);
    assert_eq!((Config::default().time_size, Config::default().text_size), (100, 100));
    let (c, problems) = Config::parse("time-size = 80\ntext-size = 75%");
    assert_eq!((c.time_size, c.text_size, problems.len()), (100, 100, 2), "{:?}", problems);
    // The pattern, its speed, contrast and complexity, the information's brightness; parts of a line between `;`.
    let (c, problems) = Config::parse("pattern = blobs; speed = 20 ; contrast = 45%\ncomplexity = 5; info = 0  # hidden");
    assert!(problems.is_empty(), "{:?}", problems);
    assert_eq!((c.pattern, c.speed, c.contrast, c.complexity, c.info), (Pattern::Blobs, 20, 45, 5, 0));
    // A line not understood is named and leaves the default.
    let (c, problems) = Config::parse("background = plasma\nshow = time, weather\nplace = left\ncolour = red\nnothing here");
    assert_eq!(c, Config::default());
    assert_eq!(problems.len(), 5, "{:?}", problems);
    assert!(problems[0].starts_with("line 1:") && problems[4].contains("no '='"), "{:?}", problems);
    let (c, problems) = Config::parse("pattern = plasma; speed = 0\nspeed = 51; contrast = 101; complexity = 6; info = -1");
    assert_eq!((c, problems.len()), (Config::default(), 6), "{:?}", problems);
    assert!(problems[1].starts_with("line 1: speed") && problems[5].starts_with("line 2: info"), "{:?}", problems);
    // What `format` writes is read back the same.
    for text in ["background = none", "background = image a b.bmp\nshow = net\nplace = center", "show = date, time", "pattern = aurora; speed = 50; contrast = 0; complexity = 1; info = 100"] {
        let c = Config::parse(text).0;
        let (again, problems) = Config::parse(&c.format());
        assert!(problems.is_empty() && again == c, "{:?} {:?}", c, problems);
    }
}

#[test]
fn the_pattern_is_low_contrast_and_moves() {
    let (w, h) = (160, 100);
    let c = Config::default();
    let (mut a, mut b) = (vec![0u32; w * h], vec![0u32; w * h]);
    pattern(&mut a, w, h, &c, 0);
    pattern(&mut b, w, h, &c, 40 * 8);
    let channel = |p: u32, s: u32| (p >> s) & 0xFF;
    assert_eq!(colours(c.contrast), (background::DARK, background::LIGHT));
    for &p in a.iter().chain(&b) {
        for s in [16, 8, 0] { assert!(channel(p, s) >= channel(background::DARK, s) && channel(p, s) <= channel(background::LIGHT, s), "{:06x}", p); }
    }
    // It uses the range it has, and a later step is not the same picture.
    let (lo, hi) = (a.iter().map(|&p| channel(p, 0)).min().unwrap(), a.iter().map(|&p| channel(p, 0)).max().unwrap());
    assert!(hi - lo >= 0x0C, "{:x}..{:x}", lo, hi);
    assert!(a.iter().zip(&b).filter(|(x, y)| x != y).count() > w * h / 4);
    // Neighbouring steps (half a second at speed 1) differ only a little: it moves slowly.
    pattern(&mut b, w, h, &c, 8);
    let largest = a.iter().zip(&b).map(|(&x, &y)| channel(x, 0).abs_diff(channel(y, 0))).max().unwrap();
    assert!(largest <= 3, "{}", largest);
}

#[test]
fn each_pattern_has_its_own_look_contrast_and_complexity() {
    let (w, h) = (160, 100);
    let draw = |c: &Config, phase: u32| { let mut f = vec![0u32; w * h]; pattern(&mut f, w, h, c, phase); f };
    let blue = |f: &[u32]| { let (lo, hi) = (f.iter().map(|&p| p & 0xFF).min().unwrap(), f.iter().map(|&p| p & 0xFF).max().unwrap()); (lo, hi) };
    // How often the colour turns from lighter to darker or back along every tenth row and column (in 2 × 2 blocks):
    // more with more complexity.
    let turns = |f: &[u32]| -> usize {
        let count = |line: Vec<u32>| { let mut last = 0i32; line.windows(2).filter(|d| { let s = (d[1] as i32 - d[0] as i32).signum(); let turn = s != 0 && last != 0 && s != last; if s != 0 { last = s; } turn }).count() };
        (0..h).step_by(10).map(|y| count((0..w).step_by(2).map(|x| f[y * w + x] & 0xFF).collect())).sum::<usize>()
            + (0..w).step_by(10).map(|x| count((0..h).step_by(2).map(|y| f[y * w + x] & 0xFF).collect())).sum::<usize>()
    };
    let mut looks = Vec::new();
    for (name, kind) in background::PATTERNS {
        let c = Config { pattern: kind, ..Config::default() };
        let (f, later) = (draw(&c, 0), draw(&c, 400 * 8));
        let (lo, hi) = blue(&f);
        let (dark, light) = colours(c.contrast);
        assert!(lo >= dark & 0xFF && hi <= light & 0xFF && hi - lo >= 8, "{}: {:x}..{:x}", name, lo, hi);
        assert!(f.iter().zip(&later).filter(|(x, y)| x != y).count() > w * h / 8, "{} moves", name);
        // Higher contrast: a wider range; contrast 0: one colour.
        let (lo2, hi2) = blue(&draw(&Config { contrast: 100, ..c.clone() }, 0));
        assert!(hi2 - lo2 > (hi - lo) * 3, "{}: {:x}..{:x}", name, lo2, hi2);
        let flat = draw(&Config { contrast: 0, ..c.clone() }, 0);
        assert!(flat.iter().all(|&p| p == flat[0]), "{}", name);
        // More detail with more complexity.
        let (simple, busy) = (turns(&draw(&Config { complexity: 1, contrast: 100, ..c.clone() }, 0)), turns(&draw(&Config { complexity: 5, contrast: 100, ..c.clone() }, 0)));
        assert!(busy > simple, "{}: {} turns at 1, {} at 5", name, simple, busy);
        looks.push(f);
    }
    for i in 0..looks.len() { for j in i + 1..looks.len() { assert!(looks[i].iter().zip(&looks[j]).filter(|(x, y)| x != y).count() > w * h / 2); } }
}

#[test]
fn only_the_enrolled_poco_gets_defaults_and_keeps_the_same_reef_across_turns() {
    use background::{Cells, Lend};
    use poco_panel::selected;
    let portrait = (720, 1650);
    let landscape = (1650, 720);
    assert!(selected(true, portrait, 40));
    assert!(!selected(true, portrait, 0));
    assert!(!selected(false, portrait, 0));
    assert!(!selected(false, portrait, 40));
    assert!(!selected(true, landscape, 40));
    assert!(!selected(true, (720, 1600), 40));
    // A fresh wm still gets the native BootInfo after the first task has turned the lent desk.
    let launch = |native, desk| (selected(true, native, 40), scale::cells(100, desk));
    assert_eq!(launch(portrait, landscape), (true, (206, 45)));
    let config = Config::phone_defaults();
    assert!(config.desktop && config.desk == Lend::Always && config.desk.lends(1));
    assert_eq!(config.picture, Picture::Aquarium);
    assert_eq!(config.aquarium.motion, aquarium::Motion::Showcase);
    assert_eq!(config.aquarium.palette, aquarium::Palette::Bright);
    assert!(!config.aquarium.intelligence && !config.aquarium.paused);
    assert!(config.aquarium.fish_cap.is_some_and(|n| n > 0));
    assert_eq!(Config::parse(&config.format()).0, config);
    let mut no_image = |_: &str| -> Option<Vec<u8>> { panic!("no external background file") };
    let (mut reef, problem) = background::Backdrop::new(config, portrait, &mut no_image);
    assert_eq!(problem, None);
    reef.seed = 7;
    for screen in [portrait, landscape, portrait] {
        let before = reef.scene.as_ref().map(|s| (s.seed, s.digest(), s.world().time()));
        if before.is_some() { assert_eq!(reef.turn(screen, &mut no_image), None); }
        let scale = scale::auto(screen);
        let (cols, rows) = scale::cells(scale, screen);
        assert_eq!(reef.place(Cells { origin: (0, 0), size: scale::cell(scale), cols, rows }), None);
        let scene = reef.scene.as_mut().unwrap();
        assert_eq!((scene.grid().cols, scene.grid().rows), (cols, rows));
        if let Some(state) = before { assert_eq!((scene.seed, scene.digest(), scene.world().time()), state); }
        let t = scene.world().time();
        assert!(scene.advance(100) > 0);
        assert!(scene.world().time() > t);
        assert_eq!(scene.render().cells.len(), cols * rows);
        assert_eq!(scene.check(), Ok(()));
    }
}

#[test]
fn the_aquarium_is_configured_drawn_under_the_information_and_freed() {
    use aquarium::Motion;
    use background::{Cells, CLEAR};
    // Its keys (000-APP-0171), read back as written; a wrong value is named and leaves the default.
    let d = Config::default().aquarium;
    assert_eq!((d.motion, d.speed, d.density, d.brightness, d.fps, d.paused, d.seed), (Motion::Aquarium, 5, 3, 90, 10, false, None));
    let (c, problems) = Config::parse("background = aquarium\naquarium-motion = travel; aquarium-speed = 0; aquarium-fish = 5\naquarium-brightness = 40\n\
                                       aquarium-fps = 20\naquarium-animation = paused\naquarium-seed = 4294967295");
    assert!(problems.is_empty(), "{:?}", problems);
    let a = c.aquarium;
    assert_eq!((c.picture.clone(), a.motion, a.speed, a.density, a.brightness, a.fps, a.paused, a.seed), (Picture::Aquarium, Motion::Travel, 0, 5, 40, 20, true, Some(u32::MAX)));
    assert_eq!(Config::parse(&c.format()).0, c);
    assert!(c.format().contains("background = aquarium\n") && c.format().contains("aquarium-seed = 4294967295\n"), "{}", c.format());
    assert!(Config::default().format().contains("aquarium-motion = aquarium\naquarium-speed = 5\naquarium-fish = 3\naquarium-brightness = 90\naquarium-fps = 10\naquarium-animation = on\naquarium-seed = random\n"));
    let (c, problems) = Config::parse("aquarium-motion = swim\naquarium-speed = 11\naquarium-fish = 0\naquarium-brightness = 5\naquarium-fps = 30\naquarium-animation = off\naquarium-seed = -1\nbackground = aquarium now");
    assert_eq!(problems.len(), 8, "{:?}", problems);
    assert!(problems[0].contains("aquarium-motion is aquarium, travel, fish-eye or showcase") && problems[7].contains("or aquarium"), "{:?}", problems);
    assert_eq!((c.aquarium, c.picture), (d, Picture::Abstract));
    // First person and Showcase (000-APP-0172): the fish followed by its number, Showcase's times in seconds.
    assert_eq!((d.follow, d.show), (aquarium::Follow::Auto, aquarium::Showtimes { anemone: 30, travel: 45, fish: 40, blend: 5 }));
    assert!(Config::default().format().contains("aquarium-follow = auto\naquarium-showcase-anemone = 30\naquarium-showcase-travel = 45\naquarium-showcase-fish = 40\naquarium-showcase-blend = 5\naquarium-intelligence = off\naquarium-brain = cpu\naquarium-brain-rate = 4\naquarium-brain-budget = 2000\naquarium-water = on\naquarium-sand = on\naquarium-palette = bright\naquarium-fish-cap = auto\naquarium-beams = 100\naquarium-detail = normal\naquarium-steer = off\naquarium-always-swim = on\naquarium-horizon = screen\ndesk = auto\ndesktop = off\n"), "{}", Config::default().format());
    let (c, problems) = Config::parse("aquarium-motion = fish-eye; aquarium-follow = 12\naquarium-showcase-anemone = 10; aquarium-showcase-travel = 600 s\n\
                                       aquarium-showcase-fish = 20; aquarium-showcase-blend = 30");
    assert!(problems.is_empty(), "{:?}", problems);
    assert_eq!((c.aquarium.motion, c.aquarium.follow, c.aquarium.show), (Motion::FishEye, aquarium::Follow::Number(12), aquarium::Showtimes { anemone: 10, travel: 600, fish: 20, blend: 30 }));
    assert_eq!(Config::parse(&c.format()).0, c);
    assert_eq!(Config::parse("aquarium-motion = showcase").0.aquarium.motion, Motion::Showcase);
    let (c, problems) = Config::parse("aquarium-follow = 0\naquarium-follow = fish\naquarium-showcase-anemone = 9\naquarium-showcase-fish = 601\naquarium-showcase-blend = 1\naquarium-showcase-travel = soon");
    assert_eq!(problems.len(), 6, "{:?}", problems);
    assert!(problems[0].contains("aquarium-follow is auto or a fish's number, 1 or more") && problems[2].contains("aquarium-showcase-anemone is 10 to 600 seconds")
            && problems[4].contains("aquarium-showcase-blend is 2 to 30 seconds"), "{:?}", problems);
    assert_eq!(c.aquarium, d);
    // The fish's intelligence (000-APP-0174): apart from the camera's motion, off by default; its backend named, `npu` kept
    // as written (the scene refuses it by name); a wrong value named, the default kept.
    assert_eq!((d.intelligence, d.brain), (false, aquarium::Backend::Cpu));
    let (c, problems) = Config::parse("aquarium-intelligence = on\naquarium-brain = npu\naquarium-motion = travel");
    assert!(problems.is_empty(), "{:?}", problems);
    assert_eq!((c.aquarium.intelligence, c.aquarium.brain, c.aquarium.motion), (true, aquarium::Backend::Npu, Motion::Travel));
    assert!(c.format().contains("aquarium-intelligence = on\naquarium-brain = npu\n"), "{}", c.format());
    assert_eq!(Config::parse(&c.format()).0, c);
    let (c, problems) = Config::parse("aquarium-intelligence = yes\naquarium-brain = gpu");
    assert_eq!(problems.len(), 2, "{:?}", problems);
    assert!(problems[0].contains("aquarium-intelligence is off or on") && problems[1].contains("aquarium-brain is cpu or npu"), "{:?}", problems);
    assert_eq!(c.aquarium, d);
    // Its rate and time while on: the user's within their bounds, written back; out of them named, the default kept.
    assert_eq!((d.brain_rate, d.brain_budget), (4, 2000));
    let (c, problems) = Config::parse("aquarium-brain-rate = 10; aquarium-brain-budget = 250us");
    assert!(problems.is_empty(), "{:?}", problems);
    assert_eq!((c.aquarium.brain_rate, c.aquarium.brain_budget), (10, 250));
    assert!(c.format().contains("aquarium-brain-rate = 10\naquarium-brain-budget = 250\n"), "{}", c.format());
    assert_eq!(Config::parse(&c.format()).0, c);
    let (c, problems) = Config::parse("aquarium-brain-rate = 0\naquarium-brain-rate = 11\naquarium-brain-budget = 249\naquarium-brain-budget = 5001");
    assert_eq!(problems.len(), 4, "{:?}", problems);
    assert!(problems[1].contains("aquarium-brain-rate is 1 to 10 decisions a second for each fish") && problems[3].contains("aquarium-brain-budget is 250 to 5000 us a step"), "{:?}", problems);
    assert_eq!(c.aquarium, d);
    // The water's and the sand's colours (000-APP-0175): on by default, each off on its own, written back; a wrong
    // value named, the default kept.
    assert_eq!((d.water, d.sand), (true, true));
    for (water, sand) in [(false, true), (true, false), (false, false), (true, true)] {
        let on = |b: bool| if b { "on" } else { "off" };
        let (c, problems) = Config::parse(&format!("aquarium-water = {}\naquarium-sand = {}", on(water), on(sand)));
        assert!(problems.is_empty(), "{:?}", problems);
        assert_eq!((c.aquarium.water, c.aquarium.sand), (water, sand));
        assert!(c.format().contains(&format!("aquarium-water = {}\naquarium-sand = {}\n", on(water), on(sand))), "{}", c.format());
        assert_eq!(Config::parse(&c.format()).0, c);
    }
    let (c, problems) = Config::parse("aquarium-water = black\naquarium-sand = no");
    assert_eq!(problems.len(), 2, "{:?}", problems);
    assert!(problems[0].contains("aquarium-water is on or off") && problems[1].contains("aquarium-sand is on or off"), "{:?}", problems);
    assert_eq!(c.aquarium, d);
    // The light's palette (000-APP-0181): bright when the key is missing, each read and written back; a wrong value
    // named, bright kept.
    assert_eq!(d.palette, aquarium::Palette::Bright);
    for palette in aquarium::Palette::ALL {
        let (c, problems) = Config::parse(&format!("aquarium-palette = {}", palette.name()));
        assert!(problems.is_empty(), "{:?}", problems);
        assert_eq!(c.aquarium, aquarium::Settings { palette, ..d });
        assert!(c.format().contains(&format!("aquarium-sand = on\naquarium-palette = {}\n", palette.name())), "{}", c.format());
        assert_eq!(Config::parse(&c.format()).0, c);
    }
    let (c, problems) = Config::parse("aquarium-palette = macbook");
    assert!(problems.len() == 1 && problems[0].contains("aquarium-palette is bright or soft"), "{:?}", problems);
    assert_eq!(c.aquarium, d);
    // The workload (000-APP-0180): auto, all the beams and normal detail when missing; each read and written back
    // alone, the others and the intelligence kept; a wrong value named, the default kept.
    assert_eq!((d.fish_cap, d.beams, d.detail), (None, 100, aquarium::Detail::Normal));
    for (line, want) in [("aquarium-fish-cap = 0", aquarium::Settings { fish_cap: Some(0), ..d }), ("aquarium-fish-cap = 32", aquarium::Settings { fish_cap: Some(32), ..d }),
                         ("aquarium-fish-cap = auto", d), ("aquarium-beams = 0", aquarium::Settings { beams: 0, ..d }), ("aquarium-beams = 35", aquarium::Settings { beams: 35, ..d }),
                         ("aquarium-detail = low", aquarium::Settings { detail: aquarium::Detail::Low, ..d }),
                         ("aquarium-detail = high", aquarium::Settings { detail: aquarium::Detail::High, ..d })] {
        let (c, problems) = Config::parse(line);
        assert!(problems.is_empty(), "{}: {:?}", line, problems);
        assert_eq!(c.aquarium, want, "{}", line);
        assert!(c.format().contains(&format!("{}\n", line)) || want == d, "{}", c.format());
        assert_eq!(Config::parse(&c.format()).0, c);
    }
    for (line, why) in [("aquarium-fish-cap = 33", "aquarium-fish-cap is auto or 0 to 32"), ("aquarium-fish-cap = many", "aquarium-fish-cap is auto or 0 to 32"),
                        ("aquarium-beams = 101", "aquarium-beams is 0 to 100 of each hundred"), ("aquarium-beams = -1", "aquarium-beams is 0 to 100 of each hundred"),
                        ("aquarium-detail = ultra", "aquarium-detail is low, normal or high")] {
        let (c, problems) = Config::parse(line);
        assert!(problems.len() == 1 && problems[0].contains(why), "{}: {:?}", line, problems);
        assert_eq!(c.aquarium, d, "{}", line);
    }
    // The tilt (100005-APP-0206): off when missing, each base read and written back, a wrong one named.
    assert_eq!(d.steer, aquarium::Steering::Off);
    assert!(d.always_swim && Config::parse("aquarium-steer = tilt-forward").0.aquarium.always_swim);
    for (word, on) in [("off", false), ("on", true)] {
        let (c, problems) = Config::parse(&format!("aquarium-always-swim = {}", word));
        assert!(problems.is_empty());
        assert_eq!(c.aquarium.always_swim, on);
        assert_eq!(Config::parse(&c.format()), (c, Vec::new()));
    }
    let (c, problems) = Config::parse("aquarium-always-swim = fast");
    assert!(c.aquarium.always_swim && problems.len() == 1);
    for steer in aquarium::Steering::ALL {
        let (c, problems) = Config::parse(&format!("aquarium-steer = {}", steer.name()));
        assert!(problems.is_empty(), "{:?}", problems);
        assert_eq!(c.aquarium, aquarium::Settings { steer, ..d });
        assert!(c.format().contains(&format!("\naquarium-steer = {}\n", steer.name())), "{}", c.format());
        assert_eq!(Config::parse(&c.format()).0, c);
    }
    let (c, problems) = Config::parse("aquarium-steer = gyro");
    assert!(problems.len() == 1 && problems[0].contains("aquarium-steer is off, tilt-forward or tilt-back"), "{:?}", problems);
    assert_eq!(c.aquarium, d);
    // The horizon (100005-APP-0214): along the screen when missing, each read and written back, a wrong one named.
    assert_eq!(d.horizon, aquarium::Horizon::Screen);
    for horizon in aquarium::Horizon::ALL {
        let (c, problems) = Config::parse(&format!("aquarium-horizon = {}", horizon.name()));
        assert!(problems.is_empty(), "{:?}", problems);
        assert_eq!(c.aquarium, aquarium::Settings { horizon, ..d });
        assert!(c.format().contains(&format!("\naquarium-horizon = {}\n", horizon.name())), "{}", c.format());
        assert_eq!(Config::parse(&c.format()).0, c);
    }
    let (c, problems) = Config::parse("aquarium-horizon = gravity");
    assert!(problems.len() == 1 && problems[0].contains("aquarium-horizon is screen or level"), "{:?}", problems);
    assert_eq!(c.aquarium, d);
    let (c, _) = Config::parse("aquarium-intelligence = on\naquarium-fish-cap = 4\naquarium-beams = 50\naquarium-detail = low");
    assert_eq!(c.aquarium, aquarium::Settings { intelligence: true, fish_cap: Some(4), beams: 50, detail: aquarium::Detail::Low, ..d });
    // wm at each boot (000-APP-0178): off by default, on and off read and written back; a wrong value named, off kept.
    assert!(!Config::default().desktop);
    for on in [true, false] {
        let (c, problems) = Config::parse(&format!("desktop = {}", if on { "on" } else { "off" }));
        assert!(problems.is_empty(), "{:?}", problems);
        assert_eq!(c, Config { desktop: on, ..Config::default() });
        assert!(c.format().contains(&format!("\ndesktop = {}\n", if on { "on" } else { "off" })), "{}", c.format());
        assert_eq!(Config::parse(&c.format()), (c.clone(), Vec::new()));
        // The shell reads what wm writes, its comment lines naming the key too.
        assert_eq!(shell_desktop::read(&c.format()), (on, None));
    }
    let (c, problems) = Config::parse("desktop = yes");
    assert!(!c.desktop && problems.len() == 1 && problems[0].contains("desktop is on or off"), "{:?}", problems);

    // Shown: the reef waits for wm's cells, then starts on them; a frame of 100 ms at 10 a second, and it moves.
    let read_nothing = &mut |_: &str| None;
    let config = Config { picture: Picture::Aquarium, aquarium: aquarium::Settings { seed: Some(7), ..d }, ..Config::default() };
    let (mut b, problem) = Backdrop::new(config.clone(), (1280, 800), read_nothing);
    assert!(problem.is_none() && b.scene.is_none() && b.shown() && !b.moving());
    b.render(&Info::default(), &glyph);
    assert!(b.cell(0, 0).is_none() && b.frame.iter().all(|&p| p == background::DARK || p != 0), "without its cells: the still frame");
    let cells = Cells { origin: (0, 16), size: (8, 16), cols: 160, rows: 48 };
    assert!(b.place(cells).is_none());
    assert!(b.started && b.moving() && b.interval() == 100);
    let scene = b.scene.as_ref().unwrap();
    assert_eq!((scene.seed, scene.grid().cols, scene.grid().rows), (7, 160, 48));
    b.advance(1000);
    assert_eq!(b.scene.as_ref().unwrap().world().steps, 8, "a second late: eight steps at most");
    b.render(&Info { seconds: Some(12 * 3600), ..Info::default() }, &glyph);
    // Every cell is the reef's glyph, under the information as bright as without it; over the cells under it go the
    // information's pixels with their edge round them, CLEAR between: the reef shows through, no box (000-APP-0171).
    let far = b.cell(10, 10).expect("the reef's cell");
    assert_eq!(far, *b.scene.as_ref().unwrap().grid().cell(10, 10).unwrap());
    assert!(!b.over(10, 10));
    let ((x, y, w, h), _, small) = layout(&b.config, b.width, b.height, b.unit, b.zoom).unwrap();
    let (col, row) = ((x + w / 2) * b.unit / 8, ((y + h / 2) * b.unit).saturating_sub(16) / 16);
    assert!(b.over(col, row), "under the information");
    let bare = Config { time: false, date: false, cpu: false, memory: false, battery: false, net: false, ..config.clone() };
    let (mut alone, _) = Backdrop::new(bare, (1280, 800), read_nothing);
    assert!(alone.place(cells).is_none());
    alone.advance(1000);
    alone.render(&Info::default(), &glyph);
    assert!((0..48).all(|r| (0..160).all(|c| alone.cell(c, r) == b.cell(c, r) && !alone.over(c, r))), "the reef under the information as without it");
    let (text, _, edge) = ink(b.config.info);
    let at = |px: usize, py: usize| b.frame[py * b.width + px];
    let near = |px: usize, py: usize| (py - small..=py + small).flat_map(move |yy| (px - small..=px + small).map(move |xx| (xx, yy)));
    let mut seen = [0usize; 3];
    for py in y - small..y + h + small {
        for px in x - small..x + w + small {
            let p = at(px, py);
            assert!(p == text || p == edge || p == CLEAR, "{:06X} at {} {}", p, px, py);
            seen[if p == text { 0 } else if p == edge { 1 } else { 2 }] += 1;
            if p == text { assert!(near(px, py).all(|(xx, yy)| at(xx, yy) != CLEAR), "the text's edge round {} {}", px, py); }
            if p == edge { assert!(near(px, py).any(|(xx, yy)| at(xx, yy) == text), "an edge {} {} away from the text", px, py); }
        }
    }
    assert!(seen.iter().all(|&n| n > 500) && seen[2] > seen[0], "text, edge and the reef between: {:?}", seen);
    // The same scale, other cells: the reef on them; paused, it holds; another background frees it.
    assert!(b.place(Cells { cols: 80, rows: 24, size: (16, 32), ..cells }).is_none());
    assert_eq!((b.scene.as_ref().unwrap().grid().cols, b.scene.as_ref().unwrap().grid().rows), (80, 24));
    let mut paused = config.clone();
    paused.aquarium.paused = true;
    assert!(b.change(paused.clone(), read_nothing).is_none() && b.scene.is_some() && !b.moving());
    b.started = false;
    paused.aquarium.motion = Motion::Travel;
    assert!(b.change(paused.clone(), read_nothing).is_none() && b.started, "another motion: the reef starts again");
    assert_eq!(b.scene.as_ref().unwrap().settings.motion, Motion::Travel);
    // fish-eye and showcase keep the reef and its fish, the camera turning there (000-APP-0172)
    paused.aquarium.paused = false;
    assert!(b.change(paused.clone(), read_nothing).is_none());
    b.advance(1000);
    let (steps, fish) = (b.scene.as_ref().unwrap().world().steps, b.scene.as_ref().unwrap().world().made);
    assert!(steps > 0);
    for motion in [Motion::FishEye, Motion::Showcase] {
        b.started = false;
        paused.aquarium.motion = motion;
        assert!(b.change(paused.clone(), read_nothing).is_none() && b.started, "{:?} said in the log", motion);
        let w = b.scene.as_ref().unwrap().world();
        assert_eq!((w.motion, w.steps, w.made), (motion, steps, fish), "the same reef");
    }
    assert!(b.change(Config::default(), read_nothing).is_none() && b.scene.is_none() && b.cell(10, 10).is_none(), "the pattern: the reef freed");
    assert!(b.change(config, read_nothing).is_none() && b.scene.is_some(), "the cells known: it starts at once");

    // Settings: the picture steps on to the aquarium; its rows take the image's and the pattern's places, on the
    // background's three pages (100005-APP-0214): the picture's, the time's and the computer's over it, and its motion.
    use settings::{page_rows, Outcome, Settings, MOTION, PICTURE, SCENE_ROWS, TIME};
    let combined = Config { picture: Picture::Combined("data/sky.png".into()), ..Config::default() };
    let mut s = Settings::new(&combined, (160, 50));
    assert_eq!(s.page, PICTURE);
    s.key(key(KEY_ENTER), &combined);
    let Outcome::Changed(chosen) = s.key(key(KEY_RIGHT), &combined) else { panic!("the picture row") };
    assert_eq!(chosen.picture, Picture::Aquarium);
    let rows = s.rows(&chosen);
    assert_eq!(rows[1..6].iter().map(|r| r.0).collect::<Vec<_>>(), SCENE_ROWS);
    assert!(rows[1].1.contains("< aquarium >") && rows[5].1.contains("< on >  a new reef at each start") && rows[18].1.contains("< 10 a second >"), "{:?}", rows);
    let names = |config: &Config, page: usize| page_rows(config, page).iter().map(|&r| settings::row_name(config, r)).collect::<Vec<_>>();
    assert_eq!(names(&chosen, PICTURE), ["Picture", "Fish", "Scene light", "Water", "Sand", "Palette", "Fish at most", "Beams", "Detail", "Icon fade"]);
    assert_eq!(names(&chosen, MOTION), ["Motion", "Camera", "Animation", "Frames", "Fish brain", "Runs on", "Decisions", "Budget", "Steering", "Always swim", "Horizon"]);
    let over = ["Brightness", "Time", "Seconds", "Time size", "Date", "CPU load", "Free memory", "Battery", "Network", "Text size", "Place", "Face"];
    assert_eq!((names(&chosen, TIME), names(&combined, TIME)), (Vec::from(over), Vec::from(over)));
    assert_eq!((names(&combined, PICTURE), names(&combined, MOTION)), (vec!["Picture", "Image file", "Pattern", "Contrast", "Complexity", "Icon fade"], vec!["Speed", "Frames"]));
    // Every row on one of the three pages, once.
    for config in [&chosen, &combined] {
        let mut all: Vec<usize> = [PICTURE, TIME, MOTION].iter().flat_map(|&p| page_rows(config, p)).collect();
        all.sort_unstable();
        assert_eq!(all, (0..s.rows(config).len()).collect::<Vec<_>>());
    }
    // The motion's page: Tab to the pages, down to it and into it, on its first row.
    s.key(key(KEY_TAB), &chosen);
    for _ in PICTURE..MOTION { s.key(key(KEY_DOWN), &chosen); }
    s.key(key(KEY_ENTER), &chosen);
    assert_eq!((s.page, s.row, s.on_pages), (MOTION, 1, false));
    let Outcome::Changed(travel) = s.key(key(KEY_RIGHT), &chosen) else { panic!("motion") };
    assert_eq!(travel.aquarium.motion, Motion::Travel);
    // On to fish-eye and showcase, and back round to the aquarium (000-APP-0172).
    let Outcome::Changed(eye) = s.key(key(KEY_RIGHT), &travel) else { panic!("motion") };
    let Outcome::Changed(show) = s.key(key(KEY_RIGHT), &eye) else { panic!("motion") };
    assert_eq!((eye.aquarium.motion, show.aquarium.motion), (Motion::FishEye, Motion::Showcase));
    let Outcome::Changed(round) = s.key(key(KEY_RIGHT), &show) else { panic!("motion") };
    assert_eq!(round.aquarium.motion, Motion::Aquarium);
    assert!(s.rows(&show)[1].1.contains("< showcase >  anemone 30 s, travel 45 s, a fish 40 s"), "{:?}", s.rows(&show)[1]);
    // First-person optics persist separately from the camera and its fish (205-MOB-0023).
    for cfg in [&eye, &show] {
        let mut page = Settings::new(cfg, (160, 50));
        assert_eq!(cfg.aquarium.lens, aquarium::Lens::Fisheye);
        // The motion page's last row (100005-APP-0214).
        assert_eq!(page_rows(cfg, MOTION).last(), Some(&settings::LENS_ROW));
        for _ in PICTURE..MOTION { page.key(key(KEY_DOWN), cfg); }
        page.key(key(KEY_ENTER), cfg);
        for _ in 1..row_count(cfg, MOTION) { page.key(key(KEY_DOWN), cfg); }
        assert_eq!((page.page, page.row), (MOTION, settings::LENS_ROW));
        assert_eq!(page.rows(cfg)[page.row].0, "Eye lens");
        let Outcome::Changed(normal) = page.key(key(KEY_LEFT), cfg) else { panic!("lens") };
        assert_eq!(normal.aquarium, aquarium::Settings { lens: aquarium::Lens::Normal, ..cfg.aquarium });
        assert_eq!(Config::parse(&normal.format()), (normal.clone(), vec![]));
        assert_eq!(page.key(key(KEY_RIGHT), &normal), Outcome::Changed(cfg.clone()));
    }
    let (bad, problems) = Config::parse("aquarium-lens = broken");
    assert_eq!(bad.aquarium.lens, aquarium::Lens::Fisheye);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("aquarium-lens"));
    // fish-eye's Camera row chooses the fish: auto, then the live fish's numbers in order, and round again.
    assert!(s.rows(&eye)[1].1.contains("< fish-eye >") && s.rows(&eye)[2].0 == "Follow" && settings::row_name(&eye, 2) == "Follow");
    s.key(key(KEY_DOWN), &eye);
    assert_eq!(s.key(key(KEY_RIGHT), &eye), Outcome::Stay, "no fish known yet");
    assert_eq!(s.message.as_deref(), Some("No fish here to follow yet: auto takes the nearest that comes"));
    s.fish = (Some(3), vec![1, 3, 5]);
    assert_eq!(s.rows(&eye)[2].1, "< auto >  the nearest fish: fish 3 of 3");
    let Outcome::Changed(one) = s.key(key(KEY_RIGHT), &eye) else { panic!("follow") };
    let Outcome::Changed(three) = s.key(key(KEY_RIGHT), &one) else { panic!("follow") };
    assert_eq!((one.aquarium.follow, three.aquarium.follow), (aquarium::Follow::Number(1), aquarium::Follow::Number(3)));
    assert_eq!(s.rows(&three)[2].1, "< fish 3 >  of 3 fish here");
    assert_eq!(s.rows(&one)[2].1, "< fish 1 >  not here: fish 3 instead");
    let Outcome::Changed(five) = s.key(key(KEY_LEFT), &eye) else { panic!("follow") };
    assert_eq!(five.aquarium.follow, aquarium::Follow::Number(5));
    let Outcome::Changed(auto) = s.key(key(KEY_RIGHT), &five) else { panic!("follow") };
    assert_eq!(auto.aquarium.follow, aquarium::Follow::Auto);
    let gone = Config { aquarium: aquarium::Settings { follow: aquarium::Follow::Number(4), ..eye.aquarium }, ..eye.clone() };
    let Outcome::Changed(next) = s.key(key(KEY_RIGHT), &gone) else { panic!("follow") };
    assert_eq!(next.aquarium.follow, aquarium::Follow::Number(5), "a number no fish has: the next that is here");
    s.key(key(KEY_UP), &eye);
    s.key(key(KEY_DOWN), &travel);
    let mut held = travel.clone();
    held.aquarium.speed = 0;
    assert_eq!(s.key(key(KEY_LEFT), &held), Outcome::Stay);
    assert_eq!(s.message.as_deref(), Some("Camera is at its lowest already: 0"));
    s.key(key(KEY_DOWN), &travel);
    let Outcome::Changed(paused) = s.key(key(KEY_ENTER), &travel) else { panic!("animation") };
    assert!(paused.aquarium.paused);

    // The fish's intelligence (000-APP-0174) and the tilt on the motion's page, the colours and the workload on the
    // picture's; each key of its own.
    use settings::{row_count, COLOUR_ROWS, HORIZON_ROW, MIND_ROW, MIND_ROWS, ROWS, STEER_ROW, STEER_ROWS, WATER_ROW, WORK_ROW, WORK_ROWS};
    assert_eq!((row_count(&travel, PICTURE), row_count(&travel, TIME), row_count(&travel, MOTION), row_count(&Config::default(), MOTION)), (10, 12, 11, 2));
    let rows = s.rows(&travel);
    assert_eq!(rows.len(), ROWS.len() + COLOUR_ROWS.len() + MIND_ROWS.len() + WORK_ROWS.len() + STEER_ROWS.len() + 1);
    assert_eq!(rows[MIND_ROW..WORK_ROW].iter().map(|r| r.0).collect::<Vec<_>>(), MIND_ROWS);
    assert_eq!(rows[WORK_ROW..STEER_ROW].iter().map(|r| r.0).collect::<Vec<_>>(), WORK_ROWS);
    assert_eq!(rows[STEER_ROW..=HORIZON_ROW].iter().map(|r| r.0).collect::<Vec<_>>(), STEER_ROWS);
    // The water's and the sand's colours (000-APP-0175), each a box of its own.
    assert_eq!(rows[WATER_ROW..MIND_ROW].iter().map(|r| (r.0, r.1.as_str())).collect::<Vec<_>>(),
               [("Water", "[x]  the water's blues"), ("Sand", "[x]  the sea floor's sand colour"), ("Palette", "< bright >  deeper water between the beams")]);
    assert_eq!(rows[MIND_ROW..WORK_ROW].iter().map(|r| r.1.as_str()).collect::<Vec<_>>(),
               ["< off >  the fish steer by their rules", "< cpu >", "< 4 a second >  for each fish, 1 to 10", "< 2000 us a step >  250 to 5000"]);
    let top = |s: &Settings, config: &Config| {
        let mut cells = vec![Cell::BLANK; 160 * 50];
        let mut grid = Grid::new(&mut cells, 160, 50);
        s.draw(&mut grid, &DARK, config);
        let inner = s.area().inner();
        (inner.y..inner.bottom()).map(|y| (inner.x..inner.right()).map(|x| grid.get(x, y).ch).collect::<String>()).collect::<Vec<_>>()
    };
    assert!(top(&s, &travel)[0].contains("The background's motion, kept in data/wm.conf:") && !top(&s, &travel)[0].contains("more rows"), "{:?}", top(&s, &travel)[0]);
    for _ in 0..30 { s.key(key(KEY_DOWN), &travel); }
    // The horizon (100005-APP-0214), the last row: along the screen, then level, and round again; no sensor said.
    assert_eq!((s.row, settings::row_name(&travel, s.row)), (HORIZON_ROW, "Horizon"));
    assert_eq!(s.rows(&travel)[HORIZON_ROW].1, "< screen >  along the screen");
    let Outcome::Changed(level) = s.key(key(KEY_RIGHT), &travel) else { panic!("horizon") };
    assert_eq!(level.aquarium, aquarium::Settings { horizon: aquarium::Horizon::Level, ..travel.aquarium });
    assert_eq!(s.rows(&level)[HORIZON_ROW].1, "< level >  level with the ground as the phone turns; no tilt sensor here");
    s.tilt = true;
    assert_eq!(s.rows(&level)[HORIZON_ROW].1, "< level >  level with the ground as the phone turns");
    s.tilt = false;
    let Outcome::Changed(screen) = s.key(key(KEY_LEFT), &level) else { panic!("horizon back") };
    assert_eq!(screen.aquarium, travel.aquarium);
    s.key(key(KEY_UP), &travel);
    assert_eq!((s.row, settings::row_name(&travel, s.row)), (settings::SWIM_ROW, "Always swim"));
    assert!(s.rows(&travel)[s.row].1.starts_with("[x]"));
    let Outcome::Changed(stops) = s.key(key(KEY_RIGHT), &travel) else { panic!("scheduled stops") };
    assert_eq!(stops.aquarium, aquarium::Settings { always_swim: false, ..travel.aquarium });
    assert!(s.rows(&stops)[s.row].1.starts_with("[ ]"));
    let Outcome::Changed(swim) = s.key(key(KEY_LEFT), &stops) else { panic!("continuous swimming") };
    assert_eq!(swim, travel);
    // The tilt (100005-APP-0206): off, then forward and back, the others kept; no sensor said.
    s.key(key(KEY_UP), &travel);
    assert_eq!((s.row, settings::row_name(&travel, s.row)), (STEER_ROW, "Steering"));
    assert_eq!(s.rows(&travel)[STEER_ROW].1, "< off >  the fish and the camera swim by themselves");
    let Outcome::Changed(forward) = s.key(key(KEY_RIGHT), &travel) else { panic!("steer") };
    assert_eq!(forward.aquarium, aquarium::Settings { steer: aquarium::Steering::Forward, ..travel.aquarium });
    assert_eq!(s.rows(&forward)[STEER_ROW].1, "< tilt-forward >  the phone held 45 degrees forward, sitting: a fish in fish-eye, the camera in travel; no tilt sensor here");
    let Outcome::Changed(back) = s.key(key(KEY_LEFT), &travel) else { panic!("steer back") };
    s.tilt = true;
    assert_eq!(s.rows(&back)[STEER_ROW].1, "< tilt-back >  the phone held 45 degrees back, lying: a fish in fish-eye, the camera in travel");
    s.tilt = false;
    s.key(key(KEY_UP), &travel);
    assert_eq!((s.row, settings::row_name(&travel, s.row)), (MIND_ROW + 3, "Budget"));
    let Outcome::Changed(less) = s.key(key(KEY_LEFT), &travel) else { panic!("budget") };
    assert_eq!(less.aquarium.brain_budget, 1500);
    let most = Config { aquarium: aquarium::Settings { brain_budget: 5000, ..travel.aquarium }, ..travel.clone() };
    assert_eq!(s.key(key(KEY_RIGHT), &most), Outcome::Stay);
    assert_eq!(s.message.as_deref(), Some("Budget is at its highest already: 5000 us a step"));
    s.key(key(KEY_UP), &travel);
    let Outcome::Changed(faster) = s.key(key(KEY_RIGHT), &travel) else { panic!("rate") };
    assert_eq!(faster.aquarium.brain_rate, 5);
    let slowest = Config { aquarium: aquarium::Settings { brain_rate: 1, ..travel.aquarium }, ..travel.clone() };
    assert_eq!(s.key(key(KEY_LEFT), &slowest), Outcome::Stay);
    assert_eq!(s.message.as_deref(), Some("Decisions is at its lowest already: 1 a second"));
    s.key(key(KEY_UP), &travel);
    let Outcome::Changed(npu) = s.key(key(KEY_RIGHT), &travel) else { panic!("backend") };
    assert_eq!(npu.aquarium.brain, aquarium::Backend::Npu);
    assert_eq!(s.rows(&npu)[MIND_ROW + 1].1, "< npu >  refused: MIND Core has no NPU backend yet");
    s.key(key(KEY_UP), &travel);
    let Outcome::Changed(on) = s.key(key(KEY_ENTER), &travel) else { panic!("intelligence") };
    assert!(on.aquarium.intelligence && (on.aquarium.motion, on.aquarium.brain) == (travel.aquarium.motion, travel.aquarium.brain));
    assert_eq!(s.rows(&on)[MIND_ROW].1, "< on >  a model steers the fish, at its cost");
    // A click on a row drawn changes it: the intelligence off again.
    let inner = s.area().inner();
    let at = page_rows(&on, MOTION).iter().position(|&r| r == MIND_ROW).unwrap();
    let Outcome::Changed(off) = s.click(inner.x + 20, inner.y + 1 + at, &on) else { panic!("the click") };
    assert!(!off.aquarium.intelligence);
    // The picture's page, from the heading's click: the workload (000-APP-0180), each alone, the intelligence's kept.
    s.click(inner.x + 2, inner.y, &travel);
    assert_eq!((s.page, s.on_pages), (PICTURE, true));
    s.key(key(KEY_ENTER), &travel);
    for _ in 0..30 { s.key(key(KEY_DOWN), &travel); }
    assert_eq!(settings::row_name(&travel, s.row), "Icon fade");
    s.key(key(KEY_UP), &travel);
    assert_eq!((s.row, settings::row_name(&travel, s.row)), (settings::WORK_ROW + 2, "Detail"));
    assert_eq!(s.rows(&travel)[settings::WORK_ROW + 2].1, "< normal >  a point for each cell a fish covers");
    let Outcome::Changed(high) = s.key(key(KEY_RIGHT), &travel) else { panic!("detail") };
    assert_eq!(high.aquarium, aquarium::Settings { detail: aquarium::Detail::High, ..travel.aquarium });
    let Outcome::Changed(low) = s.key(key(KEY_LEFT), &travel) else { panic!("detail down") };
    assert_eq!(s.rows(&low)[settings::WORK_ROW + 2].1, "< low >  fewer points on each fish: cheaper");
    s.key(key(KEY_UP), &travel);
    assert_eq!(settings::row_name(&travel, s.row), "Beams");
    let Outcome::Changed(fewer) = s.key(key(KEY_LEFT), &travel) else { panic!("beams") };
    assert_eq!(fewer.aquarium, aquarium::Settings { beams: 90, ..travel.aquarium });
    assert_eq!(s.key(key(KEY_RIGHT), &travel), Outcome::Stay);
    assert_eq!(s.message.as_deref(), Some("Beams is at its highest already: 100 of 100"));
    let none = Config { aquarium: aquarium::Settings { beams: 0, ..travel.aquarium }, ..travel.clone() };
    assert_eq!(s.rows(&none)[settings::WORK_ROW + 1].1, "< 0 of 100 >  of the light's beams, each with its pool on the sand");
    s.key(key(KEY_UP), &travel);
    assert_eq!(settings::row_name(&travel, s.row), "Fish at most");
    assert_eq!(s.rows(&travel)[settings::WORK_ROW].1, "< auto >  as many as Fish brings; 3 here now");
    let Outcome::Changed(capped) = s.key(key(KEY_RIGHT), &travel) else { panic!("cap") };
    assert_eq!(capped.aquarium, aquarium::Settings { fish_cap: Some(0), ..travel.aquarium });
    let twelve = Config { aquarium: aquarium::Settings { fish_cap: Some(12), ..travel.aquarium }, ..travel.clone() };
    let Outcome::Changed(more) = s.key(key(KEY_RIGHT), &twelve) else { panic!("cap up") };
    assert_eq!((more.aquarium.fish_cap, s.rows(&more)[settings::WORK_ROW].1.as_str()), (Some(16), "< 16 >  3 here now"));
    assert_eq!(s.key(key(KEY_LEFT), &travel), Outcome::Stay);
    assert_eq!(s.message.as_deref(), Some("Fish at most is at its lowest already: auto"));
    // The light's palette (000-APP-0181), bright by default, cycled either way, nothing else changed.
    s.key(key(KEY_UP), &travel);
    assert_eq!(settings::row_name(&travel, s.row), "Palette");
    let Outcome::Changed(soft) = s.key(key(KEY_RIGHT), &travel) else { panic!("palette") };
    assert_eq!(soft.aquarium, aquarium::Settings { palette: aquarium::Palette::Soft, ..travel.aquarium });
    assert_eq!(s.rows(&soft)[settings::PALETTE_ROW].1, "< soft >  brighter light over all the water");
    let Outcome::Changed(back) = s.key(key(KEY_LEFT), &soft) else { panic!("palette back") };
    assert_eq!(back.aquarium, travel.aquarium);
    s.key(key(KEY_UP), &travel);
    let Outcome::Changed(sandless) = s.key(key(KEY_ENTER), &travel) else { panic!("sand") };
    assert!(!sandless.aquarium.sand && sandless.aquarium.water && sandless.aquarium.motion == travel.aquarium.motion);
    assert_eq!(s.rows(&sandless)[WATER_ROW + 1].1, "[ ]  the water's colour over the sea floor");
    s.key(key(KEY_UP), &travel);
    let Outcome::Changed(black) = s.key(key(KEY_RIGHT), &travel) else { panic!("water") };
    assert!(!black.aquarium.water && black.aquarium.sand);
    assert_eq!((settings::row_name(&black, s.row), s.rows(&black)[WATER_ROW].1.as_str()), ("Water", "[ ]  black water"));
    // Drawn: the page's rows in its order under its title, all of them at this size.
    let lines = top(&s, &travel);
    assert!(lines[0].contains("The desktop background, kept in data/wm.conf:") && !lines[0].contains("more rows"), "{:?}", lines[0]);
    for (at, &id) in page_rows(&travel, PICTURE).iter().enumerate() {
        let drawn: String = format!("{:<11} {}", s.rows(&travel)[id].0, s.rows(&travel)[id].1).chars().take(40).collect();
        assert!(lines[1 + at].contains(&drawn), "{:?}", lines[1 + at]);
    }
    // The pages' column: the background's three under its heading, indented, the system's after them.
    assert_eq!(lines[..9].iter().map(|l| l.chars().take(16).collect::<String>().trim_end().to_string()).collect::<Vec<_>>(),
               [" Background", "   Picture", "   Time and CPU", "   Motion", " Keyboard", " Date and time", " Network", " Sound", " Screen"]);
    // Another picture: its rows only, the chosen row back within them.
    s.key(key(KEY_UP), &Config::default());
    assert!(!top(&s, &Config::default())[0].contains("more rows") && settings::row_name(&Config::default(), s.row) == "Picture", "{}", s.row);
    // The time's page: its first row, a box ticked by Enter.
    s.key(key(KEY_TAB), &Config::default());
    s.key(key(KEY_DOWN), &Config::default());
    s.key(key(KEY_ENTER), &Config::default());
    assert_eq!((s.page, settings::row_name(&Config::default(), s.row)), (TIME, "Brightness"));
    s.key(key(KEY_DOWN), &Config::default());
    let Outcome::Changed(timeless) = s.key(key(KEY_ENTER), &Config::default()) else { panic!("time") };
    assert!(!timeless.time && Config { time: true, ..timeless.clone() } == Config::default());
    assert!(top(&s, &Config::default())[0].contains("Shown over the background, kept in data/wm.conf:"));
}


// Over the aquarium the information has an edge instead of a box (000-APP-0171): the shadow's colour, darker than the
// text at every brightness but 0, where neither is seen.
#[test]
fn the_information_over_the_aquarium_has_an_edge() {
    use background::{outline, CLEAR};
    let light = |c: u32| (c >> 16 & 0xFF) + (c >> 8 & 0xFF) + (c & 0xFF);
    assert!((5..=100).step_by(5).all(|info| light(ink(info).2) + if info < 30 { 1 } else { 150 } <= light(ink(info).0)), "{:?}", (5..=100).step_by(5).map(ink).collect::<Vec<_>>());
    assert_eq!(ink(0).0, ink(0).2);
    // A dot of 2 × 2 on a clear frame of 8 × 8: its edge 1 wide round it, aslant too; a pixel drawn stays, and nothing
    // outside the rectangle and its edge is looked at.
    let mut f = vec![CLEAR; 64];
    for (x, y) in [(3, 3), (4, 3), (3, 4), (4, 4)] { f[y * 8 + x] = 1; }
    (f[5 * 8 + 5], f[0]) = (2, 2);
    outline(&mut f, 8, 8, (3, 3, 2, 2), 1, 9);
    for y in 0..8 {
        for x in 0..8 {
            let want = match (x, y) {
                (3..=4, 3..=4) => 1,
                (5, 5) | (0, 0) => 2,
                (2..=5, 2..=5) => 9,
                _ => CLEAR,
            };
            assert_eq!(f[y * 8 + x], want, "{} {}", x, y);
        }
    }
}
#[test]
fn the_speed_sets_how_often_and_how_far_the_pattern_moves() {
    let read_nothing = &mut |_: &str| None;
    let (mut b, _) = Backdrop::new(Config::default(), (64, 32), read_nothing);
    assert_eq!(b.interval(), 500);
    // Speed 1: a table step each half second, as before; the milliseconds between frames carried over.
    for _ in 0..4 { b.advance(250); }
    assert_eq!(b.phase, 16);
    for _ in 0..3 { b.advance(21); }
    assert_eq!(b.phase, 17);
    let mut fast = Config::default();
    fast.speed = 20;
    let (mut b, _) = Backdrop::new(fast.clone(), (64, 32), read_nothing);
    assert_eq!(b.interval(), 50);
    b.advance(1000);
    assert_eq!(b.phase, 320);
    fast.speed = 3;
    assert_eq!(Backdrop::new(fast, (64, 32), read_nothing).0.interval(), 166);
}

#[test]
fn frame_ms_sets_the_time_between_the_patterns_frames_and_not_its_pace() {
    // MOB's ask for the H5, whose one buffer is scanned out while it is written: fewer frames of a moving background.
    let read_nothing = &mut |_: &str| None;
    let (c, problems) = Config::parse("frame-ms = 5000\n");
    assert!(problems.is_empty() && c.frame_ms == Some(5000), "{:?}", problems);
    assert_eq!(Config::parse(&c.format()).0, c, "written and read back");
    assert!(Config::default().format().contains("frame-ms = auto\n"));
    assert_eq!(Config::parse("frame-ms = auto").0.frame_ms, None);
    for wrong in ["frame-ms = 10", "frame-ms = 60001", "frame-ms = fast"] {
        assert!(Config::parse(wrong).1.iter().any(|p| p.contains("frame-ms is auto or 50 to 60000")), "{wrong}");
    }
    // The time between frames is the one set, whatever the speed; the pattern moves as far in a second as before.
    let mut set = c.clone();
    set.speed = 20;
    let (mut b, _) = Backdrop::new(set, (64, 32), read_nothing);
    assert_eq!(b.interval(), 5000);
    b.advance(1000);
    assert_eq!(b.phase, 320, "speed 20's pace kept");
    assert_eq!(Backdrop::new(Config::default(), (64, 32), read_nothing).0.interval(), 500, "auto: 500 / speed");
}

// A BMP of `w` × `h` 24-bit pixels, rows from the bottom (`down` false) or from the top.
fn bmp(w: usize, h: usize, down: bool, pixel: impl Fn(usize, usize) -> u32) -> Vec<u8> {
    let stride = (w * 3 + 3) & !3;
    let mut out = vec![0u8; 54 + stride * h];
    out[..2].copy_from_slice(b"BM");
    out[10..14].copy_from_slice(&54u32.to_le_bytes());
    out[14..18].copy_from_slice(&40u32.to_le_bytes());
    out[18..22].copy_from_slice(&(w as i32).to_le_bytes());
    out[22..26].copy_from_slice(&(if down { -(h as i32) } else { h as i32 }).to_le_bytes());
    out[26..28].copy_from_slice(&1u16.to_le_bytes());
    out[28..30].copy_from_slice(&24u16.to_le_bytes());
    for y in 0..h {
        let row = 54 + stride * if down { y } else { h - 1 - y };
        for x in 0..w { let p = pixel(x, y); out[row + x * 3..row + x * 3 + 3].copy_from_slice(&[p as u8, (p >> 8) as u8, (p >> 16) as u8]); }
    }
    out
}

#[test]
fn an_image_covers_the_desktop() {
    // 4 × 2: red on the left half, blue on the right; a 2:1 frame takes it whole, scaled twice.
    let image = |down| bmp(4, 2, down, |x, y| if x < 2 { 0xFF0000 } else { 0x0000FF + y as u32 * 0x100 });
    for down in [false, true] {
        let mut frame = vec![0u32; 8 * 4];
        assert_eq!(cover(&image(down), &mut frame, 8, 4), Ok(()));
        assert_eq!(frame[0], 0xFF0000);
        assert_eq!(frame[7], 0x0000FF);
        assert_eq!(frame[3 * 8 + 7], 0x0001FF, "the bottom row is the image's second");
    }
    // A square frame cuts the sides: the middle two columns are left.
    let mut frame = vec![0u32; 4 * 4];
    cover(&image(false), &mut frame, 4, 4).unwrap();
    assert_eq!((frame[0], frame[3]), (0xFF0000, 0x0000FF));
    // Shrunk, each frame pixel the average of those it covers: 8 × 4 of stripes into 2 × 1.
    let stripes = bmp(8, 4, false, |x, _| if x % 2 == 0 { 0x204060 } else { 0x406080 });
    let mut small = vec![0u32; 2];
    cover(&stripes, &mut small, 2, 1).unwrap();
    assert_eq!(small, [0x305070, 0x305070]);
    // Not a picture it reads, or one cut short: refused, and why.
    assert_eq!(cover(b"%PDF", &mut frame, 4, 4), Err("not a BMP, PNG, GIF, WebP or JPEG"));
    assert_eq!(cover(b"RIFF", &mut frame, 4, 4), Err("a picture cut short"));
    assert_eq!(cover(b"GIF89a", &mut frame, 4, 4), Err("a picture cut short"));
    let short = image(false);
    assert!(cover(&short[..short.len() - 4], &mut frame, 4, 4).is_err());
    assert!(cover(&[0x89, b'P', b'N', b'G'], &mut frame, 4, 4).is_err());
    assert!(cover(&[0xFF, 0xD8, 0xFF], &mut frame, 4, 4).is_err());
}

// The pictures of tests/data/images (tests/image_host.rs): what each covers a frame with.
fn picture(name: &str) -> Vec<u8> { std::fs::read(format!("tests/data/images/{}", name)).unwrap() }

#[test]
fn png_and_jpeg_pictures_cover_the_desktop() {
    // 40 × 24 pictures into 80 × 48: each pixel twice each way, as the picture has it (JPEG: nearly).
    let small = |x: usize, y: usize| (((x * 6) & 255) << 16 | ((y * 10) & 255) << 8 | ((x + y) * 4) & 255) as u32;
    let error = |frame: &[u32]| -> f64 {
        let sum: u32 = frame.iter().enumerate().map(|(i, &p)| { let q = small(i % 80 / 2, i / 80 / 2); [16, 8, 0].iter().map(|&s| (p >> s & 255).abs_diff(q >> s & 255)).sum::<u32>() }).sum();
        sum as f64 / (frame.len() * 3) as f64
    };
    for (name, bound) in [("rgb.png", 0.0), ("rgba.png", 0.0), ("woven8.png", 0.0), ("444.jpg", 3.0), ("plain.jpg", 4.0)] {
        let mut frame = vec![0u32; 80 * 48];
        assert_eq!(cover(&picture(name), &mut frame, 80, 48), Ok(()), "{}", name);
        assert!(error(&frame) <= bound, "{}: {:.2}", name, error(&frame));
    }
    // A GIF picture as large as the desktop (000-APP-0387), as Pillow decodes it.
    let mut frame = vec![0u32; 160 * 96];
    assert_eq!(cover(&picture("noise.gif"), &mut frame, 160, 96), Ok(()));
    assert_eq!(frame.iter().flat_map(|dot| [(dot >> 16) as u8, (dot >> 8) as u8, *dot as u8]).collect::<Vec<_>>(), picture("noise.gif.rgb"));
    // And a WebP (000-APP-0391), as libwebp does.
    assert_eq!(cover(&picture("rough.webp"), &mut frame, 160, 96), Ok(()));
    assert_eq!(frame.iter().flat_map(|dot| (dot | 0xFF00_0000).to_be_bytes()).collect::<Vec<_>>(), picture("rough.webp.argb"));
    // A larger picture shrunk: 160 × 96 into 40 × 24, each frame pixel the average of 4 × 4 (the JPEG's: as libjpeg
    // decodes it, tests/data/images/big444.jpg.rgb).
    let (mut png_frame, mut jpeg_frame) = (vec![0u32; 40 * 24], vec![0u32; 40 * 24]);
    cover(&picture("big.png"), &mut png_frame, 40, 24).unwrap();
    cover(&picture("big444.jpg"), &mut jpeg_frame, 40, 24).unwrap();
    let big = |x: usize, y: usize| { let n = (x * 7919 + y * 104_729 + x * y * 31) % 251; (((x * 3 + n / 8) & 255) << 16 | ((y * 5 + n / 4) & 255) << 8 | n & 255) as u32 };
    let decoded = picture("big444.jpg.rgb");
    let reference = |x: usize, y: usize| { let at = (y * 160 + x) * 3; (decoded[at] as u32) << 16 | (decoded[at + 1] as u32) << 8 | decoded[at + 2] as u32 };
    for (i, (&p, &j)) in png_frame.iter().zip(&jpeg_frame).enumerate() {
        let (fx, fy) = (i % 40, i / 40);
        let mean = |pixel: &dyn Fn(usize, usize) -> u32, s: u32| (0..16).map(|k| pixel(fx * 4 + k % 4, fy * 4 + k / 4) >> s & 255).sum::<u32>() / 16;
        for s in [16, 8, 0] {
            assert_eq!(p >> s & 255, mean(&big, s), "({}, {})", fx, fy);
            assert!((j >> s & 255).abs_diff(mean(&reference, s)) <= 1, "({}, {}): {:x}", fx, fy, j);
        }
    }
    // A progressive JPEG is the picture its baseline twin is (266-APP-0277).
    let (mut plain, mut progressive) = (vec![0u32; 80 * 48], vec![1u32; 80 * 48]);
    assert_eq!((cover(&picture("plain.jpg"), &mut plain, 80, 48), cover(&picture("progressive.jpg"), &mut progressive, 80, 48)), (Ok(()), Ok(())));
    assert!(plain == progressive);
    // Through the backdrop: still, and a notice naming the file and why when it cannot be used.
    let (b, problem) = Backdrop::new(Config::parse("background = image sky.png").0, (80, 48), &mut |_| Some(picture("rgb.png")));
    assert!(problem.is_none() && !b.moving());
    let (b, problem) = Backdrop::new(Config::parse("background = image old.jpg").0, (80, 48), &mut |_| Some(picture("progressive.jpg")[..630].to_vec()));
    assert_eq!(problem.as_deref(), Some("old.jpg: a JPEG cut short; the pattern instead"));
    assert!(b.moving());
}

// 000-APP-0068: the time without its seconds is narrower; the time's digits and the other lines have sizes of their own.
#[test]
fn the_time_and_the_lines_have_their_sizes() {
    let only_time = Config { date: false, cpu: false, memory: false, ..Config::default() };
    let ((_, _, w, h), big, _) = layout(&only_time, 1280, 800, 1, 100).unwrap();
    assert_eq!((w, h, big), (8 * 8 * 6, 16 * 6, 6), "HH:MM:SS at the first size");
    let ((_, _, w, _), _, _) = layout(&Config { seconds: false, ..only_time.clone() }, 1280, 800, 1, 100).unwrap();
    assert_eq!(w, 5 * 8 * 6, "HH:MM");
    for (size, digits) in [(50, 3), (75, 4), (100, 6), (200, 12), (300, 18)] {
        let (_, big, small) = layout(&Config { time_size: size, ..Config::default() }, 2560, 1600, 1, 100).unwrap();
        assert_eq!((big, small), (digits, 2), "time-size {}", size);
    }
    for (size, pixels) in [(50, 1), (100, 2), (150, 3), (300, 6)] {
        let (_, big, small) = layout(&Config { text_size: size, ..Config::default() }, 2560, 1600, 1, 100).unwrap();
        assert_eq!((big, small), (6, pixels), "text-size {}", size);
    }
    // The CPU graph follows the other lines' size: 24 glyphs wide, as wide as HH:MM:SS at the first sizes.
    let cpu = Config { time: false, date: false, memory: false, ..Config::default() };
    let ((_, _, w, _), _, _) = layout(&cpu, 1280, 800, 1, 100).unwrap();
    let ((_, _, w2, _), _, _) = layout(&Config { text_size: 50, ..cpu.clone() }, 1280, 800, 1, 100).unwrap();
    assert_eq!((w, w2), (24 * 8 * 2, 24 * 8));
    // Drawn: the time's line without the seconds, at the size asked.
    let info = Info { seconds: Some(20 * 3600 + 5 * 60 + 9), ..Info::default() };
    let mut frame = vec![0u32; 1280 * 800];
    overlay(&mut frame, 1280, 800, 1, 100, &Config { seconds: false, ..only_time.clone() }, &info, &glyph);
    let ((x, y, w, h), _, _) = layout(&Config { seconds: false, ..only_time.clone() }, 1280, 800, 1, 100).unwrap();
    let inked = |x0: usize, x1: usize| (y..y + h).any(|py| (x0..x1).any(|px| frame[py * 1280 + px] != 0));
    assert!(inked(x, x + w) && !inked(x + w + 8, 1280), "five glyphs, nothing right of them");
}

// 000-APP-0069: the analog face, a dial with hands and gauges of the CPU load and the memory in use.
#[test]
fn the_analog_face_has_a_dial_and_gauges() {
    assert_eq!(Config::default().face, Face::Digital);
    let analog = Config { face: Face::Analog, ..Config::default() };
    assert!(analog.format().contains("\nface = analog\n"), "{}", analog.format());
    assert_eq!(Config::parse(&analog.format()).0, analog);
    assert_eq!(Config::parse("face = round").1.len(), 1);
    assert_eq!((used_percent(Some(25), Some(100)), used_percent(Some(0), Some(100)), used_percent(Some(5), None), used_percent(Some(9), Some(0))), (Some(75), Some(100), None, None));
    // The block: the dial (its radius in place of the glyph scale), the date, the two gauges side by side.
    let ((x, y, w, h), radius, small) = layout(&analog, 1280, 800, 1, 100).unwrap();
    assert_eq!((radius, small), (72, 2));
    assert!(w >= 2 * 72 && w >= 2 * 8 * 8 * 2 + 16 && h >= 2 * 72 + 16 * 2 + 56, "{} {}", w, h);
    assert_eq!((x + w, y + h), (1280 - 32, 800 - 32));
    let ((_, _, _, h2), radius2, _) = layout(&Config { time_size: 200, ..analog.clone() }, 1280, 800, 1, 100).unwrap();
    assert!(radius2 == 144 && h2 > h);
    // Drawn at 3:00:00 with the CPU at 50 % and three quarters of the memory in use: the hour hand points right, the
    // minute hand up; the CPU gauge is lit to its top, the memory's beyond it.
    let only_dial = Config { date: false, cpu: false, memory: false, ..analog.clone() };
    let ((dx, dy, _, _), r, _) = layout(&only_dial, 1280, 800, 1, 100).unwrap();
    let mut frame = vec![0u32; 1280 * 800];
    overlay(&mut frame, 1280, 800, 1, 100, &only_dial, &Info { seconds: Some(3 * 3600), ..Info::default() }, &glyph);
    let (cx, cy) = (dx + r, dy + r);
    let lit = |frame: &[u32], x: usize, y: usize| frame[y * 1280 + x] != 0;
    assert!(lit(&frame, cx + r / 3, cy) && !lit(&frame, cx - r / 3, cy), "the hour hand to the right");
    assert!(lit(&frame, cx, cy - r / 2) && !lit(&frame, cx, cy + r / 2), "the minute hand up");
    assert!(lit(&frame, cx, dy + 1) && lit(&frame, dx + 1, cy), "the rim");
    let gauges = Config { time: false, date: false, ..analog.clone() };
    let ((gx, gy, _, _), _, small) = layout(&gauges, 1280, 800, 1, 100).unwrap();
    let mut frame = vec![0u32; 1280 * 800];
    overlay(&mut frame, 1280, 800, 1, 100, &gauges, &Info { cpu: &[50], free: Some(25), total: Some(100), ..Info::default() }, &glyph);
    let (colour, _, _) = ink(gauges.info);
    let gauge = 56;
    let cell = (2 * gauge).max(8 * 8 * small);
    let top = |i: usize| (gx + i * (cell + 16) + cell / 2, gy + 3);
    let right = |i: usize| (gx + i * (cell + 16) + cell / 2 + gauge - 4, gy + gauge - 1);
    let at = |frame: &[u32], (x, y): (usize, usize)| frame[y * 1280 + x];
    assert_eq!(at(&frame, top(0)), colour, "the CPU's arc lit to its top");
    assert!(at(&frame, right(0)) != colour && at(&frame, right(0)) != 0, "the track beyond it, darker");
    assert!(at(&frame, right(1)) != colour && at(&frame, right(1)) != 0, "the memory's arc not lit to its end at 75 %");
    assert_eq!(at(&frame, top(1)), colour);
}

#[test]
fn the_information_has_its_place() {
    let c = Config::default();
    // 1280 × 800: a block two cells from the right and the bottom edges.
    let ((x, y, w, h), big, small) = layout(&c, 1280, 800, 1, 100).unwrap();
    assert_eq!((big, small), (6, 2));
    assert_eq!((x + w, y + h), (1280 - 32, 800 - 32));
    assert!(w >= 5 * 8 * 6 && h >= 16 * 6 + 32);
    // Half the pixels each way (a 2560 × 1600 screen): the same block on the screen.
    let ((x2, y2, w2, h2), big2, _) = layout(&c, 1280, 800, 2, 100).unwrap();
    assert_eq!(big2, 3);
    assert!(x2 * 2 >= 1280 && w2 <= w && h2 <= h && y2 > 0);
    for place in [Place::TopLeft, Place::Center] {
        let ((x, y, _, _), _, _) = layout(&Config { place, ..c.clone() }, 1280, 800, 1, 100).unwrap();
        assert!(if place == Place::TopLeft { x == 32 && y == 32 } else { x > 300 && y > 200 });
    }
    // Nothing to show, or no room: no block.
    assert!(layout(&Config { picture: Picture::None, ..c.clone() }, 1280, 800, 1, 100).is_none());
    assert!(layout(&Config { time: false, date: false, cpu: false, memory: false, ..c.clone() }, 1280, 800, 1, 100).is_none());
    assert!(layout(&c, 200, 120, 1, 100).is_none());
    // The drawing stays inside the block and puts the text's colour there.
    let (fw, fh) = (640, 400);
    let mut frame = vec![background::DARK; fw * fh];
    overlay(&mut frame, fw, fh, 1, 100, &c, &Info { seconds: Some(12 * 3600 + 34 * 60 + 56), date: Some((2026, 10, 10)), cpu: &[10, 50, 90], free: Some(336 << 20), total: None, battery: None, net: None, traffic: &[] }, &glyph);
    let ((bx, by, bw, bh), big, small) = layout(&c, fw, fh, 1, 100).unwrap();
    let inside = |i: usize| { let (px, py) = (i % fw, i / fw); px >= bx && px < bx + bw + 4 && py >= by && py < by + bh + 4 };
    assert!(frame.iter().enumerate().all(|(i, &p)| p == background::DARK || inside(i)));
    let (text, graph, _) = ink(c.info);
    assert!(frame.iter().filter(|&&p| p == text).count() > 500);
    assert!(frame.contains(&graph));
    // One column (000-APP-0064): in the bottom right corner too, each line's text starts in the block's first glyph cell;
    // the time has its seconds, eight glyphs; the free memory has its line under the CPU graph.
    let gap = 8;
    let bands = [("time", by, 16 * big, big), ("date", by + 16 * big + gap, 16 * small, small),
                 ("cpu", by + 16 * big + gap + 16 * small + gap, 16 * small, small),
                 ("memory", by + 16 * big + gap + 16 * small + gap + 16 * small + gap / 2 + 48 + gap, 16 * small, small)];
    for (name, top, tall, scale) in bands {
        let frame = &frame;
        let lit: Vec<usize> = (top..top + tall).flat_map(|py| (0..fw).filter(move |&px| frame[py * fw + px] == text)).collect();
        let first = *lit.iter().min().unwrap_or_else(|| panic!("{}: nothing drawn", name));
        assert!(first + big >= bx + small && first < bx + 8 * scale, "{} starts at {}, the block at {}", name, first, bx);
        if name == "time" { assert!(*lit.iter().max().unwrap() >= bx + 7 * 8 * big, "the seconds"); }
    }
    // The large digits' edge is the smaller lines' edge: "2026" and "12" both start in their glyph's second column.
    let edge = |f: &[u32], top: usize, tall: usize| (top..top + tall).flat_map(|py| (0..fw).filter(move |&px| f[py * fw + px] == text)).min().unwrap();
    let mut evening = vec![background::DARK; fw * fh];
    overlay(&mut evening, fw, fh, 1, 100, &c, &Info { seconds: Some(20 * 3600), date: Some((2026, 10, 10)), cpu: &[10], free: None, total: None, battery: None, net: None, traffic: &[] }, &glyph);
    assert_eq!(edge(&evening, by, 16 * big), edge(&evening, by + 16 * big + gap, 16 * small), "20:00:00 over 2026-10-10");
    assert_eq!(background::memory_line(Some(336 << 20)), "MEM 336 MiB FREE");
    assert_eq!(background::memory_line(Some(47 << 30 | 1 << 29)), "MEM 47.5 GiB FREE");
    assert_eq!(background::memory_line(None), "MEM - FREE");
    // Paler than it was (0x7890A8), brighter with `info`, and gone at 0.
    let blue = |p: u32| p & 0xFF;
    assert!(blue(text) < 0xA8 && blue(text) > blue(background::LIGHT) + 0x10, "{:06x}", text);
    assert!(blue(ink(80).0) > blue(text) + 0x40);
    let mut hidden = vec![background::DARK; fw * fh];
    overlay(&mut hidden, fw, fh, 1, 100, &Config { info: 0, ..c.clone() }, &Info { seconds: Some(0), date: None, cpu: &[50], free: None, total: None, battery: None, net: None, traffic: &[] }, &glyph);
    let (none, _, _) = ink(0);
    assert!(hidden.iter().all(|&p| p == background::DARK || p == none));
}

#[test]
fn the_backdrop_keeps_its_frame() {
    let read_nothing = &mut |_: &str| None;
    let (b, problem) = Backdrop::new(Config::default(), (1280, 800), read_nothing);
    assert!(problem.is_none() && b.shown() && b.moving());
    assert_eq!((b.unit, b.width, b.height), (1, 1280, 800));
    let (b, _) = Backdrop::new(Config::default(), (2560, 1600), read_nothing);
    assert_eq!((b.unit, b.width, b.height), (2, 1280, 800));
    // An image that cannot be read: the pattern, and a notice.
    let (b, problem) = Backdrop::new(Config::parse("background = image data/missing.bmp").0, (640, 400), read_nothing);
    assert_eq!(problem.as_deref(), Some("data/missing.bmp: not found, or larger than wm reads (32 MiB); the pattern instead"));
    assert!(b.moving());
    assert_eq!(b.config.picture, Picture::Image("data/missing.bmp".into()), "the choice is kept");
    // An image that can: drawn, and still.
    let file = bmp(2, 1, false, |x, _| if x == 0 { 0x203040 } else { 0x405060 });
    let (mut b, problem) = Backdrop::new(Config::parse("background = image sky.bmp\nshow = none").0, (64, 32), &mut |_| Some(file.clone()));
    assert!(problem.is_none() && !b.moving());
    b.render(&Info::default(), &glyph);
    assert_eq!((b.pixel(0, 0), b.pixel(63, 31)), (0x203040, 0x405060));
    // Another speed or contrast keeps the picture without reading it again; another picture is read.
    let mut reads = 0;
    let mut count = |_: &str| { reads += 1; Some(file.clone()) };
    assert!(b.change(Config { speed: 9, contrast: 70, ..b.config.clone() }, &mut count).is_none());
    b.render(&Info::default(), &glyph);
    assert_eq!(b.pixel(0, 0), 0x203040);
    assert!(b.change(Config { picture: Picture::Abstract, ..b.config.clone() }, &mut count).is_none() && b.moving());
    assert!(b.change(Config { picture: Picture::Image("sky.bmp".into()), ..b.config.clone() }, &mut count).is_none() && !b.moving());
    // The same picture under the pattern (000-APP-0100): kept, not read again, and moving.
    assert!(b.change(Config { picture: Picture::Combined("sky.bmp".into()), ..b.config.clone() }, &mut count).is_none() && b.moving());
    assert!(b.change(Config { picture: Picture::Image("sky.bmp".into()), ..b.config.clone() }, &mut count).is_none() && !b.moving());
    assert_eq!(reads, 1);
    // None draws nothing; samples are kept for a minute.
    let (mut b, _) = Backdrop::new(Config::parse("background = none").0, (64, 32), read_nothing);
    assert!(!b.shown() && b.frame.is_empty());
    for i in 0..100 { b.sample(i as u8 * 2); }
    assert_eq!((b.cpu.len(), b.cpu[0], *b.cpu.last().unwrap()), (60, 80, 100));
}

#[test]
fn the_combined_background_lights_the_image_as_the_pattern_moves() {
    // 000-APP-0100. The gain at the pattern's darkest and lightest levels: 100 - contrast to 100 + contrast percent.
    let (low, high) = (gains(20), gains(100));
    assert_eq!((low[0], low[255], high[0], high[255], gains(0).iter().all(|&g| g == 256)), (205, 307, 0, 512, true));
    assert!(low.windows(2).all(|w| w[0] <= w[1]), "lighter levels, more light");
    // A picture of one colour under the pattern: where the pattern is lighter, the picture is, channel by channel,
    // and no lighter than the gain allows; its colour's shares stay (a red picture stays red).
    let (w, h) = (96, 64);
    let base = vec![0x80_40_20u32; w * h];
    let config = Config { pattern: Pattern::Rings, contrast: 60, complexity: 3, ..Config::default() };
    let (mut lit, mut abstract_) = (vec![0u32; w * h], vec![0u32; w * h]);
    combined(&mut lit, &base, w, h, &config, 1234);
    pattern(&mut abstract_, w, h, &config, 1234);
    let channel = |c: u32, s: u32| c >> s & 0xFF;
    for i in 0..w * h {
        let (r, g, b) = (channel(lit[i], 16), channel(lit[i], 8), channel(lit[i], 0));
        assert!(r >= g && g >= b && r <= 0xCC && r >= 0x33, "{:06x}", lit[i]);
        for j in [(i + 7) % (w * h), (i + w * 5 + 3) % (w * h)] {
            if channel(abstract_[i], 0) < channel(abstract_[j], 0) { assert!(lit[i] >> 16 <= lit[j] >> 16, "{} {}: {:06x} {:06x}", i, j, lit[i], lit[j]); }
        }
    }
    assert!(lit.iter().any(|&p| p >> 16 > 0x90) && lit.iter().any(|&p| p >> 16 < 0x70), "lit and dimmed both");
    // At contrast 0 the picture as it is; the frame moves with the phase.
    combined(&mut lit, &base, w, h, &Config { contrast: 0, ..config.clone() }, 99);
    assert_eq!(lit, base);
    let file = bmp(2, 1, false, |x, _| if x == 0 { 0x606060 } else { 0x203040 });
    let (mut b, problem) = Backdrop::new(Config::parse("background = combined sky.bmp\npattern = blobs\nspeed = 50\ncontrast = 50\nshow = none").0, (64, 32), &mut |_| Some(file.clone()));
    assert!(problem.is_none() && b.moving() && b.shown());
    b.render(&Info::default(), &glyph);
    let before = b.frame.clone();
    b.advance(4000);
    b.render(&Info::default(), &glyph);
    assert_ne!(before, b.frame, "the pattern moved the light");
    // Grey stays grey, the right half's blue stays bluer than red.
    assert!((0..32).all(|y| { let p = b.pixel(5, y); p >> 16 == p >> 8 & 0xFF && p >> 8 & 0xFF == p & 0xFF }));
    assert!((0..32).all(|y| { let p = b.pixel(50, y); p & 0xFF > p >> 16 }));
    // A picture that cannot be read: the pattern, moving, and the choice kept.
    let (b, problem) = Backdrop::new(Config::parse("background = combined data/missing.bmp").0, (64, 32), &mut |_| None);
    assert!(problem.is_some_and(|p| p.ends_with("; the pattern instead")) && b.moving());
    assert_eq!(b.config.picture, Picture::Combined("data/missing.bmp".into()));
}

// Settings (000-APP-0048).
fn draw_wm(wm: &mut Wm) -> Vec<String> {
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    let mut text = |_: u32, _: usize, _: usize| None;
    wm.draw(&mut grid, &DARK, &mut text, None);
    (0..50).map(|y| (0..160).map(|x| grid.get(x, y).ch).collect()).collect()
}

#[test]
fn settings_open_from_the_top_bar_and_change_the_background() {
    let mut wm = Wm::new(160, 50);
    // The top bar's last item, and Alt+S.
    let (at, _, item) = *desk::bar_items(160).last().unwrap();
    assert_eq!(item, desk::Bar::Settings);
    assert_eq!(wm.pointer(at + 2, 0, 1, 0), Action::Redraw);
    wm.pointer(at + 2, 0, 0, 0);
    assert!(wm.status().starts_with("MODE=SETTINGS") && wm.status().ends_with("SETTINGS=Picture"), "{}", wm.status());
    let screen = draw_wm(&mut wm);
    assert!(screen.iter().any(|row| row.contains("Settings")) && screen.iter().any(|row| row.contains("Picture") && row.contains("abstract")), "{:?}", &screen[15..35]);
    assert_eq!(wm.key(key(KEY_ESC)), Action::Redraw);
    assert!(wm.status().starts_with("MODE=NORMAL"));
    assert_eq!(wm.key(alt_char('s')), Action::Redraw);
    assert!(wm.status().starts_with("MODE=SETTINGS"));
    // Into the page: the picture cycles abstract → image → combined (000-APP-0100) → aquarium (000-APP-0171) → none →
    // abstract.
    wm.key(key(KEY_ENTER));
    assert!(wm.status().ends_with("SETTINGS=Picture:Picture"), "{}", wm.status());
    match wm.key(key(KEY_RIGHT)) { Action::Settings(c) => assert_eq!(c.picture, Picture::Image("data/background.bmp".into())), other => panic!("{:?}", other) }
    match wm.key(key(KEY_RIGHT)) { Action::Settings(c) => assert_eq!(c.picture, Picture::Combined("data/background.bmp".into())), other => panic!("{:?}", other) }
    assert!(draw_wm(&mut wm).iter().any(|row| row.contains("combined (the image, lit by the pattern)")));
    assert!(draw_wm(&mut wm).iter().any(|row| row.contains("< 20% >  the image's brightness, up and down")));
    match wm.key(key(KEY_RIGHT)) { Action::Settings(c) => { assert_eq!(c.picture, Picture::Aquarium); wm.background = c }, other => panic!("{:?}", other) }
    wm.key(key(KEY_DOWN));
    assert!(wm.status().ends_with("SETTINGS=Picture:Fish"), "{}", wm.status());
    wm.key(key(KEY_UP));
    match wm.key(key(KEY_RIGHT)) { Action::Settings(c) => { assert_eq!(c.picture, Picture::None); wm.background = c }, other => panic!("{:?}", other) }
    match wm.key(chr(' ')) { Action::Settings(c) => assert_eq!(c.picture, Picture::Abstract), other => panic!("{:?}", other) }
    // The pattern's kind cycles; the contrast and complexity step and stop at their ends.
    wm.key(key(KEY_DOWN));
    wm.key(key(KEY_DOWN));
    assert!(wm.status().ends_with(":Pattern"), "{}", wm.status());
    match wm.key(key(KEY_RIGHT)) { Action::Settings(c) => assert_eq!(c.pattern, Pattern::Rings), other => panic!("{:?}", other) }
    match wm.key(key(KEY_LEFT)) { Action::Settings(c) => assert_eq!(c.pattern, Pattern::Waves), other => panic!("{:?}", other) }
    match wm.key(key(KEY_LEFT)) { Action::Settings(c) => assert_eq!(c.pattern, Pattern::Blobs), other => panic!("{:?}", other) }
    wm.key(key(KEY_DOWN));
    match wm.key(key(KEY_RIGHT)) { Action::Settings(c) => assert_eq!(c.contrast, 25), other => panic!("{:?}", other) }
    wm.key(key(KEY_DOWN));
    match wm.key(key(KEY_RIGHT)) { Action::Settings(c) => assert_eq!(c.complexity, 3), other => panic!("{:?}", other) }
    // The motion's page (100005-APP-0214): the pattern's speed steps and stops at its ends.
    wm.key(key(KEY_TAB));
    for _ in settings::PICTURE..settings::MOTION { wm.key(key(KEY_DOWN)); }
    wm.key(key(KEY_ENTER));
    assert!(wm.status().ends_with("SETTINGS=Motion:Speed"), "{}", wm.status());
    assert_eq!(wm.key(key(KEY_LEFT)), Action::Redraw, "speed 1 is the slowest");
    match wm.key(key(KEY_RIGHT)) { Action::Settings(c) => assert_eq!(c.speed, 2), other => panic!("{:?}", other) }
    for _ in 0..12 { wm.key(key(KEY_RIGHT)); }
    assert_eq!(wm.background.speed, 50);
    match wm.key(key(KEY_ENTER)) { Action::Settings(c) => assert_eq!(c.speed, 1, "on from the fastest: the first"), other => panic!("{:?}", other) }
    // The time's page: the brightness of what is shown over the picture, then the time and the computer's numbers.
    wm.key(key(KEY_TAB));
    wm.key(key(KEY_UP));
    wm.key(key(KEY_ENTER));
    assert!(wm.status().ends_with("SETTINGS=Time and CPU:Brightness"), "{}", wm.status());
    assert!(draw_wm(&mut wm).iter().any(|row| row.contains("[ ]  every card's frames a second, in and out")), "the net row (000-APP-0096)");
    match wm.key(key(KEY_LEFT)) { Action::Settings(c) => assert_eq!(c.info, 25), other => panic!("{:?}", other) }
    assert_eq!((wm.background.pattern, wm.background.contrast, wm.background.complexity), (Pattern::Blobs, 25, 3));
    // The time off, the place moved, an image's file typed.
    wm.key(key(KEY_DOWN));
    assert!(wm.status().ends_with(":Time"), "{}", wm.status());
    match wm.key(chr(' ')) { Action::Settings(c) => assert!(!c.time && c.date && c.cpu && c.memory), other => panic!("{:?}", other) }
    // The seconds and the time's size (000-APP-0068).
    wm.key(key(KEY_DOWN));
    assert!(wm.status().ends_with(":Seconds"), "{}", wm.status());
    match wm.key(chr(' ')) { Action::Settings(c) => assert!(!c.seconds), other => panic!("{:?}", other) }
    match wm.key(chr(' ')) { Action::Settings(c) => assert!(c.seconds), other => panic!("{:?}", other) }
    wm.key(key(KEY_DOWN));
    assert!(wm.status().ends_with(":Time size"), "{}", wm.status());
    match wm.key(key(KEY_RIGHT)) { Action::Settings(c) => assert_eq!(c.time_size, 125), other => panic!("{:?}", other) }
    match wm.key(key(KEY_LEFT)) { Action::Settings(c) => assert_eq!(c.time_size, 100), other => panic!("{:?}", other) }
    for _ in 0..3 { wm.key(key(KEY_DOWN)); }
    // The free memory (000-APP-0064): its own box.
    assert!(wm.status().ends_with(":Free memory"), "{}", wm.status());
    match wm.key(chr(' ')) { Action::Settings(c) => assert!(!c.memory && c.cpu), other => panic!("{:?}", other) }
    match wm.key(chr(' ')) { Action::Settings(c) => assert!(c.memory), other => panic!("{:?}", other) }
    // The battery (211-APP-0070): a box, off until ticked.
    wm.key(key(KEY_DOWN));
    assert!(wm.status().ends_with(":Battery"), "{}", wm.status());
    match wm.key(chr(' ')) { Action::Settings(c) => assert!(c.battery && c.memory), other => panic!("{:?}", other) }
    match wm.key(chr(' ')) { Action::Settings(c) => assert!(!c.battery), other => panic!("{:?}", other) }
    wm.key(key(KEY_DOWN));
    wm.key(key(KEY_DOWN));
    assert!(wm.status().ends_with(":Text size"), "{}", wm.status());
    match wm.key(key(KEY_LEFT)) { Action::Settings(c) => assert_eq!(c.text_size, 50), other => panic!("{:?}", other) }
    assert_eq!(wm.key(key(KEY_LEFT)), Action::Redraw, "50% is the smallest");
    match wm.key(key(KEY_RIGHT)) { Action::Settings(c) => assert_eq!(c.text_size, 100), other => panic!("{:?}", other) }
    wm.key(key(KEY_DOWN));
    match wm.key(key(KEY_LEFT)) { Action::Settings(c) => assert_eq!(c.place, Place::BottomLeft), other => panic!("{:?}", other) }
    wm.key(key(KEY_TAB));
    wm.key(key(KEY_UP));
    wm.key(key(KEY_ENTER));
    wm.key(key(KEY_DOWN));
    assert!(wm.status().ends_with("SETTINGS=Picture:Image file"), "{}", wm.status());
    for ch in "sky.bmp".chars() { assert_eq!(wm.key(chr(ch)), Action::Redraw); }
    match wm.key(key(KEY_ENTER)) { Action::Settings(c) => assert_eq!(c.picture, Picture::Image("sky.bmp".into())), other => panic!("{:?}", other) }
    assert_eq!(wm.background.picture, Picture::Image("sky.bmp".into()));
    assert!((wm.background.time, wm.background.place) == (false, Place::BottomLeft));
    // The network page names what each row opens (550-APP-0033); a click outside closes.
    let mut s = settings::Settings::new(&wm.background, (160, 50));
    let inner = s.area().inner();
    let (px, py, _) = s.layout().page_at(settings::NETWORK);
    assert_eq!(s.click(px + 2, py, &wm.background), settings::Outcome::Stay);
    assert_eq!(s.page, settings::NETWORK);
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    s.draw(&mut grid, &DARK, &wm.background);
    let text: String = (inner.y..inner.bottom()).map(|y| (inner.x..inner.right()).map(|x| grid.get(x, y).ch).collect::<String>()).collect();
    assert!(text.contains("console netpolicy") && text.contains("wifi --demo") && text.contains("a change asks in its window."), "{}", text);
    // A click on a row of the background's pages changes it: the pattern on the picture's, the date on the time's.
    let mut s = settings::Settings::new(&wm.background, (160, 50));
    match s.click(inner.x + 20, inner.y + 1 + 2, &wm.background) { settings::Outcome::Changed(c) => assert_eq!(c.pattern, Pattern::Waves), other => panic!("{:?}", other) }
    let (px, py, _) = s.layout().page_at(settings::TIME);
    s.click(px + 2, py, &wm.background);
    match s.click(inner.x + 20, inner.y + 1 + 4, &wm.background) { settings::Outcome::Changed(c) => assert!(!c.date), other => panic!("{:?}", other) }
    // Every row of each of the background's pages fits the window.
    for page in [settings::PICTURE, settings::TIME, settings::MOTION] {
        let (px, py, _) = s.layout().page_at(page);
        s.click(px + 2, py, &wm.background);
        let mut cells = vec![Cell::BLANK; 160 * 50];
        let mut grid = Grid::new(&mut cells, 160, 50);
        s.draw(&mut grid, &DARK, &wm.background);
        let all = s.rows(&wm.background);
        for (at, &id) in settings::page_rows(&wm.background, page).iter().enumerate() {
            let row: String = (inner.x..inner.right()).map(|x| grid.get(x, inner.y + 1 + at).ch).collect();
            assert!(row.contains(&format!("{:<11} {}", all[id].0, all[id].1)), "{:?}", row);
        }
    }
    assert_eq!(s.click(0, 0, &wm.background), settings::Outcome::Close);
}

// The date and time page (000-APP-0055).
#[test]
fn days_count_from_2000_and_refuse_days_a_month_does_not_have() {
    use settings::days;
    assert_eq!((days(2000, 1, 1), days(2000, 3, 1), days(2026, 10, 10), days(2027, 2, 28), days(2099, 12, 31)), (Some(0), Some(60), Some(9779), Some(9920), Some(36524)));
    assert_eq!((days(2026, 2, 29), days(2024, 2, 29).is_some(), days(2026, 4, 31), days(2026, 13, 1), days(1999, 12, 31), days(2100, 1, 1)), (None, true, None, None, None, None));
}

#[test]
fn the_date_page_sets_the_clock_through_the_shell() {
    let mut wm = Wm::new(160, 50);
    wm.shell = true;
    wm.key(alt_char('s'));
    for _ in 0..settings::DATE { wm.key(key(KEY_DOWN)); }
    assert_eq!(wm.key(key(KEY_ENTER)), Action::Redraw);
    assert!(wm.status().ends_with("SETTINGS=Date and time:Year"), "{}", wm.status());
    let Mode::Settings(s) = &mut wm.mode else { panic!() };
    // The fields follow the clock until one is changed.
    s.set_now(Some((2026, 10, 10)), Some(14 * 3600 + 5 * 60 + 31));
    assert_eq!(s.fields, [2026, 10, 10, 14, 5, 31]);
    let screen = draw_wm(&mut wm);
    assert!(screen.iter().any(|row| row.contains("2026-10-10 14:05:31")) && screen.iter().any(|row| row.contains("Set the clock")), "{:?}", &screen[15..35]);
    // → steps the year; digits replace the month and the day; a day February does not have is refused on the page.
    wm.key(key(KEY_RIGHT));
    wm.key(key(KEY_DOWN));
    for ch in "02".chars() { wm.key(chr(ch)); }
    wm.key(key(KEY_DOWN));
    for ch in "30".chars() { wm.key(chr(ch)); }
    let Mode::Settings(s) = &mut wm.mode else { panic!() };
    s.set_now(Some((2026, 10, 10)), Some(14 * 3600 + 5 * 60 + 32));
    assert_eq!(s.fields, [2027, 2, 30, 14, 5, 31], "changed fields stay");
    assert_eq!(wm.key(key(KEY_ENTER)), Action::Redraw);
    assert!(draw_wm(&mut wm).iter().any(|row| row.contains("2027-02-30 14:05:31 is not a time the clock takes")));
    // Day 28, then the button: the clock is set at once, and Settings stay open to show it (000-APP-0060).
    for ch in "28".chars() { wm.key(chr(ch)); }
    for _ in 0..4 { wm.key(key(KEY_DOWN)); }
    assert!(wm.status().ends_with(":Time zone"), "{}", wm.status());
    wm.key(key(KEY_DOWN));
    assert!(wm.status().ends_with(":Set the clock"), "{}", wm.status());
    assert_eq!(wm.key(key(KEY_ENTER)), Action::SetClock { date: 9920, seconds: 14 * 3600 + 5 * 60 + 31 });
    assert!(wm.status().starts_with("MODE=SETTINGS"), "{}", wm.status());
    assert!(draw_wm(&mut wm).iter().any(|row| row.contains("Setting the clock to 2027-02-28 14:05:31")));
    assert!(draw_wm(&mut wm).iter().any(|row| row.contains("[ Set the clock ]  at once, through the shell")));
    // Without the shell's commands it says so instead.
    let mut alone = Wm::new(160, 50);
    alone.key(alt_char('s'));
    for _ in 0..settings::DATE { alone.key(key(KEY_DOWN)); }
    alone.key(key(KEY_ENTER));
    assert_eq!(alone.key(chr(' ')), Action::Redraw);
    assert!(draw_wm(&mut alone).iter().any(|row| row.contains("wm holds no shell's commands")));
}

// 000-APP-0056: every entry reacts. Enter and a click on each entry of the menu, each item of the top bar, each page
// and row of Settings: a program started, a submenu or dialog opened, a setting changed, or a line saying why not.
#[test]
fn every_entry_of_the_menu_reacts() {
    // The path of highlighted items in the open menu.
    let path = |wm: &Wm| match &wm.mode { Mode::Menu(open) => open.path(&wm.programs), _ => String::new() };
    // Opens the menu and goes to the entry at `at` (an index per level) with the keys.
    fn to(wm: &mut Wm, at: &[usize]) {
        wm.mode = Mode::Normal;
        wm.key(alt_char('p'));
        for (level, &index) in at.iter().enumerate() {
            // → opens a category at its first program; the first level has none highlighted yet.
            if level > 0 { wm.key(key(KEY_RIGHT)); }
            for _ in 0..index + usize::from(level == 0) { wm.key(key(KEY_DOWN)); }
            let Mode::Menu(open) = &wm.mode else { panic!() };
            assert_eq!(open.levels[level], index);
        }
    }
    // Every entry under `items`, by its indices.
    fn entries(items: &[Item], at: Vec<usize>, all: &mut Vec<(Vec<usize>, Item)>) {
        for (i, item) in items.iter().enumerate() {
            let mut here = at.clone();
            here.push(i);
            all.push((here.clone(), item.clone()));
            entries(&item.children, here, all);
        }
    }
    let menus = [menu::with_shell(catalogue(&programs(true))), catalogue(&programs(false)), catalogue(&[]),
                 vec![Item::note("Looking for programs…", "wm is still reading the programs on the boot disk")]];
    let mut count = 0;
    for programs in menus {
        let mut all = Vec::new();
        entries(&programs, Vec::new(), &mut all);
        for (at, item) in all {
            let mut wm = Wm::new(160, 50);
            wm.programs = programs.clone();
            // Enter.
            to(&mut wm, &at);
            let before = path(&wm);
            let action = wm.key(key(KEY_ENTER));
            match (&item.command, item.children.is_empty()) {
                (Some(command), _) => assert_eq!(action, Action::Run(command.clone())),
                (None, false) => assert!(path(&wm).len() > before.len() && path(&wm).starts_with(&before), "{} → {}", before, path(&wm)),
                (None, true) => {
                    assert!(wm.status().starts_with("MODE=NORMAL") && wm.notice.is_some(), "{:?}: {}", item.label, wm.status());
                    assert!(draw_wm(&mut wm)[49].contains(wm.notice.as_deref().unwrap()));
                }
            }
            // A click on it.
            to(&mut wm, &at);
            let Mode::Menu(open) = &wm.mode else { panic!() };
            let r = open.rects(&wm.programs, 160, 50)[at.len() - 1].inner();
            let (x, y) = (r.x + 1, r.y + at[at.len() - 1]);
            wm.notice = None;
            let action = wm.pointer(x, y, 1, 0);
            wm.pointer(x, y, 0, 0);
            match (&item.command, item.children.is_empty()) {
                (Some(command), _) => assert_eq!(action, Action::Run(command.clone())),
                (None, false) => assert!(path(&wm).ends_with(&item.label) && matches!(&wm.mode, Mode::Menu(open) if open.levels.len() == at.len() + 1)),
                (None, true) => assert!(wm.status().starts_with("MODE=NORMAL") && wm.notice.is_some(), "{:?}: {}", item.label, wm.status()),
            }
            count += 1;
        }
    }
    assert!(count >= 15, "{}", count);
}

#[test]
fn every_item_of_the_top_bar_and_every_alt_key_reacts() {
    // What a click did: an action for main, a dialog or mode of wm, the windows changed, or a line on the status line.
    // An item the bar has no room for is reached through `more ▼`'s menu (000-APP-0061).
    let click = |wm: &mut Wm, x: usize, y: usize| { let action = wm.pointer(x, y, 1, 0); wm.pointer(x, y, 0, 0); action };
    for windows in [0, 1, 4] {
        let make = || {
            let mut wm = Wm::new(160, 50);
            if windows == 4 { wm.desk = desk_of_four(); }
            if windows == 1 { wm.desk.add(text(1, "fm")); }
            wm
        };
        let (items, moved) = make().top_bar();
        assert_eq!(moved.is_empty(), windows == 0, "{:?}", moved);
        let reach: Vec<(desk::Bar, Option<usize>)> = items.iter().filter(|i| i.2 != desk::Bar::More).map(|i| (i.2, None)).chain(moved.iter().enumerate().map(|(row, &b)| (b, Some(row)))).collect();
        assert_eq!(reach.len(), 12);
        for (item, row) in reach {
            let mut wm = make();
            let before = wm.desk.status();
            let action = match row {
                None => { let at = items.iter().find(|i| i.2 == item).unwrap().0; click(&mut wm, at + 1, 0) }
                Some(row) => {
                    let more = items.iter().find(|i| i.2 == desk::Bar::More).unwrap().0;
                    click(&mut wm, more + 1, 0);
                    let area = wm.more_area().unwrap();
                    click(&mut wm, area.x + 2, area.y + 1 + row)
                }
            };
            let reacted = action != Action::Redraw || !wm.status().starts_with("MODE=NORMAL") || wm.notice.is_some() || wm.desk.status() != before;
            assert!(reacted, "{:?} with {} windows: {}", item, windows, wm.status());
            if windows == 0 && matches!(item, desk::Bar::Next | desk::Bar::Move | desk::Bar::Close | desk::Bar::Full) {
                assert!(wm.notice.as_deref().is_some_and(|n| n.contains("there is no window")), "{:?}: {:?}", item, wm.notice);
            }
        }
    }
    // The keys that act on the window in front say there is none; Alt+Tab with one window names it.
    let keys = [alt(KEY_TAB, '\t'), alt(KEY_LEFT, '\0'), alt(KEY_ENTER, '\r'), alt_char('f'), alt_char('w'), alt_char('m'), alt_char('1')];
    for k in keys {
        let mut wm = Wm::new(160, 50);
        assert_eq!(wm.key(k), Action::Redraw);
        assert!(wm.notice.as_deref().is_some_and(|n| n.contains("there is no window")), "{:?}: {:?}", k, wm.notice);
        assert!(draw_wm(&mut wm)[49].contains("there is no window"));
    }
    let mut wm = Wm::new(160, 50);
    wm.desk.add(text(1, "fm"));
    wm.key(alt(KEY_TAB, '\t'));
    assert_eq!(wm.notice.as_deref(), Some("Next window: \"fm\" is the only one"));
}

#[test]
fn every_page_and_row_of_settings_reacts() {
    use settings::{Outcome, Settings, CLOCK_ROWS, DATE, PAGES, ROWS};
    let config = background::Config::default();
    let screen = |s: &Settings| {
        let mut cells = vec![Cell::BLANK; 160 * 50];
        let mut grid = Grid::new(&mut cells, 160, 50);
        s.draw(&mut grid, &DARK, &config);
        (0..50).map(|y| (0..160).map(|x| grid.get(x, y).ch).collect::<String>()).collect::<Vec<_>>().join("\n")
    };
    // Each page: Enter on its name goes into it, or a page to read says so (and says so in its first line).
    for page in 0..PAGES.len() {
        let mut s = Settings::new(&config, (160, 50));
        for _ in 0..page { s.key(key(KEY_DOWN), &config); }
        assert_eq!(s.key(key(KEY_ENTER), &config), Outcome::Stay);
        if settings::background_page(page) || page == DATE || page == settings::SCREEN || page == settings::NETWORK || page == settings::KEYBOARD || page == settings::SOUND { assert!(!s.on_pages, "{}", PAGES[page]); continue; }
        assert!(s.on_pages && s.message.as_deref().is_some_and(|m| m.contains("a page to read")), "{}: {:?}", PAGES[page], s.message);
        assert!(s.page_text()[0].starts_with("To read:"), "{:?}", s.page_text());
        assert!(screen(&s).contains(&format!("{}: a page to read", PAGES[page])));
        // A click on its text says so too; another page's name takes the line away.
        let inner = s.area().inner();
        s.message = None;
        assert_eq!(s.click(inner.x + 30, inner.y + 2, &config), Outcome::Stay);
        assert!(s.message.is_some(), "{}", PAGES[page]);
        s.click(inner.x + 2, inner.y, &config);
        assert!(s.message.is_none() && s.page == 0);
        // Every line of the page fits its column.
        for line in s.page_text() { assert!(line.chars().count() <= 63, "{:?}", line); }
    }
    // The keyboard page (000-APP-0048, shell.wit 1.10): the layout and switch the shell answered, each stepped round by
    // ← → Enter or a click and set at once; without the shell's answer, a line says why nothing is set.
    {
        use settings::{KEYBOARD, LAYOUTS, SWITCHES};
        let mut s = Settings::new(&config, (160, 50));
        for _ in 0..KEYBOARD { s.key(key(KEY_DOWN), &config); }
        s.key(key(KEY_ENTER), &config);
        assert!(!s.on_pages && s.page == KEYBOARD);
        assert!(screen(&s).contains("Layout      < ? >"), "not read yet");
        assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::Stay);
        assert_eq!(s.message.as_deref(), Some("Setting the keyboard needs the shell's commands, which wm does not hold"));
        s.shell = true;
        s.key(key(KEY_RIGHT), &config);
        assert_eq!(s.message.as_deref(), Some("The keyboard cannot be read through the shell"));
        s.keymap = Some((0, 0));
        assert!(screen(&s).contains(&format!("Layout      < {} >", LAYOUTS[0])) && screen(&s).contains(&format!("Switch      < {} >", SWITCHES[0])));
        assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::SetKeymap { layout: 1, switch: 0 });
        assert_eq!(s.key(key(KEY_LEFT), &config), Outcome::SetKeymap { layout: 1, switch: 0 }, "round: from US back to Russian");
        s.key(key(KEY_DOWN), &config);
        assert_eq!(s.key(key(KEY_ENTER), &config), Outcome::SetKeymap { layout: 0, switch: 1 });
        assert_eq!(s.key(key(KEY_LEFT), &config), Outcome::SetKeymap { layout: 0, switch: 4 }, "round: before the first, none");
        let inner = s.area().inner();
        assert_eq!(s.click(inner.x + 34, inner.y + 1, &config), Outcome::SetKeymap { layout: 1, switch: 0 }, "a click on the value, off its arrows");
        assert_eq!(s.key_row, 0);
        for line in screen(&s).lines() { assert!(!line.contains("To read:"), "{}", line); }
    }
    // The sound page (000-APP-0076, 000-APP-0077): the levels the shell's `volume` and `mic` print, a slider stepped by
    // 5 % and a box ticked over, each set at once through the shell; without its answer or a boost, a line says why.
    {
        use settings::{sound, Outcome, SOUND};
        assert_eq!(sound("VOLUME 51 % (-46.50 DB OF 64 SETTINGS), NOT MUTED", "MIC 60 % (+13.50 DB OF 16 SETTINGS), BOOST OFF (+20.00 DB)").map(|s| (s.volume, s.muted, s.gain, s.boost)),
                   Some((51, false, 60, Some(false))));
        assert_eq!(sound("VOLUME 0 % (-94.50 DB OF 64 SETTINGS), MUTED", "MIC 0 % (0.00 DB OF 16 SETTINGS), NO BOOST").map(|s| (s.muted, s.boost)), Some((true, None)));
        assert_eq!(sound("VOLUME 51 % (-46.50 DB OF 64 SETTINGS), MUTED; KEPT IN data/sound.conf", "MIC 5 % (0.00 DB OF 16 SETTINGS), BOOST ON (+20.00 DB)").map(|s| (s.muted, s.boost)), Some((true, Some(true))));
        assert_eq!(sound("ERROR: NO AUDIO DEVICE", "ERROR: NO AUDIO DEVICE"), None);
        let mut s = Settings::new(&config, (160, 50));
        for _ in 0..SOUND { s.key(key(KEY_DOWN), &config); }
        s.key(key(KEY_ENTER), &config);
        assert!(!s.on_pages && s.page == SOUND);
        assert!(screen(&s).contains("Volume      ?") && screen(&s).contains("The shell has not answered for the levels yet."), "not read yet");
        assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::Stay);
        assert_eq!(s.message.as_deref(), Some("Setting the levels needs the shell's commands, which wm does not hold"));
        s.shell = true;
        s.key(key(KEY_RIGHT), &config);
        assert_eq!(s.message.as_deref(), Some("The levels cannot be read through the shell"));
        s.sound = sound("VOLUME 98 % (-1.50 DB OF 64 SETTINGS), NOT MUTED", "MIC 3 % (0.00 DB OF 16 SETTINGS), NO BOOST");
        assert!(screen(&s).contains("Volume      <  98 % >") && screen(&s).contains("Boost       none on this device"), "{}", screen(&s));
        assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::Level(String::from("volume 100")), "up by 5 %, at most 100");
        assert_eq!(s.key(key(KEY_LEFT), &config), Outcome::Level(String::from("volume 93")));
        s.key(key(KEY_DOWN), &config);
        assert_eq!(s.key(key(KEY_ENTER), &config), Outcome::Level(String::from("volume mute")));
        s.key(key(KEY_DOWN), &config);
        assert_eq!(s.key(key(KEY_LEFT), &config), Outcome::Level(String::from("mic 0")), "down by 5 %, at least 0");
        s.key(key(KEY_DOWN), &config);
        assert_eq!(s.key(key(KEY_ENTER), &config), Outcome::Stay);
        assert_eq!(s.message.as_deref(), Some("This microphone has no boost"));
        let inner = s.area().inner();
        assert_eq!(s.click(inner.x + 34, inner.y + 3, &config), Outcome::Level(String::from("mic 8")), "a click on a slider, off its arrows, steps it up");
        assert_eq!(s.sound_row, 2);
        for line in screen(&s).lines() { assert!(!line.contains("To read:"), "{}", line); }
        // The microphone's meter (000-APP-0077): its level and that it records only while the page is open.
        assert!(!screen(&s).contains(settings::METER_NOTE), "no meter, no note");
        assert_eq!(settings::meter_line(-41, -52, -60), "Microphone: peak -41 dBFS, RMS -52 dBFS; noise floor -60 dBFS");
        s.meter = Some(settings::meter_line(-41, -52, -60));
        s.message = Some(String::from("VOLUME 46 % (-25.50 DB OF 64 SETTINGS), NOT MUTED; KEPT IN data/sound.conf"));
        let shown = screen(&s);
        assert!(shown.contains("Microphone: peak -41 dBFS, RMS -52 dBFS; noise floor -60 dBFS") && shown.contains(settings::METER_NOTE), "{}", shown);
        assert!(shown.contains("NOT MUTED; KEPT IN ") && shown.contains("│ data/sound.conf "), "the whole message, wrapped, below the meter: {}", shown);
    }
    // The network page (550-APP-0033): each row starts what it opens, by Enter and by a click; ← goes back to the pages.
    for (row, (name, command, what)) in settings::NETWORK_ROWS.iter().enumerate() {
        let mut s = Settings::new(&config, (160, 50));
        for _ in 0..settings::NETWORK { s.key(key(KEY_DOWN), &config); }
        s.key(key(KEY_ENTER), &config);
        assert!(screen(&s).contains("The network: each row opens what shows or sets it."));
        for _ in 0..row { s.key(key(KEY_DOWN), &config); }
        assert!(screen(&s).contains(&format!("{:<11} {:<17} {}", name, command, what)), "the whole row fits");
        assert_eq!(s.key(key(KEY_ENTER), &config), Outcome::Run(command.to_string()), "{}", name);
        let inner = s.area().inner();
        let mut c = Settings::new(&config, (160, 50));
        let (px, py, _) = c.layout().page_at(settings::NETWORK);
        c.click(px + 2, py, &config);
        assert_eq!(c.click(inner.x + 30, inner.y + 1 + row, &config), Outcome::Run(command.to_string()), "{}", name);
        s.key(key(KEY_LEFT), &config);
        assert!(s.on_pages && s.page == settings::NETWORK);
    }
    assert_eq!(settings::NETWORK_ROWS[0].1, "wifi");
    // The country beside Wi-Fi (550-APP-0082): wifi opened at its country list.
    assert_eq!(settings::NETWORK_ROWS[1], ("Country", "wifi --countries", "the radio's country, its channels"));
    // Below the rows, the station's country and why it applies (wifi.wit 1.2): none reads as silence.
    use settings::{country_line, Origin, WifiCountry};
    let country = |applied: &str, refused: &str, origin| WifiCountry { applied: applied.to_string(), refused: refused.to_string(), catalogue: true, origin };
    for (c, line) in [
        (None, "Country: no station to ask (wifi --demo shows the program)"),
        (Some(country("", "", Origin::None)), "Country: none yet, listening for the access points' country"),
        (Some(country("UZ", "", Origin::Detected { announced: 1, heard: 1 })), "Country: UZ, announced by 1 of 1 access points"),
        (Some(country("00", "", Origin::World)), "Country: 00, every country's rules: none chosen or announced"),
        (Some(country("US", "", Origin::Chosen)), "Country: US, chosen"),
        (Some(country("", "XX", Origin::None)), "Country: XX refused by the radio, none applied"),
        (Some(WifiCountry { catalogue: false, ..country("", "", Origin::None) }), "Country: none, as the station has no catalogue"),
    ] {
        assert_eq!(country_line(c.as_ref()), line);
    }
    let mut s = Settings::new(&config, (160, 50));
    for _ in 0..settings::NETWORK { s.key(key(KEY_DOWN), &config); }
    assert_eq!(s.page, settings::NETWORK);
    s.country = Some(country("UZ", "", Origin::Detected { announced: 2, heard: 3 }));
    let shown = screen(&s);
    assert!(shown.contains("Country: UZ, announced by 2 of 3 access points") && shown.contains("a change asks in its window."), "{}", shown);
    // The machine's name (000-APP-0123): the last row, after Policy; typed, Enter sets it through the shell.
    s.key(key(KEY_ENTER), &config);
    for _ in 0..settings::NAME_ROW { s.key(key(KEY_DOWN), &config); }
    assert_eq!(s.net_row, settings::NAME_ROW);
    s.key(key(KEY_DOWN), &config);
    assert_eq!(s.net_row, settings::NAME_ROW, "the last row");
    s.machine = Some(String::from("mindcore"));
    assert!(screen(&s).contains("Name") && screen(&s).contains("now mindcore"), "{}", screen(&s));
    assert_eq!(s.key(key(KEY_ENTER), &config), Outcome::Stay, "nothing typed");
    assert_eq!(s.message.as_deref(), Some("Type the machine's name, then Enter"));
    for ch in "dexp".chars() { s.key(chr(ch), &config); }
    assert_eq!(s.key(key(KEY_ENTER), &config), Outcome::SetHostname(String::from("dexp")));
    s.key(key(KEY_UP), &config);
    assert_eq!(s.net_row, settings::NAME_ROW - 1, "↑ back to the rows");
    // A click on its row chooses it.
    let inner = s.area().inner();
    assert_eq!(s.click(inner.x + 30, inner.y + 1 + settings::NAME_ROW, &config), Outcome::Stay);
    assert_eq!(s.net_row, settings::NAME_ROW);
    // Each row of the background's pages (100005-APP-0214): Enter changes it, or a line says why not.
    for (page, place, row) in [settings::PICTURE, settings::TIME, settings::MOTION].into_iter().flat_map(|p| settings::page_rows(&config, p).into_iter().enumerate().map(move |(i, r)| (p, i, r))) {
        let mut s = Settings::new(&config, (160, 50));
        for _ in 0..page { s.key(key(KEY_DOWN), &config); }
        s.key(key(KEY_ENTER), &config);
        for _ in 0..place { s.key(key(KEY_DOWN), &config); }
        assert_eq!(s.row, row);
        match s.key(key(KEY_ENTER), &config) {
            Outcome::Changed(c) => assert_ne!(c, config, "{}", ROWS[row]),
            // The image file's row with nothing typed opens the picture browser (000-APP-0072).
            Outcome::Stay if row == 1 => assert!(s.browser.is_some() && screen(&s).contains("Choose the picture"), "{}", ROWS[row]),
            Outcome::Stay => assert!(s.message.is_some() && screen(&s).contains(s.message.as_deref().unwrap()), "{}", ROWS[row]),
            other => panic!("{}: {:?}", ROWS[row], other),
        }
    }
    // The image's file not typed yet; a value at its end.
    let mut s = Settings::new(&config, (160, 50));
    s.key(key(KEY_ENTER), &config);
    s.key(key(KEY_DOWN), &config);
    assert_eq!(s.key(key(KEY_ENTER), &config), Outcome::Stay);
    assert!(s.browser.is_some(), "nothing typed: Enter browses for the picture (000-APP-0072)");
    assert_eq!(s.key(key(KEY_ESC), &config), Outcome::Stay);
    assert!(s.browser.is_none() && s.row == 1, "Esc: back to the rows, Settings open");
    s.key(key(KEY_DOWN), &config);
    s.key(key(KEY_DOWN), &config);
    assert!(s.message.is_none(), "moved: the line goes");
    // Speed, on the motion's page.
    let mut s = Settings::new(&config, (160, 50));
    for _ in 0..settings::MOTION { s.key(key(KEY_DOWN), &config); }
    s.key(key(KEY_ENTER), &config);
    assert_eq!(ROWS[s.row], "Speed");
    assert_eq!(s.key(key(KEY_LEFT), &config), Outcome::Stay, "speed 1 is the slowest");
    assert_eq!(s.message.as_deref(), Some("Speed is at its lowest already: 1"));
    assert!(matches!(s.key(key(KEY_RIGHT), &config), Outcome::Changed(_)));
    assert!(s.message.is_none());
    // The Frames row (frame-ms), the motion page's last: auto first, ← stops there, → steps to 100 ms and on to a minute.
    let mut s = Settings::new(&config, (160, 50));
    for _ in 0..settings::MOTION { s.key(key(KEY_DOWN), &config); }
    s.key(key(KEY_ENTER), &config);
    for _ in 0..ROWS.len() { s.key(key(KEY_DOWN), &config); }
    assert_eq!(ROWS[s.row], "Frames");
    assert!(screen(&s).contains("Frames      < auto: every 500 ms >  fewer frames, less tearing"), "{}", screen(&s));
    assert_eq!(s.key(key(KEY_LEFT), &config), Outcome::Stay);
    assert_eq!(s.message.as_deref(), Some("Frames is at its lowest already: auto: every 500 ms"));
    match s.key(key(KEY_RIGHT), &config) { Outcome::Changed(c) => assert_eq!(c.frame_ms, Some(100)), other => panic!("{:?}", other) }
    let mut minute = config.clone();
    minute.frame_ms = Some(60_000);
    assert_eq!(s.key(key(KEY_RIGHT), &minute), Outcome::Stay, "a minute is the most");
    assert_eq!(s.message.as_deref(), Some("Frames is at its highest already: every 60 s"));
    // The zone row (000-APP-0099): ← → set it at once through the shell, 30 minutes a step, around its ends.
    for shell in [false, true] {
        let mut s = Settings::new(&config, (160, 50));
        s.shell = shell;
        s.set_now(Some((2026, 10, 10)), Some(3600));
        for _ in 0..DATE { s.key(key(KEY_DOWN), &config); }
        s.key(key(KEY_ENTER), &config);
        for _ in 0..6 { s.key(key(KEY_DOWN), &config); }
        if !shell {
            assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::Stay);
            assert!(s.message.as_deref().is_some_and(|m| m.contains("cannot set the zone")), "{:?}", s.message);
            continue;
        }
        assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::SetZone { west: false, minutes: 30 });
        assert_eq!(s.key(key(KEY_LEFT), &config), Outcome::SetZone { west: false, minutes: 0 });
        assert_eq!(s.key(key(KEY_LEFT), &config), Outcome::SetZone { west: true, minutes: 30 });
        s.zone = 14 * 60;
        assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::SetZone { west: true, minutes: 12 * 60 }, "past UTC+14:00, UTC-12:00");
        s.zone = 180;
        assert_eq!(s.key(chr('5'), &config), Outcome::Stay, "digits do not type a zone");
        assert_eq!(s.zone, 180);
    }
    assert_eq!((settings::zone_name(0), settings::zone_name(180), settings::zone_name(-330)), ("UTC".into(), "UTC+03:00".into(), "UTC-05:30".into()));
    // Each row of the date page: Enter tries to set the clock, which says what came of it.
    for shell in [false, true] {
        for row in 0..CLOCK_ROWS.len() {
            let mut s = Settings::new(&config, (160, 50));
            s.shell = shell;
            s.set_now(Some((2026, 10, 10)), Some(3600));
            for _ in 0..DATE { s.key(key(KEY_DOWN), &config); }
            s.key(key(KEY_ENTER), &config);
            for _ in 0..row { s.key(key(KEY_DOWN), &config); }
            match s.key(key(KEY_ENTER), &config) {
                Outcome::SetClock { date, seconds } => assert!(shell && (date, seconds) == (9779, 3600)),
                Outcome::Stay => assert!(!shell && s.message.as_deref().is_some_and(|m| m.contains("wm holds no shell's commands"))),
                other => panic!("{:?}", other),
            }
        }
    }
}

// 211-APP-0046: Alt+0, the top bar's item and a double click on the title give a window its content's first size back.
#[test]
fn a_window_back_to_its_contents_size() {
    let mut wm = Wm::new(160, 50);
    wm.desk.add(pixels(1, "camera", 320, 240));
    assert_eq!(rect(&wm.desk, 1), (0, 1, 42, 17), "a pixel window opens at its content's size");
    // Resized by hand, the program draws at the new size: the frame's natural size follows, the first does not.
    wm.desk.place(1, Rect::new(10, 5, 82, 32));
    wm.desk.windows[0].size = (640, 480);
    assert_eq!((wm.desk.get(1).unwrap().natural(), wm.desk.get(1).unwrap().fitted()), ((82, 32), (42, 17)));
    assert_eq!(wm.key(alt_char('0')), Action::Redraw);
    assert_eq!(rect(&wm.desk, 1), (10, 5, 42, 17), "back to 320 x 240, where it stands");
    // Already that size: the status line says so.
    wm.key(alt_char('0'));
    assert_eq!(wm.notice.as_deref(), Some("Fit to content: \"camera\" has its content's first size already"));
    // Maximized, it leaves that (the top bar's item does the same); full screen, it leaves that too.
    wm.desk.maximize(1);
    // With the window's title on the bar, `Alt+0 fit` is in `more ▼`'s menu (Settings stays on the bar).
    let (bar, moved) = wm.top_bar();
    let more = bar.iter().find(|i| i.2 == desk::Bar::More).unwrap().0;
    let row = moved.iter().position(|&b| b == desk::Bar::Fit).unwrap();
    wm.pointer(more + 1, 0, 1, 0);
    wm.pointer(more + 1, 0, 0, 0);
    let area = wm.more_area().unwrap();
    wm.pointer(area.x + 3, area.y + 1 + row, 1, 0);
    wm.pointer(area.x + 3, area.y + 1 + row, 0, 0);
    let w = wm.desk.get(1).unwrap();
    assert!(w.restore.is_none() && (w.rect.w, w.rect.h) == (42, 17), "{:?}", w.rect);
    wm.desk.toggle_full(1);
    wm.key(alt_char('0'));
    let w = wm.desk.get(1).unwrap();
    assert!(!w.full && (w.rect.w, w.rect.h) == (42, 17), "{:?}", w.rect);
    wm.desk.place(1, Rect::new(150, 40, 60, 20));
    wm.desk.windows[0].size = (464, 288);
    // A double click on the title: two presses on the same cell within DOUBLE_MS; slower ones are two clicks.
    let r = wm.desk.get(1).unwrap().rect;
    let click = |wm: &mut Wm, now: usize| { wm.now = now; wm.pointer(r.x + 2, r.y, 1, 0); wm.pointer(r.x + 2, r.y, 0, 0); };
    click(&mut wm, 1000);
    click(&mut wm, 1000 + desk::DOUBLE_MS + 1);
    assert_eq!(rect(&wm.desk, 1), (r.x, r.y, r.w, r.h), "too slow: no double click");
    click(&mut wm, 1000 + desk::DOUBLE_MS + 1 + desk::DOUBLE_MS);
    let fitted = rect(&wm.desk, 1);
    assert_eq!((fitted.2, fitted.3), (42, 17), "{:?}", fitted);
    assert!(fitted.0 + 42 <= 160 && fitted.1 + 17 <= 49, "kept on the screen: {:?}", fitted);
    // A text window: back to the 80 x 25 it opened with.
    wm.desk.add(text(2, "fm"));
    wm.desk.place(2, Rect::new(0, 1, 100, 40));
    wm.key(alt_char('0'));
    assert_eq!((rect(&wm.desk, 2).2, rect(&wm.desk, 2).3), (82, 27));
}

// 000-APP-0061: wm's scale: auto from the screen, the scales offered, the configuration's key, the frames that follow a
// new grid, and Settings' screen page.
#[test]
fn the_scale_follows_the_screen_and_settings() {
    use settings::{Outcome, Settings, SCREEN};
    // Cells and auto: the largest scale leaving 1280 × 720 pixels at 100%.
    assert_eq!(scale::cell(100), (8, 16));
    assert_eq!(scale::cell(150), (12, 24));
    assert_eq!(scale::cell(250), (20, 40));
    for (screen, auto) in [((1024, 768), 100), ((1280, 800), 100), ((1366, 768), 100), ((1920, 1080), 150), ((2560, 1600), 200),
                           ((2880, 1800), 200), ((3840, 2160), 300), ((5120, 2880), 400), ((7680, 4320), 600), ((640, 480), 100)] {
        assert_eq!(scale::auto(screen), auto, "{:?}", screen);
        assert!(scale::fits(auto, screen));
    }
    // What a user may choose leaves 40 × 20 cells, the least Settings reflows into (100005-APP-0204): a MacBook Pro up to
    // 500%, the suites' 1280 × 800 to 250%, the POCO C40's 720 × 1650 to 200% either way up.
    assert_eq!(scale::offered((2880, 1800)).collect::<Vec<_>>(), [100, 150, 200, 250, 300, 400, 500]);
    assert_eq!(scale::offered((1280, 800)).collect::<Vec<_>>(), [100, 150, 200, 250]);
    assert_eq!(scale::offered((3840, 2160)).collect::<Vec<_>>(), [100, 150, 200, 250, 300, 400, 500, 600]);
    assert_eq!(scale::offered((720, 1650)).collect::<Vec<_>>(), [100, 150, 200]);
    assert_eq!(scale::offered((1650, 720)).collect::<Vec<_>>(), [100, 150, 200]);
    assert_eq!(scale::cells(200, (720, 1650)), (45, 51));
    assert_eq!(scale::cells(200, (1650, 720)), (103, 22));
    assert_eq!(scale::left_out_text((720, 1650)), "From 250%: 36 × 41 cells, short of the 40 × 20 Settings needs.");
    assert_eq!(scale::left_out_text((7680, 4320)), "Every scale fits: each leaves 40 × 20 cells or more.");
    assert_eq!(scale::resolve(Some(150), (1280, 800)), 150);
    assert_eq!(scale::resolve(Some(400), (1280, 800)), 100, "too large for the screen: auto");
    assert_eq!(scale::resolve(Some(175), (2880, 1800)), 200, "not a scale offered: auto");
    assert_eq!(scale::resolve(None, (2880, 1800)), 200);
    // data/wm.conf's key: auto by default, a percentage kept, a wrong one named.
    let (c, problems) = background::Config::parse("scale = 250\n");
    assert!(problems.is_empty() && c.scale == Some(250), "{:?}", problems);
    assert_eq!(background::Config::parse(&c.format()).0, c);
    assert!(background::Config::default().format().contains("scale = auto"));
    assert_eq!(background::Config::parse("scale = 150%").0.scale, Some(150));
    let (_, problems) = background::Config::parse("scale = 175");
    assert!(problems.iter().any(|p| p.contains("scale is auto, 100, 150")), "{:?}", problems);
    // A new grid: each frame keeps its place and share of the screen, a maximized one stays maximized.
    let mut desk = Desk::new(160, 50);
    desk.add(text(1, "fm"));
    desk.add(text(2, "top"));
    desk.maximize(2);
    let area = desk.area();
    desk.take_changed();
    let before = desk.get(1).unwrap().rect;
    desk.rescale(80, 25);
    let after = desk.get(1).unwrap().rect;
    assert_eq!((after.x, after.w), (before.x / 2, (before.w / 2).max(desk::MIN.0)), "{:?} -> {:?}", before, after);
    assert_eq!(desk.get(2).unwrap().rect, desk.area(), "maximized");
    assert_ne!(desk.area(), area);
    let changed = desk.take_changed();
    assert!(changed.contains(&1) && changed.contains(&2), "{:?}", changed);
    for w in &desk.windows { let r = w.rect; assert!(r.right() <= 80 && r.bottom() <= desk.area().bottom(), "{:?}", r); }
    // Settings' screen page: ← → step through auto and the scales offered, at once; the page says what each gives.
    let config = background::Config::default();
    let mut s = Settings::new(&config, (240, 75));
    (s.pixels, s.scale) = ((2880, 1800), 200);
    for _ in 0..SCREEN { s.key(key(KEY_DOWN), &config); }
    assert_eq!(s.key(key(KEY_ENTER), &config), Outcome::Stay);
    assert!(!s.on_pages);
    let mut seen = Vec::new();
    let mut now = config.clone();
    for _ in 0..8 {
        match s.key(key(KEY_RIGHT), &now) { Outcome::Changed(c) => { seen.push(c.scale); now = c; } other => panic!("{:?}", other) }
    }
    assert_eq!(seen, [Some(100), Some(150), Some(200), Some(250), Some(300), Some(400), Some(500), None], "on, and back to auto");
    match s.key(key(KEY_LEFT), &now) { Outcome::Changed(c) => assert_eq!(c.scale, Some(500)), other => panic!("{:?}", other) }
    let mut cells = vec![Cell::BLANK; 240 * 75];
    let mut grid = Grid::new(&mut cells, 240, 75);
    s.draw(&mut grid, &DARK, &now);
    let shown: String = (0..75).map(|y| (0..240).map(|x| grid.get(x, y).ch).collect::<String>()).collect::<Vec<_>>().join("\n");
    for text in ["Scale       < auto (200%) >", "The screen: 2880 × 1800 pixels.", "At 200%: cells of 16 × 32 pixels, 180 × 56 of them.",
                 "Here: auto (200%), 100%, 150%, 200%, 250%, 300%, 400%, 500%.", "From 600%: 60 × 18 cells, short of the 40 × 20 Settings needs.",
                 "Windows and the background's lines grow with the scale.",
                 "Pointer     < auto (200%) >", "Colour      < white >", "The pointer: 16 × 24 pixels; auto draws it at the scale."] {
        assert!(shown.contains(text), "{}\n{}", text, shown);
    }
    // A screen with room for 100% alone says so.
    let mut small = Settings::new(&config, (80, 30));
    (small.pixels, small.scale) = ((640, 480), 100);
    for _ in 0..SCREEN { small.key(key(KEY_DOWN), &config); }
    small.key(key(KEY_ENTER), &config);
    match small.key(key(KEY_RIGHT), &config) { Outcome::Changed(c) => assert_eq!(c.scale, Some(100)), other => panic!("{:?}", other) }
    // Wm: the status names the row, and a new scale moves an open Settings window with the grid.
    let mut wm = Wm::new(240, 75);
    (wm.pixels, wm.scale) = ((2880, 1800), 150);
    wm.key(alt_char('s'));
    for _ in 0..SCREEN { wm.key(key(KEY_DOWN)); }
    wm.key(key(KEY_ENTER));
    assert!(wm.status().contains("SETTINGS=Screen:Scale"), "{}", wm.status());
    assert!(matches!(wm.key(key(KEY_RIGHT)), Action::Settings(_)));
    wm.rescale(180, 56, 200);
    assert_eq!((wm.desk.cols, wm.desk.rows, wm.scale), (180, 56, 200));
    let Mode::Settings(open) = &wm.mode else { panic!() };
    assert_eq!(open.area(), Rect::new(0, 0, 180, 56).centered(84, 23));
}

// The pointer (000-APP-0061): its size with the scale or of its own, its colour, kept in data/wm.conf and set from
// Settings' screen page; the arrow drawn at any size keeps its hot spot, edge and fill.
#[test]
fn the_pointer_has_a_size_and_a_colour() {
    use settings::{Outcome, Settings, SCREEN};
    // The size: auto follows the scale, a chosen one does not.
    assert_eq!(pointer::size(pointer::percent(None, 100)), (8, 12));
    assert_eq!(pointer::size(pointer::percent(None, 150)), (12, 18));
    assert_eq!(pointer::size(pointer::percent(Some(400), 150)), (32, 48));
    assert_eq!(pointer::size(800), (64, 96));
    // At 100% the arrow is the 8 × 12 bitmap; larger, each pixel takes the one under it, the tip at the hot spot.
    for row in 0..12 { for col in 0..8 {
        let want = match pointer::ARROW[row][col] { b'X' => Some(0), b'W' => Some(0xFF_FF_FF), _ => None };
        assert_eq!(pointer::pixel((8, 12), 0, col, row), want, "{},{}", col, row);
    } }
    let fill = |size: (usize, usize), colour: usize| (0..size.1).flat_map(|r| (0..size.0).map(move |c| (c, r))).filter(|&(c, r)| pointer::pixel(size, colour, c, r) == Some(pointer::COLOURS[colour].1)).count();
    assert_eq!(fill((8, 12), 0), 27);
    assert_eq!(fill((16, 24), 0), 27 * 4, "twice as large: four times the fill");
    assert_eq!(pointer::pixel((32, 48), 2, 0, 0), Some(0), "yellow's tip is its black edge");
    assert_eq!(pointer::pixel((32, 48), 2, 8, 20), Some(0xFF_E0_00), "and its fill yellow");
    assert_eq!(pointer::pixel((32, 48), 1, 8, 20), Some(0), "black's fill");
    assert_eq!(pointer::pixel((32, 48), 1, 0, 0), Some(0xFF_FF_FF), "with a white edge");
    assert_eq!(pointer::pixel((32, 48), 0, 31, 0), None, "beside the arrow");
    // data/wm.conf's keys.
    let (c, problems) = background::Config::parse("pointer = 300; pointer-colour = cyan\n");
    assert!(problems.is_empty() && c.pointer == Some(300) && pointer::COLOURS[c.pointer_colour].0 == "cyan", "{:?}", problems);
    assert_eq!(background::Config::parse(&c.format()).0, c);
    let text = background::Config::default().format();
    assert!(text.contains("pointer = auto\npointer-colour = white\n"), "{}", text);
    let (_, problems) = background::Config::parse("pointer = 175; pointer-colour = blue");
    assert!(problems.iter().any(|p| p.contains("pointer is auto, 100, 150")) && problems.iter().any(|p| p.contains("pointer-colour is white, black")), "{:?}", problems);
    // `pointer = none` (215-PRT-0018): kept and written back, and nothing to draw.
    let (c, problems) = background::Config::parse("pointer = none\n");
    assert!(problems.is_empty() && c.pointer == Some(pointer::NONE), "{:?}", problems);
    assert!(c.format().contains("pointer = none\n"));
    assert_eq!(background::Config::parse(&c.format()).0, c);
    assert_eq!(pointer::size(pointer::percent(c.pointer, 200)), (0, 0));
    // Settings' screen page: ↓ to the pointer's rows; ← → step them, each going round; a click chooses and steps.
    let config = background::Config::default();
    let mut s = Settings::new(&config, (160, 50));
    (s.pixels, s.scale) = ((1280, 800), 100);
    for _ in 0..SCREEN { s.key(key(KEY_DOWN), &config); }
    s.key(key(KEY_ENTER), &config);
    s.key(key(KEY_DOWN), &config);
    let mut now = config.clone();
    let mut sizes = Vec::new();
    for _ in 0..10 {
        match s.key(key(KEY_RIGHT), &now) { Outcome::Changed(c) => { sizes.push(c.pointer); now = c; } other => panic!("{:?}", other) }
    }
    assert_eq!(sizes, [Some(100), Some(150), Some(200), Some(250), Some(300), Some(400), Some(500), Some(600), Some(800), Some(pointer::NONE)], "none after the largest");
    assert_eq!(s.screen_rows(&now)[1].1, "< none >");
    match s.key(key(KEY_LEFT), &now) { Outcome::Changed(c) => assert_eq!(c.pointer, Some(800)), other => panic!("{:?}", other) }
    s.key(key(KEY_DOWN), &now);
    let mut colours = Vec::new();
    for _ in 0..pointer::COLOURS.len() {
        match s.key(key(KEY_RIGHT), &now) { Outcome::Changed(c) => { colours.push(pointer::COLOURS[c.pointer_colour].0); now = c; } other => panic!("{:?}", other) }
    }
    assert_eq!(colours, ["black", "yellow", "orange", "red", "green", "cyan", "magenta", "white"]);
    assert_eq!(now.scale, None, "the scale stays");
    let inner = s.area().inner();
    match s.click(inner.x + 20, inner.y + 2, &now) { Outcome::Changed(c) => assert_eq!(c.pointer, None, "from none round to auto"), other => panic!("{:?}", other) }
    assert_eq!(s.screen_row, 1);
    // The status names the row.
    let mut wm = Wm::new(160, 50);
    wm.key(alt_char('s'));
    for _ in 0..SCREEN { wm.key(key(KEY_DOWN)); }
    wm.key(key(KEY_ENTER));
    wm.key(key(KEY_DOWN));
    wm.key(key(KEY_DOWN));
    assert!(wm.status().contains("SETTINGS=Screen:Colour"), "{}", wm.status());
}

// The top bar without room for every item (000-APP-0061: a grid of larger cells, the title of the window in front):
// the items with a key leave first, from the right, into `more ▼`'s menu, which does what they do.
#[test]
fn the_top_bar_folds_into_more() {
    use desk::Bar;
    let (items, moved) = desk::bar_layout(160, 0);
    assert!(items.len() == 12 && moved.is_empty() && items[11] == (144, 16, Bar::Settings), "{:?}", items);
    // Settings leaves last and stays at the bar's end, `more ▼` left of it (the maintainer's word, 2026-10-14).
    let (items, moved) = desk::bar_layout(160, 7);
    assert_eq!((&items[items.len() - 2..], moved), (&[(119, 8, Bar::More), (128, 16, Bar::Settings)][..], Vec::from([Bar::Full, Bar::Fit])), "a title of 7 cells");
    let (items, moved) = desk::bar_layout(106, 0);
    assert_eq!(moved, [Bar::Help, Bar::Leave, Bar::List, Bar::Full, Bar::Fit]);
    assert_eq!(items.iter().map(|i| i.2).collect::<Vec<_>>(), [Bar::Programs, Bar::Next, Bar::Programs, Bar::Run, Bar::Move, Bar::Close, Bar::More, Bar::Settings]);
    assert_eq!(items[items.len() - 2..], [(76, 8, Bar::More), (85, 16, Bar::Settings)]);
    let (items, moved) = desk::bar_layout(84, 0);
    assert!(moved.contains(&Bar::Help) && !moved.contains(&Bar::Settings) && items.last().unwrap().0 + items.last().unwrap().1 <= 84, "{:?} {:?}", items, moved);
    let (items, moved) = desk::bar_layout(60, 0);
    assert!(items.last().unwrap().2 == Bar::Settings && items[items.len() - 2].2 == Bar::More && !moved.contains(&Bar::Settings), "{:?}", items);
    // Drawn: the items that fit, `more ▼`, Settings, and the title at the right.
    let draw = |wm: &mut Wm, cols: usize| {
        let mut cells = vec![Cell::BLANK; cols * 33];
        let mut grid = Grid::new(&mut cells, cols, 33);
        wm.draw(&mut grid, &DARK, &mut |_, _, _| None, None);
        (0..33).map(|y| (0..cols).map(|x| grid.get(x, y).ch).collect::<String>()).collect::<Vec<_>>()
    };
    let mut wm = Wm::new(106, 33);
    wm.desk.add(text(1, "clock"));
    let screen = draw(&mut wm, 106);
    assert!(screen[0].starts_with(" wm │ Alt+Tab next │ Alt+P programs │ Alt+R run │ Alt+M move │ more ▼ │ Alt+S settings ") && screen[0].ends_with(" clock "), "{}", screen[0]);
    // A click on `more ▼` opens its menu under it; ↓ and Enter do the item, as its key does.
    let click = |wm: &mut Wm, x: usize, y: usize| { let action = wm.pointer(x, y, 1, 0); wm.pointer(x, y, 0, 0); action };
    click(&mut wm, 65, 0);
    assert!(wm.status().starts_with("MODE=MORE") && wm.status().contains("MORE=Alt+W close"), "{}", wm.status());
    let screen = draw(&mut wm, 106);
    for (row, label) in ["Alt+W close", "Alt+H help", "Alt+Q leave", "Alt+L windows", "Alt+F full", "Alt+0 fit"].iter().enumerate() {
        assert!(screen[2 + row].contains(&format!("│ {}", label)), "{}: {}", label, screen[2 + row]);
    }
    for _ in 0..3 { wm.key(key(KEY_DOWN)); }
    assert!(wm.status().contains("MORE=Alt+L windows"), "{}", wm.status());
    wm.key(key(KEY_ENTER));
    assert!(wm.status().starts_with("MODE=LIST"), "{}", wm.status());
    wm.key(key(KEY_ESC));
    // Settings on the bar: a click opens it.
    click(&mut wm, 78, 0);
    assert!(wm.status().starts_with("MODE=SETTINGS"), "{}", wm.status());
    wm.key(key(KEY_ESC));
    // A click on a menu item does it; Alt+S closes the menu and does its own; Esc and a click elsewhere close it.
    click(&mut wm, 65, 0);
    let area = wm.more_area().unwrap();
    click(&mut wm, area.x + 3, area.y + 4);
    assert!(wm.status().starts_with("MODE=LIST"), "Alt+L windows from the menu: {}", wm.status());
    wm.key(key(KEY_ESC));
    click(&mut wm, 65, 0);
    wm.key(alt_char('s'));
    assert!(wm.status().starts_with("MODE=SETTINGS"), "{}", wm.status());
    wm.key(key(KEY_ESC));
    click(&mut wm, 65, 0);
    wm.key(key(KEY_ESC));
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    click(&mut wm, 65, 0);
    click(&mut wm, 50, 20);
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    // At 160 cells with a title, the items before Settings leave; Settings stays at the bar's end before the title.
    let mut wm = Wm::new(160, 33);
    wm.desk.add(text(1, "fm"));
    let screen = draw(&mut wm, 160);
    assert!(screen[0].contains("│ Alt+L windows │ more ▼ │ Alt+S settings ") && screen[0].ends_with(" fm ") && !screen[0].contains("Alt+0 fit"), "{}", screen[0]);
}

#[test]
fn the_battery_on_the_background_and_in_the_top_bar() {
    use background::{battery_line, hours, Power, NO_MINUTES};
    // 211-APP-0070: `show` names it; off by default and in a file written before it could be chosen.
    assert!(!Config::default().battery);
    let (c, problems) = Config::parse("show = time, battery\n");
    assert!(problems.is_empty() && c.battery && c.time && !c.cpu, "{:?}", problems);
    assert!(c.format().contains("show = time, seconds, memory, battery"), "{}", c.format());
    assert_eq!(Config::parse(&c.format()).0, c);
    assert!(!Config::parse("show = time, date, cpu, memory\n").0.battery);
    // The line: on the battery the time left, on the mains the time to full while charging, or neither.
    let on_battery = Power { on_ac: false, charging: false, percent: 87, to_empty: 161, to_full: NO_MINUTES };
    let charging = Power { on_ac: true, charging: true, percent: 40, to_empty: NO_MINUTES, to_full: 45 };
    let full = Power { on_ac: true, charging: false, percent: 100, to_empty: NO_MINUTES, to_full: NO_MINUTES };
    assert_eq!(battery_line(Some(&on_battery)), "BAT 87% 2:41 LEFT");
    assert_eq!(battery_line(Some(&charging)), "BAT 40% ⚡ 0:45 TO FULL");
    assert_eq!(battery_line(Some(&full)), "BAT 100% ⚡");
    assert_eq!(battery_line(Some(&Power { to_empty: NO_MINUTES, ..on_battery })), "BAT 87%");
    assert_eq!(battery_line(None), "NO BATTERY");
    assert_eq!((hours(Some(161)), hours(Some(5)), hours(None)), ("2:41".into(), "0:05".into(), "-:--".into()));
    assert!(Power { percent: 9, ..on_battery }.low() && !Power { percent: 9, ..charging }.low() && !on_battery.low());
    // On the digital face its line comes under the memory's, a line more; on the analog face a third gauge.
    let digital = Config { battery: true, ..Config::default() };
    let ((_, _, w0, h0), _, small) = layout(&Config::default(), 1280, 800, 1, 100).unwrap();
    let ((_, _, _, h1), _, _) = layout(&digital, 1280, 800, 1, 100).unwrap();
    assert_eq!(h1, h0 + 8 + 16 * small);
    let mut frame = vec![background::DARK; 1280 * 800];
    overlay(&mut frame, 1280, 800, 1, 100, &digital, &Info { battery: Some(on_battery), ..Info::default() }, &glyph);
    let ((bx, by, _, bh), _, _) = layout(&digital, 1280, 800, 1, 100).unwrap();
    let (text, _, _) = ink(digital.info);
    let band = by + bh - 16 * small..by + bh;
    assert!(band.clone().any(|y| (bx..bx + w0).any(|x| frame[y * 1280 + x] == text)), "the battery's line drawn last");
    let analog = Config { face: Face::Analog, time: false, date: false, battery: true, ..Config::default() };
    let ((_, _, w3, _), _, _) = layout(&analog, 1280, 800, 1, 100).unwrap();
    let ((_, _, w2, _), _, _) = layout(&Config { battery: false, ..analog.clone() }, 1280, 800, 1, 100).unwrap();
    assert!(w3 > w2, "three gauges are wider than two");
    // The top bar: no item without a battery; with one, at the right end, and a click shows the minutes.
    let mut wm = Wm::new(160, 50);
    assert!(wm.chip().is_none() && !wm.status().contains("BATTERY"));
    wm.battery = Some(on_battery);
    assert_eq!(wm.chip().as_deref(), Some(" ▮ 87% "));
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    let mut none = |_: u32, _: usize, _: usize| None;
    wm.draw(&mut grid, &DARK, &mut none, None);
    let bar: String = (153..160).map(|x| grid.get(x, 0).ch).collect();
    assert_eq!(bar, " ▮ 87% ");
    assert!(wm.top_bar().0.iter().all(|&(at, width, _)| at + width <= 153), "the items leave it room");
    assert!(wm.status().ends_with("BATTERY=▮ 87%"), "{}", wm.status());
    assert_eq!(wm.pointer(157, 0, 1, 0), Action::Redraw);
    wm.pointer(157, 0, 0, 0);
    assert_eq!(wm.chip().as_deref(), Some(" ▮ 2:41 "), "clicked: the time left");
    wm.battery = Some(charging);
    assert_eq!(wm.chip().as_deref(), Some(" ⚡ 0:45 "), "charging: the time to full");
    wm.battery = Some(full);
    assert_eq!(wm.chip().as_deref(), Some(" ⚡ -:-- "));
    wm.pointer(157, 0, 1, 0);
    assert_eq!(wm.chip().as_deref(), Some(" ⚡ 100% "), "clicked again: the charge");
    // Below 10 % on the battery it is marked.
    wm.battery = Some(Power { percent: 7, ..on_battery });
    wm.draw(&mut grid, &DARK, &mut none, None);
    assert_ne!(grid.get(158, 0).style, grid.get(140, 0).style);
    let low = grid.get(158, 0).style;
    wm.battery = Some(on_battery);
    wm.draw(&mut grid, &DARK, &mut none, None);
    assert_ne!(grid.get(158, 0).style, low, "marked only when low");
}

#[test]
fn the_picture_is_chosen_by_browsing() {
    // 000-APP-0072: Enter on the empty Image file row, or F3 on it, opens a list of directories and pictures.
    use settings::{Outcome, Settings};
    fn files(dir: &str) -> Result<Vec<(String, bool)>, String> {
        let list: &[(&str, bool)] = match dir {
            "" => &[("data", true), ("docs", true), ("kernel.elf", false)],
            "data" => &[("sky.bmp", false), ("notes.txt", false), ("pics", true), ("Moon.PNG", false)],
            "data/pics" => &[("a.jpg", false), ("b.JPEG", false), ("c.gif", false)],
            _ => return Err("NotFound".into()),
        };
        Ok(list.iter().map(|&(n, d)| (String::from(n), d)).collect())
    }
    let config = Config::default();
    let mut s = Settings::new(&config, (160, 50));
    s.lister = files;
    s.on_pages = false;
    s.key(key(KEY_DOWN), &config);
    assert_eq!(s.row, 1, "the Image file row");
    assert_eq!(s.key(key(KEY_ENTER), &config), Outcome::Stay);
    let names = |s: &Settings| s.browser.as_ref().unwrap().entries.iter().map(|e| e.0.clone()).collect::<Vec<_>>();
    assert_eq!((s.browser.as_ref().unwrap().dir.as_str(), names(&s)), ("data", vec!["..".into(), "pics".into(), "Moon.PNG".into(), "sky.bmp".into()]), "data/ first: its directories, then its pictures");
    // Into pics and back: the cursor on the directory left.
    s.key(key(KEY_DOWN), &config);
    s.key(key(KEY_ENTER), &config);
    assert_eq!((s.browser.as_ref().unwrap().dir.as_str(), names(&s)), ("data/pics", vec!["..".into(), "a.jpg".into(), "b.JPEG".into(), "c.gif".into()]));
    s.key(key(KEY_ENTER), &config);
    assert_eq!((s.browser.as_ref().unwrap().dir.as_str(), s.browser.as_ref().unwrap().selected), ("data", 1));
    // Backspace up to the boot disk's root, which lists the RAM disk too; one that cannot be read says so.
    s.key(key(KEY_BACKSPACE), &config);
    assert_eq!(names(&s), vec![String::from("data"), "docs".into(), "ram:".into()]);
    s.key(key(KEY_END), &config);
    s.key(key(KEY_ENTER), &config);
    assert!(s.browser.as_ref().unwrap().problem.is_some() && s.browser.as_ref().unwrap().dir == "ram:");
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    s.draw(&mut grid, &DARK, &config);
    let text: String = (0..50).map(|y| (0..160).map(|x| grid.get(x, y).ch).collect::<String>()).collect();
    assert!(text.contains("Choose the picture (BMP, PNG, GIF, WebP, JPEG): ram:") && text.contains("ram: cannot be read: NotFound"), "{}", text);
    // Back to data/ and a picture taken: it is the background, the row names it, the list closes.
    s.key(key(KEY_BACKSPACE), &config);
    s.key(key(KEY_HOME), &config);
    s.key(key(KEY_ENTER), &config);
    for _ in 0..3 { s.key(key(KEY_DOWN), &config); }
    match s.key(key(KEY_ENTER), &config) { Outcome::Changed(c) => assert_eq!(c.picture, Picture::Image("data/sky.bmp".into())), other => panic!("{:?}", other) }
    assert!(s.browser.is_none() && s.file.as_str() == "data/sky.bmp");
    // F3 opens it again where the file is, on it; Esc goes back to the rows, Settings still open.
    s.key(Key(event(KEY_F1 + 2, 0, 0)), &config); // F3
    assert_eq!((s.browser.as_ref().unwrap().dir.as_str(), s.browser.as_ref().unwrap().selected), ("data", 3));
    assert_eq!(s.key(key(KEY_ESC), &config), Outcome::Stay);
    assert!(s.browser.is_none());
    // A click: on an entry it does what Enter does, outside the window it goes back; on the empty row it browses.
    let inner = s.area().inner();
    s.key(key(KEY_F1 + 2), &config);
    assert_eq!(s.click(inner.x + 20, inner.y + 2, &config), Outcome::Stay);
    assert_eq!(s.browser.as_ref().unwrap().dir, "data/pics", "the second entry, pics, opened");
    assert_eq!(s.click(0, 0, &config), Outcome::Stay);
    assert!(s.browser.is_none());
    // Under the pattern (000-APP-0100), a picture taken stays under it.
    let both = Config { picture: Picture::Combined("data/sky.bmp".into()), ..config.clone() };
    s.key(key(KEY_F1 + 2), &both);
    s.key(key(KEY_DOWN), &both);
    match s.key(key(KEY_ENTER), &both) { Outcome::Changed(c) => assert_eq!(c.picture, Picture::Combined("data/sky.bmp".into())), other => panic!("{:?}", other) }
    s.file = tui::widgets::InputLine::new();
    assert_eq!(s.click(inner.x + 20, inner.y + 2, &config), Outcome::Stay);
    assert_eq!(s.browser.as_ref().unwrap().dir, "data");
    // wm's state line names it while it is open.
    let mut wm = Wm::new(160, 50);
    wm.lister = files;
    wm.open_settings();
    if let Mode::Settings(s) = &mut wm.mode { s.on_pages = false; s.row = 1; }
    wm.key(key(KEY_ENTER));
    assert!(wm.status().contains("BROWSE=data:.."), "{}", wm.status());
}

// The maintainer (2026-10-30): Enter on the file of the picture shown, or a click on it, offers the choice of another in
// its directory, the file chosen there, rather than a line saying so; a file wm could not show offers it too.
#[test]
fn the_picture_already_shown_offers_the_choice_of_another() {
    use settings::{Outcome, Settings};
    fn files(dir: &str) -> Result<Vec<(String, bool)>, String> {
        let list: &[(&str, bool)] = match dir {
            "data" => &[("sky.bmp", false), ("pics", true), ("Moon.PNG", false)],
            _ => return Err("NotFound".into()),
        };
        Ok(list.iter().map(|&(n, d)| (String::from(n), d)).collect())
    }
    let config = Config { picture: Picture::Image("data/sky.bmp".into()), ..Config::default() };
    let screen = |s: &Settings| {
        let mut cells = vec![Cell::BLANK; 160 * 50];
        let mut grid = Grid::new(&mut cells, 160, 50);
        s.draw(&mut grid, &DARK, &config);
        (0..50).map(|y| (0..160).map(|x| grid.get(x, y).ch).collect::<String>()).collect::<Vec<_>>().join("\n")
    };
    let mut s = Settings::new(&config, (160, 50));
    s.lister = files;
    s.on_pages = false;
    s.key(key(KEY_DOWN), &config);
    assert_eq!((s.row, s.file.as_str()), (1, "data/sky.bmp"), "the row names the picture's file");
    assert_eq!(s.key(key(KEY_ENTER), &config), Outcome::Stay);
    let b = s.browser.as_ref().expect("Enter on the picture's own file browses");
    assert_eq!((b.dir.as_str(), b.entries[b.selected].0.as_str()), ("data", "sky.bmp"), "in its directory, on it");
    assert_eq!(b.why.as_deref(), Some("data/sky.bmp is the picture already: choose another, or Esc"));
    assert!(screen(&s).contains("data/sky.bmp is the picture already: choose another, or Esc"), "{}", screen(&s));
    // Another taken from there.
    s.key(key(KEY_UP), &config);
    match s.key(key(KEY_ENTER), &config) { Outcome::Changed(c) => assert_eq!(c.picture, Picture::Image("data/Moon.PNG".into())), other => panic!("{:?}", other) }
    assert!(s.browser.is_none());
    // A click on the row of the picture's own file does the same; a new name typed there waits for Enter.
    let inner = s.area().inner();
    let moon = Config { picture: Picture::Image("data/Moon.PNG".into()), ..config.clone() };
    assert_eq!(s.click(inner.x + 20, inner.y + 2, &moon), Outcome::Stay);
    assert!(s.browser.as_ref().is_some_and(|b| b.why.is_some()), "a click on the picture's own file browses");
    s.key(key(KEY_ESC), &moon);
    s.key(key(KEY_BACKSPACE), &moon);
    assert_eq!(s.click(inner.x + 20, inner.y + 2, &moon), Outcome::Stay);
    assert!(s.browser.is_none(), "a name being typed is not taken by a click");
    // A file wm could not show: from the Picture row the notice alone, so the arrows go on stepping the kind; from the
    // file's row the choice, saying why.
    s.row = 0;
    s.not_shown(String::from("data/Moon.PNG: not a picture wm reads; the pattern instead"));
    assert!(s.browser.is_none(), "stepping the kind is not taken over by the browser");
    s.row = 1;
    s.not_shown(String::from("data/Moon.PNG: not a picture wm reads; the pattern instead"));
    let b = s.browser.as_ref().unwrap();
    assert_eq!((b.dir.as_str(), b.why.as_deref()), ("data", Some("data/Moon.PNG: not a picture wm reads; the pattern instead")));
}

// 000-APP-0086: the safe start's notice offers the shell's window; a click on the status line runs it while it shows,
// and not once another notice took its place.
#[test]
fn a_click_on_the_safe_starts_notice_opens_the_shells_window() {
    let mut wm = Wm::new(160, 50);
    let text = String::from("SAFE START: THE LAST RUN DID NOT END AS ASKED (a click here opens the shell's window)");
    wm.offer = Some((text.clone(), String::from(menu::SHELL)));
    wm.notice = Some(text.clone());
    assert_eq!(wm.pointer(5, 48, 1, 0), Action::Redraw); // not the status line
    wm.pointer(5, 48, 0, 0);
    assert_eq!(wm.pointer(5, 49, 1, 0), Action::Run(String::from(menu::SHELL)));
    wm.pointer(5, 49, 0, 0);
    assert_eq!((wm.notice.as_ref(), wm.offer.as_ref()), (None, None));
    wm.offer = Some((text, String::from(menu::SHELL)));
    wm.notice = Some(String::from("Started fm (PID 40) with files"));
    assert_ne!(wm.pointer(5, 49, 1, 0), Action::Run(String::from(menu::SHELL)));
}

// 000-APP-0091: the background painted by runs of one colour gives the pixels the pixel painter gives, for every block
// size, a frame narrower than the screen (DARK beyond it), rectangles that start and end inside blocks, and nothing
// painted twice.
#[test]
fn the_background_by_runs_is_the_background_by_pixels() {
    for unit in 1..=5 {
        let (mut b, _) = Backdrop::new(Config::default(), (64, 32), &mut |_: &str| None);
        (b.unit, b.width, b.height) = (unit, 11, 7);
        // Runs of one colour as well as changes at every block.
        b.frame = (0..11 * 7).map(|i| if i % 11 < 4 { 0x112233 } else { (i as u32).wrapping_mul(2654435761) & 0xFFFFFF }).collect();
        for &(x, y, w, h) in &[(0, 0, 70, 40), (3, 2, 9, 5), (1, 1, 1, 1), (13, 6, 30, 31), (unit * 11 - 2, 0, 7, 3)] {
            let mut painted = vec![None; (x + w) * (y + h)];
            b.blocks(x, y, w, h, &mut |px, py, pw, ph, colour| {
                for yy in py..py + ph { for xx in px..px + pw {
                    assert!(painted[yy * (x + w) + xx].replace(colour).is_none(), "painted twice: {} {}", xx, yy);
                } }
            });
            for yy in y..y + h { for xx in x..x + w {
                assert_eq!(painted[yy * (x + w) + xx], Some(b.pixel(xx, yy)), "unit {} rect {:?} at {} {}", unit, (x, y, w, h), xx, yy);
            } }
        }
    }
}

// 000-APP-0049: the traffic's line from two samples of a card's counters (frames sent, received, ms).
#[test]
fn the_traffic_is_the_frames_a_second_between_two_samples() {
    assert_eq!(background::net_line((100, 200, 1_000), (112, 260, 3_000)), "NET IN 30/S OUT 6/S");
    assert_eq!(background::net_line((0, 0, 0), (0, 25_000, 1_000)), "NET IN 25K/S OUT 0/S");
    // A restarted driver counts from 0 again: no negative rate; the same instant counts as a millisecond.
    assert_eq!(background::net_line((500, 500, 10), (3, 4, 10)), "NET IN 0/S OUT 0/S");
    assert!(background::net_line((0, 0, 0), (9_999_000, 9_999_000, 1_000)).len() <= 26);
    // The nearest whole rate: a ping a second over samples a little more than a second apart; fewer than one frame in
    // two seconds is `<1`, not still.
    assert_eq!(background::net_line((10, 10, 0), (11, 11, 1_100)), "NET IN 1/S OUT 1/S");
    assert_eq!(background::net_line((10, 10, 0), (15, 15, 6_000)), "NET IN 1/S OUT 1/S");
    assert_eq!(background::net_line((10, 10, 0), (11, 10, 3_000)), "NET IN 0/S OUT <1/S");
    assert_eq!(background::net_line((10, 10, 0), (10, 10, 3_000)), "NET IN 0/S OUT 0/S");
}

// 000-APP-0049: the graph over the last minute: the rates from two samples, its scale, the frames received up from
// its middle line and the frames sent down from it.
#[test]
fn the_net_graph_shows_the_last_minute_both_ways() {
    // Thousandths of frames a second: 60 received and 12 sent over two seconds; a restarted driver gives no rate.
    assert_eq!(background::net_rates((100, 200, 1_000), (112, 260, 3_000)), (30_000, 6_000));
    assert_eq!(background::net_rates((500, 500, 10), (3, 4, 10)), (0, 0));
    assert_eq!(background::net_rates((10, 10, 0), (11, 10, 3_000)), (0, 333));
    // The scale: the largest rate either way, rounded up to 1, 2 or 5 times a power of ten, 1 at least.
    let scale = |most: u64| background::net_scale(&[(most, 0), (0, most / 2)]);
    assert_eq!(background::net_scale(&[]), 1);
    for (most, top) in [(0, 1), (333, 1), (1_001, 2), (3_000, 5), (10_000, 10), (11_000, 20), (60_000, 100), (100_000, 100), (250_000_000, 500_000)] {
        assert_eq!(scale(most), top, "{} thousandths", most);
    }
    assert_eq!(background::net_scale(&[(0, 7_000)]), 10, "the frames sent count too");
    assert_eq!(background::net_scale_line(5), "↑IN ↓OUT 0–5/S, 1 MIN");
    assert_eq!(background::net_scale_line(50_000), "↑IN ↓OUT 0–50K/S, 1 MIN");
    // The drawing: a full bar received at the oldest sample, half of one at the next, a full bar sent at the newest.
    let c = Config { time: false, seconds: false, date: false, cpu: false, memory: false, battery: false, net: true, ..Config::default() };
    let mut traffic = vec![(0, 0); 60];
    (traffic[0], traffic[1], traffic[59]) = ((10_000, 0), (5_000, 0), (0, 10_000));
    let (fw, fh) = (640, 400);
    let mut frame = vec![background::DARK; fw * fh];
    overlay(&mut frame, fw, fh, 1, 100, &c, &Info { net: Some("NET IN 0/S OUT 10/S"), traffic: &traffic, ..Info::default() }, &glyph);
    let ((bx, by, bw, bh), _, small) = layout(&c, fw, fh, 1, 100).unwrap();
    let inside = |i: usize| { let (px, py) = (i % fw, i / fw); px >= bx && px < bx + bw + 4 && py >= by && py < by + bh + 4 };
    assert!(frame.iter().enumerate().all(|(i, &p)| p == background::DARK || inside(i)), "drawn inside its block");
    let (text, graph, _) = ink(c.info);
    let (top, half, bar) = (by + 16 * small + 4, 24, 24 * 8 * small / 60);
    let middle = top + half;
    let at = |x: usize, y: usize| frame[y * fw + bx + x];
    assert!((0..24 * 8 * small).all(|x| at(x, middle) == text), "the middle line");
    let first = 24 * 8 * small - 60 * bar;
    assert!((top..middle).all(|y| at(first, y) == graph) && at(first, middle + 1) != graph, "the oldest: received, full");
    assert!((middle - 12..middle).all(|y| at(first + bar, y) == graph) && at(first + bar, middle - 13) != graph, "half of it");
    let last = 24 * 8 * small - bar;
    assert!((middle + 1..middle + 1 + half).all(|y| at(last, y) == graph) && at(last, middle - 1) != graph, "the newest: sent, full");
    assert!((first + 2 * bar..last).all(|x| at(x, middle - 1) != graph && at(x, middle + 1) != graph), "no traffic between");
    // The scale's line under the graph, in the text's colour.
    assert!((middle + half + 2..by + bh).any(|y| (0..bw).any(|x| at(x, y) == text)), "the scale's line");
    // No samples yet: the middle line alone, at the scale 1.
    let mut empty = vec![background::DARK; fw * fh];
    overlay(&mut empty, fw, fh, 1, 100, &c, &Info { net: Some("NET IN - OUT -"), ..Info::default() }, &glyph);
    assert!(!empty.contains(&graph) && empty[middle * fw + bx] == text);
    // The backdrop keeps a minute of them.
    let (mut b, _) = Backdrop::new(c.clone(), (fw, fh), &mut |_| None);
    for i in 0..70 { b.traffic_sample((i, 0)); }
    assert_eq!((b.traffic.len(), b.traffic[0]), (60, (10, 0)));
}

// 000-APP-0049: the line's moves in the log, between still and traffic, so a suite sees `ping` move it.
#[test]
fn the_line_s_moves_are_logged_between_still_and_traffic() {
    let mut moves = background::NetMoves::default();
    let still = "NET IN 0/S OUT 0/S";
    assert_eq!(moves.next(still), None, "the first rate is logged as such");
    assert_eq!(moves.next(still), None);
    assert_eq!(moves.next("NET IN 1/S OUT 1/S"), Some("MOVED"));
    assert_eq!(moves.next("NET IN 2/S OUT 1/S"), None, "traffic that changes its rate stays moved");
    assert_eq!(moves.next(still), Some("STILL"));
    // A first rate with traffic: the move is to still.
    let mut busy = background::NetMoves::default();
    assert_eq!((busy.next("NET IN 5/S OUT 0/S"), busy.next(still)), (None, Some("STILL")));
    // At most MOST moves, so a busy network does not fill the log.
    let mut many = background::NetMoves::default();
    let logged = (0..100).filter_map(|i| many.next(if i % 2 == 0 { still } else { "NET IN 1/S OUT 0/S" })).count();
    assert_eq!(logged, background::NetMoves::MOST);
}

#[test]
fn the_hubs_mark_left_of_the_battery() {
    use background::Power;
    // 100003-APP-0153: none while nothing waits; with requests waiting, a mark left of the battery, and the title left of it.
    let mut wm = Wm::new(160, 50);
    wm.desk.add(text(1, "fm"));
    assert!(wm.hub_chip().is_none() && !wm.status().contains("HUB="));
    wm.battery = Some(Power { on_ac: false, charging: false, percent: 87, to_empty: 161, to_full: background::NO_MINUTES });
    wm.hub = vec![1, 4];
    assert_eq!(wm.hub_chip().as_deref(), Some(" HUB 2 "));
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    let mut none = |_: u32, _: usize, _: usize| None;
    wm.draw(&mut grid, &DARK, &mut none, None);
    let right: String = (142..160).map(|x| grid.get(x, 0).ch).collect();
    assert_eq!(right, " fm  HUB 2  ▮ 87% ", "the title, the mark, the battery");
    assert!(wm.top_bar().0.iter().all(|&(at, width, _)| at + width <= 142), "the items leave them room");
    assert!(wm.status().ends_with("BATTERY=▮ 87% HUB=2"), "{}", wm.status());
    // A click on it asks for MIND Hub's window, which the shell starts in its window (100003-APP-0163); on the battery
    // it still shows the minutes.
    assert_eq!(wm.pointer(148, 0, 1, 0), Action::HubWindow);
    wm.pointer(148, 0, 0, 0);
    assert_eq!(waiting::said(&wm.hub), "MIND Hub: 2 requests wait for you (#1 #4): improve window in the shell's window");
    assert_eq!(wm.chip().as_deref(), Some(" ▮ 87% "), "the battery's item unchanged");
    wm.pointer(157, 0, 1, 0);
    assert_eq!(wm.chip().as_deref(), Some(" ▮ 2:41 "));
    // Without a battery it is at the right end.
    wm.battery = None;
    wm.hub = vec![3];
    wm.draw(&mut grid, &DARK, &mut none, None);
    let right: String = (153..160).map(|x| grid.get(x, 0).ch).collect();
    assert_eq!(right, " HUB 1 ");
    wm.hub.clear();
    assert!(wm.hub_chip().is_none());
}

#[test]
fn the_run_windows_history() {
    use desk::{runs_read, runs_text, RUNS};
    // 000-APP-0154: what was entered comes back with ↑, newest first, and ↓ returns to the line being typed.
    let mut wm = Wm::new(160, 50);
    let run = |wm: &mut Wm, line: &str| {
        wm.key(alt_char('r'));
        for ch in line.chars() { wm.key(chr(ch)); }
        wm.key(key(KEY_ENTER))
    };
    assert_eq!(run(&mut wm, "camera -c 0"), Action::Run("camera -c 0".into()));
    assert!(wm.runs_changed, "a new line is to be kept");
    wm.runs_changed = false;
    assert_eq!(run(&mut wm, "camera -c 1"), Action::Run("camera -c 1".into()));
    wm.runs_changed = false;
    assert_eq!(run(&mut wm, "camera -c 1"), Action::Run("camera -c 1".into()));
    assert!(!wm.runs_changed && wm.runs.len() == 2, "a repeat of the newest is not kept twice");
    let line = |wm: &Wm| match &wm.mode { Mode::Run(l) => String::from(l.as_str()), _ => String::from("(closed)") };
    wm.key(alt_char('r'));
    for ch in "fm".chars() { wm.key(chr(ch)); }
    wm.key(key(KEY_UP));
    assert_eq!(line(&wm), "camera -c 1");
    wm.key(key(KEY_UP));
    assert_eq!(line(&wm), "camera -c 0");
    wm.key(key(KEY_UP));
    assert_eq!(line(&wm), "camera -c 0", "the oldest stays");
    wm.key(key(KEY_DOWN));
    wm.key(key(KEY_DOWN));
    assert_eq!(line(&wm), "fm", "the line being typed comes back");
    // An earlier line edited before it runs.
    wm.key(key(KEY_UP));
    wm.key(key(KEY_BACKSPACE));
    assert_eq!(wm.key(chr('5')), Action::Redraw);
    assert_eq!(wm.key(key(KEY_ENTER)), Action::Run("camera -c 5".into()));
    // Esc leaves it; the next window starts from the newest again.
    wm.key(alt_char('r'));
    wm.key(key(KEY_UP));
    wm.key(key(KEY_UP));
    wm.key(key(KEY_ESC));
    assert!(matches!(wm.mode, Mode::Normal));
    wm.key(alt_char('r'));
    wm.key(key(KEY_UP));
    assert_eq!(line(&wm), "camera -c 5");
    wm.key(key(KEY_ESC));
    // Kept as a file and read back, the oldest first; a comment, a blank line and a control character left out.
    let text = runs_text(&wm.runs);
    assert!(text.starts_with('#') && text.ends_with("camera -c 0\ncamera -c 1\ncamera -c 5\n"), "{text}");
    let mut back = Wm::new(160, 50);
    runs_read(&format!("{text}\n  \nbad\u{7}line\n"), &mut back.runs);
    assert_eq!((back.runs.len(), back.runs.get(0), back.runs.get(2)), (3, Some("camera -c 5"), Some("camera -c 0")));
    // At most RUNS, the newest kept.
    let many: String = (0..40).map(|n| format!("prog {n}\n")).collect();
    runs_read(&many, &mut back.runs);
    assert_eq!((back.runs.len(), back.runs.get(0), back.runs.get(RUNS - 1)), (RUNS, Some("prog 39"), Some("prog 24")));
    // The dialog says so once there is a history.
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    let mut none = |_: u32, _: usize, _: usize| None;
    back.key(alt_char('r'));
    back.draw(&mut grid, &DARK, &mut none, None);
    let shown: String = (0..50).map(|y| (0..160).map(|x| grid.get(x, y).ch).collect::<String>() + "\n").collect();
    assert!(shown.contains("(↑ ↓: earlier ones)"), "{shown}");
}

#[test]
fn the_desk_over_two_screens() {
    use screens::{layout, Beside, Side};
    use tui::Rect;
    // 177-APP-0094: a 2560x1440 first screen and a 1920x1080 second, in 8x16 cells: 320x90 and 240x67.
    let one = layout((320, 90), &[]);
    assert_eq!((one.cols, one.rows, one.screens.len()), (320, 90, 1));
    let right = layout((320, 90), &[Beside { size: (240, 67), side: Side::Right, of: 0 }]);
    assert_eq!((right.cols, right.rows), (560, 90));
    assert_eq!(right.screens, vec![Rect::new(0, 0, 320, 90), Rect::new(320, 0, 240, 67)], "aligned at the first's top");
    let left = layout((320, 90), &[Beside { size: (240, 67), side: Side::Left, of: 0 }]);
    assert_eq!(left.screens, vec![Rect::new(240, 0, 320, 90), Rect::new(0, 0, 240, 67)]);
    let below = layout((320, 90), &[Beside { size: (240, 67), side: Side::Below, of: 0 }]);
    assert_eq!((below.cols, below.rows, below.screens[1]), (320, 157, Rect::new(0, 90, 240, 67)), "aligned at the first's left");
    let above = layout((320, 90), &[Beside { size: (240, 67), side: Side::Above, of: 0 }]);
    assert_eq!((above.screens[0], above.screens[1]), (Rect::new(0, 67, 320, 90), Rect::new(0, 0, 240, 67)));
    // Which screen a cell is on; the corner neither covers goes to the nearest.
    assert_eq!((right.screen_of(10, 10), right.screen_of(400, 10), right.screen_of(319, 89)), (0, 1, 0));
    assert_eq!(right.screen_of(400, 80), 1, "below the second screen's bottom: still the second, the nearest");
    // The screen beside another.
    assert_eq!((right.beside(0, Side::Right), right.beside(0, Side::Left), right.beside(1, Side::Left)), (Some(1), None, Some(0)));
    assert_eq!((below.beside(0, Side::Below), above.beside(0, Side::Above), above.beside(1, Side::Below)), (Some(1), Some(1), Some(0)));
    // A window moved to the other screen: the same place there in proportion, its size kept where it fits.
    assert_eq!(right.moved(Rect::new(160, 45, 80, 25), 1), Rect::new(440, 33, 80, 25), "the middle of one is the middle of the other");
    assert_eq!(right.moved(Rect::new(0, 0, 300, 80), 1), Rect::new(320, 0, 240, 67), "a window larger than the second screen fits it");
    assert_eq!(right.moved(Rect::new(400, 10, 80, 25), 0), Rect::new(106, 13, 80, 25));
    assert_eq!((Side::from_name("above"), Side::Below.name(), Side::from_name("up")), (Some(Side::Above), "below", None));
}

#[test]
fn the_windows_on_two_screens() {
    use screens::{layout, Beside, Side};
    // 177-APP-0094: wm's desk over a 2560x1440 first screen and a 1920x1080 second on its right, 320x90 and 240x67 cells.
    let mut desk = Desk::new(320, 90);
    desk.add(text(1, "one"));
    desk.arrange(layout((320, 90), &[Beside { size: (240, 67), side: Side::Right, of: 0 }]));
    assert_eq!((desk.cols, desk.rows, desk.area(), desk.screen_area(1)), (560, 90, Rect::new(0, 1, 320, 88), Rect::new(320, 0, 240, 67)), "the bars are the first screen's");
    assert_eq!(rect(&desk, 1), (0, 1, 160, 44), "a window keeps its screen and its place when a second comes");
    assert!(desk.status().ends_with(" SCREENS=2"));
    // Maximized, halves and quarters within the window's own screen.
    desk.add(text(2, "two"));
    desk.place(2, Rect::new(400, 10, 80, 25));
    assert_eq!(desk.area_of(2), Rect::new(320, 0, 240, 67));
    desk.maximize(2);
    assert_eq!(rect(&desk, 2), (320, 0, 240, 67));
    assert!(desk.listing().iter().any(|(id, state)| *id == 2 && state.contains("maximized")));
    desk.maximize(2);
    assert_eq!(rect(&desk, 2), (400, 10, 80, 25), "back where it was");
    desk.half(2, 1);
    assert_eq!(rect(&desk, 2), (440, 0, 120, 67));
    desk.quarter(2, 3);
    assert_eq!(rect(&desk, 2), (320, 33, 120, 34));
    // A window across the edge stays across it; one over the top bar or the corner neither screen covers goes inside.
    desk.place(2, Rect::new(300, 10, 60, 20));
    assert_eq!(rect(&desk, 2), (300, 10, 60, 20), "across the two screens");
    desk.place(2, Rect::new(100, 0, 40, 10));
    assert_eq!(rect(&desk, 2), (100, 1, 40, 10), "below the top bar");
    desk.place(2, Rect::new(300, 70, 60, 10));
    assert_eq!(rect(&desk, 2), (320, 57, 60, 10), "out of the corner under the second screen, onto it");
    desk.place(2, Rect::new(540, 10, 60, 20));
    assert_eq!(rect(&desk, 2), (500, 10, 60, 20), "inside the second screen's right edge");
    // Moved by keys across the edge.
    desk.place(2, Rect::new(290, 10, 40, 10));
    desk.move_by(2, 20, 0);
    assert_eq!(rect(&desk, 2), (310, 10, 40, 10));
    desk.move_by(2, 30, 0);
    assert_eq!(rect(&desk, 2), (340, 10, 40, 10));
    desk.resize_by(2, 400, 400);
    assert_eq!(rect(&desk, 2), (340, 10, 220, 57), "as large as its screen holds");
    // An edge with a screen beyond is crossed, not stuck to; the outer one snaps.
    desk.place(2, Rect::new(280, 10, 40, 10));
    desk.snap(2);
    assert_eq!(rect(&desk, 2), (280, 10, 40, 10));
    desk.place(2, Rect::new(520, 10, 40, 10));
    desk.snap(2);
    assert_eq!(rect(&desk, 2), (440, 0, 120, 67), "the second screen's right half");
    // To the other screen: the same share of it, and [⇕]'s frame with it.
    assert!(desk.to_screen(2, Side::Left));
    assert_eq!(rect(&desk, 2), (160, 1, 160, 88), "the first screen's right half");
    desk.restore(2);
    assert_eq!(rect(&desk, 2), (266, 14, 40, 10), "its frame before the snap, carried: 200 of 240 columns in is 266 of 320");
    assert!(!desk.to_screen(2, Side::Left), "nothing on the left of the first");
    assert!(desk.to_screen(2, Side::Right));
    assert_eq!(rect(&desk, 2), (519, 9, 40, 10), "at the same place in proportion");
    desk.place(1, Rect::new(0, 1, 300, 80));
    assert!(desk.to_screen(1, Side::Right));
    assert_eq!(rect(&desk, 1), (320, 0, 240, 67), "a window larger than the second screen fits it");
    // Full screen on its own screen: the other keeps the desk, and the mouse reaches it.
    desk.place(1, Rect::new(10, 10, 60, 20));
    desk.raise(2);
    desk.toggle_full(2);
    assert_eq!(desk.content(2), Rect::new(320, 0, 240, 67));
    assert_eq!((desk.hit(400, 30), desk.hit(20, 20)), (Hit::Content(2), Hit::Content(1)));
    assert!(!desk.covered(0), "a window on the other screen is not under it");
    let mut cells = vec![Cell::BLANK; 560 * 90];
    let mut grid = Grid::new(&mut cells, 560, 90);
    desk.draw(&mut grid, &DARK, &mut |id, x, y| Some((if id == 2 && (x, y) == (0, 0) { 'F' } else { '.' }, 0xFFFFFF, 0)));
    assert_eq!((grid.get(320, 0).ch, grid.get(11, 11).ch), ('F', '.'), "the full window from its screen's corner, the other window still drawn");
    assert_ne!(grid.get(100, 50).ch, '.', "the first screen's desktop is still there");
    // Alt+Shift+arrows in wm; with no screen on that side it says so.
    let mut wm = Wm::new(320, 90);
    wm.desk.arrange(layout((320, 90), &[Beside { size: (240, 67), side: Side::Right, of: 0 }]));
    wm.desk.add(text(5, "five"));
    wm.desk.place(5, Rect::new(10, 10, 40, 10));
    assert_eq!(wm.key(Key(event(KEY_RIGHT, 0, MOD_ALT | MOD_SHIFT))), Action::Redraw);
    assert_eq!(rect(&wm.desk, 5), (327, 6, 40, 10), "10 of 320 columns in is 7 of 240; 9 of 88 rows is 6 of 67");
    wm.key(Key(event(KEY_RIGHT, 0, MOD_ALT | MOD_SHIFT)));
    assert_eq!(wm.notice.as_deref(), Some("To another screen: no screen is to the right of this one"));
    // Back to one screen: the second's windows come onto the first at their place and share of it.
    wm.desk.arrange(layout((320, 90), &[]));
    assert_eq!((wm.desk.cols, rect(&wm.desk, 5)), (320, (9, 8, 53, 13)));
}

// 000-APP-0111: the first screen's mode from the next start on Settings' screen page: auto and the modes the loader
// listed, each step the shell's `screen mode`; the mode in use beside it; why nothing is asked without either.
#[test]
fn the_screen_page_chooses_the_first_screens_mode_through_the_shell() {
    use settings::{mode_text, Outcome, ScreenModes, Settings, SCREEN, SCREEN_ROWS};
    // OVMF's modes on VGA std as the handoff words them; the file read as the loader reads it, a mode not listed left out.
    let words: Vec<u32> = [(640u32, 480u32), (800, 600), (1024, 768), (1280, 800)].iter().map(|&(w, h)| w << 16 | h).collect();
    let modes = |file: &str| ScreenModes::new(&words, (1280, 800), file);
    assert_eq!(modes("").next, None);
    assert_eq!(modes("# x\nMODE First 1024X768\nplace B right-of A start\n").next, Some((1024, 768)));
    assert_eq!(modes("mode first 1024x768\nmode first auto\n").next, None, "the last line wins");
    assert_eq!(modes("mode first 1234x567\n").next, None, "not listed: the loader's own choice");
    assert_eq!(modes("mode first 800x600 now\nmode second 640x480\n").next, None);
    assert_eq!((mode_text(None), mode_text(Some((800, 600)))), (String::from("auto"), String::from("800x600")));
    let config = background::Config::default();
    let mut s = Settings::new(&config, (160, 50));
    (s.pixels, s.shell, s.modes) = ((1280, 800), true, modes("mode first 1024x768\n"));
    assert_eq!(s.screen_rows(&config)[3], (SCREEN_ROWS[3], String::from("< 1024x768 > now 1280x800")));
    for _ in 0..SCREEN { s.key(key(KEY_DOWN), &config); }
    s.key(key(KEY_ENTER), &config);
    for _ in 0..3 { s.key(key(KEY_DOWN), &config); }
    assert_eq!(s.screen_row_name(), "Mode");
    // → the next listed mode, then round through auto; ← back.
    assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::Screen(String::from("screen mode 1280x800")));
    assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::Screen(String::from("screen mode auto")));
    assert_eq!(s.screen_rows(&config)[3].1, "< auto > now 1280x800");
    assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::Screen(String::from("screen mode 640x480")));
    assert_eq!(s.key(key(KEY_LEFT), &config), Outcome::Screen(String::from("screen mode auto")));
    // A click on the row chooses it and steps it on.
    let inner = s.area().inner();
    s.screen_row = 0;
    assert_eq!(s.click(inner.x + 20, inner.y + 1 + 3, &config), Outcome::Screen(String::from("screen mode 640x480")));
    assert_eq!(s.screen_row, 3);
    // Drawn: the row, and where the mode is kept.
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    s.draw(&mut grid, &DARK, &config);
    let text: String = (0..50).map(|y| (0..160).map(|x| grid.get(x, y).ch).collect::<String>()).collect();
    assert!(text.contains("Mode        < 640x480 > now 1280x800") && text.contains("Mode: the first screen's from the next start, by the shell."), "{}", text);
    // No modes listed, or no shell: nothing is asked, and the page says why.
    s.modes = ScreenModes::new(&[], (800, 600), "");
    assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::Stay);
    assert_eq!(s.message.as_deref(), Some("The loader listed no modes: none can be chosen here"));
    assert_eq!(s.screen_rows(&config)[3].1, "< auto > now 800x600");
    (s.shell, s.modes) = (false, modes(""));
    assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::Stay);
    assert_eq!(s.message.as_deref(), Some("Choosing the mode needs the shell's commands, which wm does not hold"));
    // wm gives the page the modes it read.
    let mut wm = Wm::new(160, 50);
    wm.modes = modes("mode first 800x600\n");
    wm.key(alt_char('s'));
    for _ in 0..SCREEN { wm.key(key(KEY_DOWN)); }
    wm.key(key(KEY_ENTER));
    for _ in 0..3 { wm.key(key(KEY_DOWN)); }
    assert!(wm.status().contains("SETTINGS=Screen:Mode"), "{}", wm.status());
}

// 000-APP-0178: the screen page's At boot row turns `desktop` in data/wm.conf on and off, with Enter, → and ← and a click.
#[test]
fn the_screen_page_says_whether_the_shell_starts_wm_at_each_boot() {
    use settings::{Outcome, Settings, DESKTOP_ROW, SCREEN, SCREEN_ROWS};
    let off = background::Config::default();
    let on = background::Config { desktop: true, ..off.clone() };
    let mut s = Settings::new(&off, (160, 50));
    assert_eq!(s.screen_rows(&off)[DESKTOP_ROW], (SCREEN_ROWS[DESKTOP_ROW], String::from("[ ]  the shell's prompt; wm when typed")));
    assert_eq!(s.screen_rows(&on)[DESKTOP_ROW], ("At boot", String::from("[x]  wm, started by the shell after autorun.msh")));
    for _ in 0..SCREEN { s.key(key(KEY_DOWN), &off); }
    s.key(key(KEY_ENTER), &off);
    for _ in 0..DESKTOP_ROW { s.key(key(KEY_DOWN), &off); }
    assert_eq!(s.screen_row_name(), "At boot");
    assert_eq!(s.key(key(KEY_ENTER), &off), Outcome::Changed(on.clone()));
    assert_eq!(s.key(key(KEY_RIGHT), &on), Outcome::Changed(off.clone()));
    assert_eq!(s.key(key(KEY_LEFT), &off), Outcome::Changed(on.clone()));
    // Without the shell's commands too: wm keeps the setting itself, and the shell reads it.
    s.shell = false;
    let inner = s.area().inner();
    s.screen_row = 0;
    assert_eq!(s.click(inner.x + 20, inner.y + 1 + DESKTOP_ROW, &on), Outcome::Changed(off.clone()));
    assert_eq!(s.screen_row, DESKTOP_ROW);
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    s.draw(&mut grid, &DARK, &on);
    let text: String = (0..50).map(|y| (0..160).map(|x| grid.get(x, y).ch).collect::<String>()).collect();
    assert!(text.contains("At boot     [x]  wm, started by the shell after autorun.msh") && text.contains("At boot: started by the shell once autorun.msh has ended."), "{}", text);
}

// 177-APP-0094: Settings' screen page places each screen after the first against an earlier one, through the shell's
// `screen place`, which keeps it in data/displays.txt; the rows read where each stands from the desk's rectangles.
#[test]
fn the_screen_page_places_each_screen_through_the_shell() {
    use settings::{place_of, DeskScreen, Outcome, Settings, PLACE_ROWS, SCREEN, SCREEN_ROWS};
    let at = |name: &str, x: usize, y: usize, width: usize, height: usize| DeskScreen { name: String::from(name), x, y, width, height };
    // The Ryzen's three monitors, each right of the one before, tops aligned.
    let ryzen = vec![at("DP-2", 0, 0, 2560, 1600), at("HDMI-A-1", 2560, 0, 3440, 1440), at("HDMI-A-2", 6000, 0, 1366, 768)];
    assert_eq!((place_of(&ryzen, 0), place_of(&ryzen, 1), place_of(&ryzen, 2)), (None, Some((0, 0, 0)), Some((0, 1, 0))));
    // Each side and edge read back: below at its right, left of at its bottom, above at its left; apart: none.
    assert_eq!(place_of(&[at("DP-2", 0, 0, 2560, 1600), at("B", 1194, 1600, 1366, 768)], 1), Some((2, 0, 1)));
    assert_eq!(place_of(&[at("DP-2", 1366, 0, 2560, 1600), at("B", 0, 832, 1366, 768)], 1), Some((1, 0, 1)));
    assert_eq!(place_of(&[at("DP-2", 0, 768, 2560, 1600), at("B", 0, 0, 1366, 768)], 1), Some((3, 0, 0)));
    assert_eq!(place_of(&[at("DP-2", 0, 0, 2560, 1600), at("B", 3000, 0, 1366, 768)], 1), None);
    // The page: its own rows, then one for each screen after the first.
    let config = background::Config::default();
    let mut s = Settings::new(&config, (160, 50));
    (s.pixels, s.scale, s.shell) = ((2560, 1600), 200, true);
    s.set_desk(ryzen.clone());
    let rows = s.screen_rows(&config);
    assert_eq!(rows[SCREEN_ROWS.len()..], [(PLACE_ROWS[0], String::from("HDMI-A-1 < right-of DP-2 at its top >")), (PLACE_ROWS[1], String::from("HDMI-A-2 < right-of HDMI-A-1 at its top >"))]);
    for _ in 0..SCREEN { s.key(key(KEY_DOWN), &config); }
    s.key(key(KEY_ENTER), &config);
    for _ in 0..SCREEN_ROWS.len() { s.key(key(KEY_DOWN), &config); }
    assert_eq!(s.screen_row_name(), "Screen 2");
    // → steps the place through the edges, the sides and the earlier screens, at once; ← back.
    assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::Screen(String::from("screen place HDMI-A-1 right-of DP-2 end")));
    assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::Screen(String::from("screen place HDMI-A-1 left-of DP-2 start")));
    assert_eq!(s.screen_rows(&config)[SCREEN_ROWS.len()].1, "HDMI-A-1 < left-of DP-2 at its top >", "the place asked for until the screens are read again");
    assert_eq!(s.key(key(KEY_LEFT), &config), Outcome::Screen(String::from("screen place HDMI-A-1 right-of DP-2 end")));
    // The third screen goes round from right of the second to above the first, at its right.
    s.key(key(KEY_DOWN), &config);
    s.key(key(KEY_DOWN), &config);
    assert_eq!(s.screen_row, SCREEN_ROWS.len() + 1, "the last row stays");
    assert_eq!(s.key(key(KEY_LEFT), &config), Outcome::Screen(String::from("screen place HDMI-A-2 above DP-2 end")));
    // The screens read again: the rectangles say where each stands.
    s.set_desk(ryzen.clone());
    assert_eq!(s.screen_rows(&config)[SCREEN_ROWS.len()].1, "HDMI-A-1 < right-of DP-2 at its top >");
    // A click on a place's row chooses it and steps it on.
    let inner = s.area().inner();
    assert_eq!(s.click(inner.x + 20, inner.y + 1 + SCREEN_ROWS.len(), &config), Outcome::Screen(String::from("screen place HDMI-A-1 right-of DP-2 end")));
    assert_eq!(s.screen_row, SCREEN_ROWS.len());
    // Drawn: the rows, and where a place is kept.
    let mut cells = vec![Cell::BLANK; 160 * 50];
    let mut grid = Grid::new(&mut cells, 160, 50);
    s.draw(&mut grid, &DARK, &config);
    let text: String = (0..50).map(|y| (0..160).map(|x| grid.get(x, y).ch).collect::<String>()).collect();
    assert!(text.contains("Screen 3    HDMI-A-2 < right-of HDMI-A-1 at its top >") && text.contains("3 screens: a place is set by the shell, in data/displays.txt."), "{}", text);
    // Without the shell's commands nothing is asked, and the page says why.
    s.shell = false;
    assert_eq!(s.key(key(KEY_RIGHT), &config), Outcome::Stay);
    assert_eq!(s.message.as_deref(), Some("Placing a screen needs the shell's commands, which wm does not hold"));
    // One screen: no place rows, and a row chosen below them comes back up.
    s.set_desk(vec![at("boot", 0, 0, 1280, 800)]);
    assert_eq!((s.screen_count(), s.screen_rows(&config).len(), s.screen_row), (SCREEN_ROWS.len(), SCREEN_ROWS.len(), SCREEN_ROWS.len() - 1));
    // wm gives an open page the desk's screens, and its status names the row.
    let mut wm = Wm::new(160, 50);
    wm.set_screens(ryzen);
    wm.key(alt_char('s'));
    for _ in 0..SCREEN { wm.key(key(KEY_DOWN)); }
    wm.key(key(KEY_ENTER));
    for _ in 0..SCREEN_ROWS.len() + 1 { wm.key(key(KEY_DOWN)); }
    assert!(wm.status().contains("SETTINGS=Screen:Screen 3"), "{}", wm.status());
}

#[test]
fn the_desk_from_display_wit_1_7s_screens_in_pixels() {
    // The Ryzen's three monitors as 177-KRN-0274's `screens` would place them, each right of the one before, tops aligned,
    // at wm's 200% (cells of 16 x 32): DP-2 2560x1600 (the first), HDMI-A-1 3440x1440, HDMI-A-2 1366x768.
    let placed = [screens::Placed { x: 2560, y: 0, width: 3440, height: 1440, first: false },
                  screens::Placed { x: 0, y: 0, width: 2560, height: 1600, first: true },
                  screens::Placed { x: 6000, y: 0, width: 1366, height: 768, first: false }];
    let l = screens::from_pixels((7366, 1600), &placed, (16, 32));
    assert_eq!(l.screens, vec![Rect::new(0, 0, 160, 50), Rect::new(160, 0, 215, 45), Rect::new(375, 0, 85, 24)], "the first first, then as given");
    assert_eq!((l.cols, l.rows), (460, 50));
    assert_eq!((l.screen_of(170, 10), l.beside(0, screens::Side::Right), l.beside(1, screens::Side::Right)), (1, Some(1), Some(2)));
    // At 150% (12 x 24) 1366 is not whole cells: the cell across the edge is on neither screen.
    let two = [screens::Placed { x: 0, y: 0, width: 1366, height: 768, first: true }, screens::Placed { x: 1366, y: 0, width: 1920, height: 1080, first: false }];
    let l = screens::from_pixels((3286, 1080), &two, (12, 24));
    assert_eq!(l.screens, vec![Rect::new(0, 0, 113, 32), Rect::new(114, 0, 159, 45)]);
    assert_eq!(l.cols, 273);
    // One screen: the desk is that screen.
    let one = [screens::Placed { x: 0, y: 0, width: 1280, height: 800, first: true }];
    assert_eq!(screens::from_pixels((1280, 800), &one, (8, 16)), screens::layout((160, 50), &[]));
}

#[test]
fn the_pointer_put_back_on_a_screen() {
    // 177-APP-0094: the Ryzen's three monitors, tops aligned: below the shorter two the desk is on no screen.
    let placed = [screens::Placed { x: 0, y: 0, width: 2560, height: 1600, first: true },
                  screens::Placed { x: 2560, y: 0, width: 3440, height: 1440, first: false },
                  screens::Placed { x: 6000, y: 0, width: 1366, height: 768, first: false }];
    let back = |x, y| screens::put_back(&placed, x, y);
    // On a screen, at its edges too: left where it is.
    assert_eq!([back(0, 0), back(2559, 1599), back(2560, 1439), back(7365, 767), back(6000, 0)], [None; 5]);
    // Below the middle one: straight up to its last row, not across to the first.
    assert_eq!(back(4000, 1500), Some((4000, 1439)));
    // Below the right one, nearer the middle's corner than its own bottom: the nearest pixel of all wins.
    assert_eq!(back(7300, 1599), Some((7300, 767)));
    assert_eq!(back(6010, 1500), Some((5999, 1439)));
    // Just past the middle's corner: its corner pixel.
    assert_eq!(back(6000, 1440), Some((5999, 1439)));
    // A screen with no pixels is passed over; with none, nowhere to go.
    let empty = [screens::Placed { x: 0, y: 0, width: 0, height: 0, first: true }, placed[1]];
    assert_eq!(screens::put_back(&empty, 10, 10), Some((2560, 10)));
    assert_eq!(screens::put_back(&[], 10, 10), None);
}

#[test]
fn the_bars_dialogs_and_menu_on_their_screen() {
    // 177-APP-0094 on display.wit 1.7: a 1366x768 monitor left of the first screen (1920x1080), in 8x16 cells: 170x48, and
    // 239x67 from column 171 (the cell across the edge is on neither); the first screen's bars and dialogs within its cells.
    let placed = [screens::Placed { x: 1366, y: 0, width: 1920, height: 1080, first: true }, screens::Placed { x: 0, y: 0, width: 1366, height: 768, first: false }];
    let layout = screens::from_pixels((3286, 1080), &placed, (8, 16));
    assert_eq!(layout.screens, vec![Rect::new(171, 0, 239, 67), Rect::new(0, 0, 170, 48)]);
    let (cols, rows) = (layout.cols, layout.rows);
    let mut wm = Wm::new(cols, rows);
    wm.relayout(layout, 100);
    assert_eq!((wm.first(), wm.view()), (Rect::new(171, 0, 239, 67), Rect::new(171, 0, 239, 67)));
    let draw = |wm: &mut Wm| -> Vec<String> {
        let mut cells = vec![Cell::BLANK; cols * rows];
        let mut grid = Grid::new(&mut cells, cols, rows);
        wm.draw(&mut grid, &DARK, &mut |_: u32, _: usize, _: usize| None, None);
        (0..rows).map(|y| (0..cols).map(|x| grid.get(x, y).ch).collect()).collect()
    };
    let lines = draw(&mut wm);
    let from = |line: &String, x: usize| line.chars().skip(x).collect::<String>();
    assert!(from(&lines[0], 171).starts_with(" wm "), "the top bar from the first screen's left edge: {:?}", &lines[0]);
    assert!(lines[0].chars().take(170).all(|c| c != 'w'), "nothing of it on the screen to its left");
    assert!(from(&lines[66], 171).starts_with("No windows."), "the status line on the first screen's last row");
    // The top bar's items are where the first screen shows them: help clicked at its place there.
    let items = desk::bar_layout(239, 0).0;
    let (at, _, _) = *items.iter().find(|i| i.2 == desk::Bar::Help).unwrap();
    assert_eq!(wm.pointer(171 + at, 0, 1, 0), Action::Redraw);
    wm.pointer(171 + at, 0, 0, 0);
    assert!(wm.status().starts_with("MODE=HELP"), "{}", wm.status());
    let lines = draw(&mut wm);
    let row = lines.iter().position(|l| l.contains("wm — keys")).unwrap();
    let x = lines[row].find("wm — keys").map(|b| lines[row][..b].chars().count()).unwrap();
    assert!(x > 171 && x < 410, "the help's title on the first screen: column {}", x);
    // The same cells on the other screen are not the bar: a click there does nothing of it.
    wm.key(key(KEY_ESC));
    assert_eq!(wm.pointer(at, 0, 1, 0), Action::Redraw);
    wm.pointer(at, 0, 0, 0);
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    // A right click on the other screen opens the programs there; a click outside it closes them.
    wm.pointer(20, 30, 2, 0);
    wm.pointer(20, 30, 0, 0);
    assert!(wm.status().starts_with("MODE=MENU"), "{}", wm.status());
    assert_eq!(wm.view(), Rect::new(0, 0, 170, 48));
    let lines = draw(&mut wm);
    let framed: Vec<usize> = (0..rows).filter(|&y| lines[y].chars().nth(20) == Some('┌')).collect();
    assert_eq!(framed, vec![30], "the menu's corner at the click, on that screen");
    assert!(lines.iter().all(|l| l.chars().skip(170).all(|c| c != '┌')), "none of it on the first screen");
    wm.pointer(300, 30, 1, 0);
    wm.pointer(300, 30, 0, 0);
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    // Alt+L's list and Alt+R's line on the first screen.
    wm.key(alt_char('r'));
    let lines = draw(&mut wm);
    let row = lines.iter().position(|l| l.contains("Run in a window")).unwrap();
    let x = lines[row].find("Run in a window").map(|b| lines[row][..b].chars().count()).unwrap();
    assert!(x > 171, "the run line on the first screen: column {}", x);
}

#[test]
fn what_a_frame_changed_one_box_a_screen() {
    use damage::Damage;
    // 177-APP-0094, display.wit 1.7's desk-drawn: the Ryzen's DP-2 2560x1600 first, HDMI 3440x1440 right of it, HDMI
    // 1366x768 right of that.
    let screens = [(0, 0, 2560, 1600), (2560, 0, 3440, 1440), (6000, 0, 1366, 768)];
    let mut d = Damage::new(&screens);
    assert!(d.is_empty() && d.take().is_empty(), "nothing drawn, nothing to show");
    // Two cells on the first screen and the pointer across the first two screens' edge: a box for each of the two.
    d.cell(0, 320, (0, 0), (8, 16));
    d.cell(321, 320, (0, 0), (8, 16));
    d.add((2550, 100, 16, 24));
    assert_eq!(d.take(), vec![(0, 0, 2560, 124), (2560, 100, 6, 24)], "each screen's own part, the first's joined with the cells");
    assert!(d.is_empty(), "taken");
    // Below the third screen (the desk's corner no screen covers): nothing; a frame from nothing: every screen whole.
    d.add((6100, 900, 50, 50));
    assert!(d.is_empty());
    d.all();
    assert_eq!(d.take(), screens.to_vec());
    // A desk not lent: no screens, nothing kept.
    let mut none = Damage::new(&[]);
    none.add((0, 0, 10, 10));
    assert!(none.is_empty());
}

#[test]
fn the_backgrounds_information_on_the_first_screen() {
    use background::{layout, layout_in, Backdrop, Config, Picture};
    // 177-APP-0094: on a desk of the first screen (1920x1080) with a 1366x768 screen left of it, the time and date go to
    // the first screen's corner, not the desk's, which no screen covers below 768 on the left.
    let config = Config { picture: Picture::Abstract, ..Config::default() };
    let whole = layout(&config, 1920, 1080, 1, 100).unwrap().0;
    let inside = layout_in(&config, (1366, 0, 1920, 1080), 1, 100).unwrap().0;
    assert_eq!((inside.0, inside.1, inside.2, inside.3), (whole.0 + 1366, whole.1, whole.2, whole.3));
    // The frame at half the pixels each way (over 4 MiB): the area too.
    let (mut b, _) = Backdrop::new(config, (3286, 1080), &mut |_| None);
    assert_eq!((b.unit, b.width, b.height), (2, 1643, 540));
    assert_eq!(b.info_area(), (0, 0, 1643, 540), "no area: all of it");
    b.area = Some((1366, 0, 1920, 1080));
    assert_eq!(b.info_area(), (683, 0, 960, 540));
    // At one pixel each (within 4 MiB): the area as it is.
    let (mut small, _) = Backdrop::new(Config { picture: Picture::Abstract, ..Config::default() }, (1000, 600), &mut |_| None);
    small.area = Some((400, 0, 600, 600));
    assert_eq!((small.unit, small.info_area()), (1, (400, 0, 600, 600)));
    // wm.conf's `desk`: auto by default, read and written back; auto lends a desk of two screens, always of one too.
    use background::Lend;
    assert_eq!(Config::default().desk, Lend::Auto);
    let (read, problems) = Config::parse("desk = always");
    assert!(problems.is_empty() && read.desk == Lend::Always);
    assert!(read.format().contains("\ndesk = always\n"));
    assert_eq!(Config::parse(&read.format()).0, read);
    assert_eq!(Config::parse("desk = sometimes").1, vec![String::from("line 1: desk is auto, always or off")]);
    assert_eq!([Lend::Auto, Lend::Always, Lend::Off].map(|l| (l.lends(1), l.lends(2))), [(false, true), (true, true), (false, false)]);
}

#[test]
fn the_desk_over_three_screens() {
    use screens::{layout, Beside, Side};
    // The Ryzen's three monitors (the maintainer's word of 2026-11-27): DP-2's 3440x1440 first, an HDMI monitor's 1366x768
    // on each side of it; in 8x16 cells, 430x90 and 170x48.
    let three = layout((430, 90), &[Beside { size: (170, 48), side: Side::Left, of: 0 }, Beside { size: (170, 48), side: Side::Right, of: 0 }]);
    assert_eq!((three.cols, three.rows), (770, 90));
    assert_eq!(three.screens, vec![Rect::new(170, 0, 430, 90), Rect::new(0, 0, 170, 48), Rect::new(600, 0, 170, 48)]);
    // The screen beside another: the nearest on that side that shares rows with it.
    assert_eq!((three.beside(0, Side::Left), three.beside(0, Side::Right), three.beside(1, Side::Right), three.beside(2, Side::Left)), (Some(1), Some(2), Some(0), Some(0)));
    assert_eq!((three.beside(1, Side::Left), three.beside(0, Side::Below)), (None, None));
    // One asked for where another already is goes past it; one beside a screen not placed yet is beside the first.
    let past = layout((100, 50), &[Beside { size: (80, 40), side: Side::Right, of: 0 }, Beside { size: (60, 30), side: Side::Right, of: 0 }]);
    assert_eq!(past.screens, vec![Rect::new(0, 0, 100, 50), Rect::new(100, 0, 80, 40), Rect::new(180, 0, 60, 30)]);
    let chained = layout((100, 50), &[Beside { size: (80, 40), side: Side::Below, of: 0 }, Beside { size: (60, 30), side: Side::Right, of: 1 }, Beside { size: (10, 10), side: Side::Left, of: 7 }]);
    assert_eq!(chained.screens, vec![Rect::new(10, 0, 100, 50), Rect::new(10, 50, 80, 40), Rect::new(90, 50, 60, 30), Rect::new(0, 0, 10, 10)]);
    assert_eq!((chained.beside(0, Side::Right), chained.beside(1, Side::Right), chained.beside(2, Side::Above)), (None, Some(2), Some(0)));
    // wm over the three: a window from the left screen to the middle, then to the right; the middle's sides are crossed.
    let mut desk = Desk::new(430, 90);
    desk.arrange(three.clone());
    desk.add(text(1, "one"));
    desk.place(1, Rect::new(10, 10, 60, 20));
    assert_eq!(desk.screen_of(desk.get(1).unwrap().rect), 1);
    assert!(desk.to_screen(1, Side::Right));
    assert_eq!(desk.screen_of(desk.get(1).unwrap().rect), 0);
    assert!(desk.to_screen(1, Side::Right));
    assert_eq!(desk.screen_of(desk.get(1).unwrap().rect), 2);
    assert!(!desk.to_screen(1, Side::Right), "nothing right of the right one");
    desk.place(1, Rect::new(171, 10, 60, 20));
    desk.snap(1);
    assert_eq!(rect(&desk, 1), (171, 10, 60, 20), "the middle's left edge has a screen beyond");
    desk.place(1, Rect::new(160, 10, 60, 20));
    assert_eq!(rect(&desk, 1), (160, 10, 60, 20), "across the left screen and the middle");
    // A screen gone: its windows come onto the first.
    desk.place(1, Rect::new(700, 10, 60, 20));
    desk.arrange(layout((430, 90), &[Beside { size: (170, 48), side: Side::Left, of: 0 }]));
    assert_eq!(desk.screen_of(desk.get(1).unwrap().rect), 0, "the right screen gone");
}

#[test]
fn a_move_of_the_pointer_alone() {
    // 215-PRT-0018: a move that changes nothing drawn but the pointer is drawn alone; over the top bar, whose items light
    // under it, in a menu, or while a window is dragged, the rest is drawn too.
    let mut wm = Wm::new(160, 50);
    assert!(!wm.moved_alone(None), "the first move");
    wm.pointer(40, 20, 0, 0);
    let was = wm.pointer;
    wm.pointer(50, 25, 0, 0);
    assert!(wm.moved_alone(was));
    wm.pointer(50, 0, 0, 0);
    assert!(!wm.moved_alone(Some((50, 25))), "onto the top bar");
    assert!(!wm.moved_alone(Some((50, 0))), "off it");
    wm.pointer(50, 25, 0, 0);
    wm.key(alt_char('p'));
    assert!(matches!(wm.mode, Mode::Menu(_)));
    wm.pointer(52, 26, 0, 0);
    assert!(!wm.moved_alone(Some((50, 25))), "in the menu");
    wm.key(key(KEY_ESC));
    wm.desk.add(text(1, "one"));
    let r = wm.desk.get(1).unwrap().rect;
    wm.pointer(r.x + 3, r.y, 1, 0);
    wm.pointer(r.x + 8, r.y + 2, 1, 0);
    assert!(!wm.moved_alone(Some((r.x + 3, r.y))), "dragging a window");
}

// `wm reef SECONDS [key=value ...]`: only a first word reef asks for a run; its seconds and keys, or what is wrong (000-APP-0180).
#[test]
fn wm_reef_asks_for_a_run_of_its_seconds_with_its_keys_and_names_what_is_wrong() {
    use reefrun::{asked, Run, SECONDS};
    for args in ["", "fm", "fm reef", "reefs 60"] { assert_eq!(asked(args), None, "{args:?} starts programs as before"); }
    assert_eq!(asked("reef"), Some(Ok(Run { seconds: SECONDS.0, lines: String::new() })), "a minute when not said");
    let both = Run { seconds: 120, lines: String::from("aquarium-seed = 7\naquarium-detail = low\n") };
    assert_eq!(asked("reef 120 aquarium-seed=7 aquarium-detail=low"), Some(Ok(both.clone())));
    assert_eq!(asked("reef,120,aquarium-seed=7,aquarium-detail=low"), Some(Ok(both)), "the shell's comma form too");
    assert_eq!(asked("reef aquarium-beams=50"), Some(Ok(Run { seconds: 60, lines: String::from("aquarium-beams = 50\n") })), "keys without seconds");
    for (args, said) in [("reef 0", "0 is not 1 to 3600 seconds"), ("reef 3601", "3601 is not 1 to 3600"), ("reef soon", "soon is not 1 to 3600"),
                         ("reef 60 fast", "fast is not key=value"), ("reef 60 120", "120 is not key=value"), ("reef =low", "=low is not key=value")] {
        let why = asked(args).unwrap().unwrap_err();
        assert!(why.starts_with("wm reef: ") && why.contains(said), "{args:?}: {why}");
    }
}

#[test]
fn a_runs_keys_lie_over_wm_conf_unsaved_and_the_aquarium_is_shown_whatever_they_say() {
    use reefrun::{asked, over};
    let (mine, problems) = Config::parse("background = abstract\npattern = aurora\naquarium-seed = 11\naquarium-beams = 30\n");
    assert!(problems.is_empty(), "{problems:?}");
    let run = asked("reef 30 aquarium-beams=70 aquarium-fish-cap=8 background=none").unwrap().unwrap();
    let (used, problems) = over(&mine, &run);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(used.picture, Picture::Aquarium, "the aquarium whatever the keys say");
    assert_eq!((used.aquarium.seed, used.aquarium.beams, used.aquarium.fish_cap), (Some(11), 70, Some(8)), "wm.conf's seed kept, the run's beams and cap over it");
    assert_eq!(used.pattern, mine.pattern, "what the run does not name stays");
    assert_eq!((&mine.picture, mine.pattern, mine.aquarium.beams), (&Picture::Abstract, Pattern::Aurora, 30), "wm.conf's own settings untouched");
    let (_, problems) = over(&mine, &asked("reef aquarium-beams=150 aquarium-fins=9").unwrap().unwrap());
    assert_eq!(problems, ["wm reef: aquarium-beams = 150: aquarium-beams is 0 to 100 of each hundred", "wm reef: aquarium-fins = 9: unknown key aquarium-fins"],
               "each key not understood is named with why");
}

#[test]
fn a_run_logs_every_ten_seconds_and_in_sum_and_is_done_at_its_end() {
    use reefrun::{asked, Tally};
    let run = asked("reef 25").unwrap().unwrap();
    let mut scene = aquarium::Aquarium::new(aquarium::Settings::default(), 2026, 160, 90).unwrap();
    let start = 5_000;
    let mut tally = Tally::new(&run, start);
    let mut lines = Vec::new();
    // Twenty frames a second, each of 40 ms but every hundredth of 90.
    for frame in 1..=600usize {
        let now = start + frame * 50;
        scene.advance(50);
        scene.render();
        let ms = if frame % 100 == 0 { 90 } else { 40 };
        if let Some(line) = tally.add(ms, now, &scene) { lines.push(line); }
        if tally.done(now) { assert_eq!(frame, 500, "done after its 25 seconds"); break; }
    }
    assert_eq!(lines.len(), 3, "at 10 s, 20 s and the end: {lines:?}");
    assert!(lines[0].starts_with("[WM] REEF 10 S: 20.00 FRAMES A SECOND, 40 MS A FRAME ON AVERAGE, 90 MS AT MOST, "), "{}", lines[0]);
    assert!(lines[2].starts_with("[WM] REEF 25 S: 20.00 FRAMES A SECOND, "), "{}", lines[2]);
    let points = scene.drawn;
    assert!(points > 0 && lines.iter().all(|l| l.contains(" POINTS A FRAME FOR THEM; NO DECISIONS: THE FISH STEER BY THEIR RULES")), "{lines:?}");
    assert_eq!(tally.rest(start + 25_000, &scene), None, "the end's line was given with its frame");
    let sum = tally.summary(start + 25_000, &scene);
    assert!(sum.starts_with("[WM] REEF RUN DONE: 500 FRAMES IN 25 S; 20.00 FRAMES A SECOND, 40 MS A FRAME ON AVERAGE, 90 MS AT MOST, "), "{sum}");
    assert!(sum.ends_with(&format!("NO DECISIONS: THE FISH STEER BY THEIR RULES, {} MS DROPPED", scene.dropped_ms)), "{sum}");
    // The end between frames: the frames since the last line still get theirs.
    let run = asked("reef 20").unwrap().unwrap();
    let mut tally = Tally::new(&run, start);
    let lines: Vec<String> = (1..=150usize).filter_map(|frame| tally.add(40, start + frame * 100, &scene)).collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(!tally.done(start + 15_000) && tally.done(start + 20_000));
    let last = tally.rest(start + 20_000, &scene).expect("the last ten seconds' line");
    assert!(last.starts_with("[WM] REEF 20 S: 5.00 FRAMES A SECOND, 40 MS A FRAME ON AVERAGE, 40 MS AT MOST, "), "{last}");
    assert_eq!(tally.rest(start + 20_000, &scene), None, "given once");
}

// 260-APP-0185: wm starts console and the tests itself, in console, though they ask for the network; anything else that
// asks for it starts in the shell's window.
#[test]
fn console_and_the_tests_start_in_wm_the_rest_of_the_network_in_the_shell() {
    assert!(menu::starts_itself("console"));
    for name in menu::TESTS { assert!(menu::starts_itself(name), "{}", name); }
    assert!(menu::CATEGORIES.iter().any(|(label, names)| *label == "Tests and performance" && names.starts_with(menu::TESTS)));
    // panelgrid is listed among them, and is a program of its own windows (100005-APP-0213).
    assert!(menu::CATEGORIES.iter().any(|(label, names)| *label == "Tests and performance" && names.contains(&"panelgrid")));
    assert!(!menu::starts_itself("panelgrid"));
    for name in ["agent", "msg", "tgtxt", "mail", "www", "netcheck", "telnet"] { assert!(!menu::starts_itself(name), "{}", name); }
}

#[test]
fn a_frames_phases_and_the_cells_kept() {
    use phases::{Drawn, Phase, Phases, Spans};
    // What a span of frames spent, a frame's share each, the rest the loop's other work (000-APP-0188).
    let mut p = Phases::new(1_000_000_000);
    assert_eq!(p.line(1_100_000_000), None);
    p.add(Phase::Simulation, 2_000_000);
    p.add(Phase::Scene, 10_000_000);
    p.add(Phase::Expansion, 6_000_000);
    p.add(Phase::Composition, 4_000_000);
    p.add(Phase::Waiting, 70_000_000);
    p.asked_ms = 60;
    p.frame(3000, 0);
    p.frame(1000, 2000);
    assert_eq!(p.line(1_100_000_000).unwrap(), "2 FRAMES IN 0.1 S, ONE EVERY 50.0 MS: SIMULATION 1.0, SCENE 5.0, EXPANSION 3.0, COMPOSITION 2.0, \
                                                INFORMATION 0.0, WAITING 35.0 (30 ASKED), THE REST 4.0 MS A FRAME; 2000 CELLS DRAWN AND 1000 KEPT A FRAME");
    // Phases longer than the span leave no rest, not a negative one.
    p.add(Phase::Information, 50_000_000);
    assert!(p.line(1_100_000_000).unwrap().contains("INFORMATION 25.0, WAITING 35.0 (30 ASKED), THE REST 0.0 MS A FRAME"));
    // The minute alone, or with a reef run's spans: each present takes every phase and frame.
    let mut s = Spans { minute: Phases::new(0), part: None, all: None };
    s.add(Phase::Scene, 5);
    s.asked(3);
    s.frame(7, 1);
    assert_eq!((s.minute.ns[1], s.minute.asked_ms, s.minute.frames, s.minute.drawn, s.minute.kept), (5, 3, 1, 7, 1));
    let mut s = Spans { minute: Phases::new(0), part: Some(Phases::new(0)), all: Some(Phases::new(0)) };
    s.add(Phase::Waiting, 9);
    s.frame(2, 0);
    for p in [&s.minute, s.part.as_ref().unwrap(), s.all.as_ref().unwrap()] { assert_eq!((p.ns[5], p.frames, p.drawn), (9, 1, 2)); }
    // The reef's cells as last drawn: the same cell again is kept; another, one marked stale, any after `forget` or on a
    // grid of another size are drawn; a cell not the reef's (None) always.
    let mut d = Drawn::default();
    assert!(d.draw(0, 3, Some(5u32)));
    assert!(!d.draw(0, 3, Some(5)));
    assert!(d.draw(0, 3, Some(6)));
    assert!(!d.draw(0, 3, Some(6)));
    assert!(d.draw(1, 3, None) && d.draw(1, 3, None));
    d.stale(0);
    assert!(d.draw(0, 3, Some(6)));
    assert!(!d.draw(0, 3, Some(6)));
    d.forget();
    assert!(d.draw(0, 3, Some(6)));
    assert!(d.draw(0, 4, Some(6)) && !d.draw(0, 4, Some(6)));
    assert!(d.draw(9, 4, Some(1)) && d.draw(9, 4, Some(1)));
    d.stale(9); // outside the grid: nothing to mark
}

#[test]
fn a_cell_drawn_a_row_at_a_time_is_the_cell_drawn_a_pixel_at_a_time() {
    // 000-APP-0188: every glyph of the 8 × 16 font, as mind::gfx's glyph16 draws it with a background, on pixels wider
    // apart than the screen is wide; a cell not wholly on them is left for the caller.
    let (width, height, stride) = (37usize, 40usize, 48usize);
    let by_pixel = |pixels: &mut Vec<u32>, x: usize, y: usize, rows: &[u8; 16], fg: u32, bg: u32| {
        for (r, &bits) in rows.iter().enumerate() {
            if y + r >= height { break; }
            for c in 0..8 { if x + c < width { pixels[(y + r) * stride + x + c] = if bits & (0x80 >> c) != 0 { fg } else { bg }; } }
        }
    };
    let chars: Vec<char> = (0x20u8..0x7F).map(|b| b as char).chain(['█', '░', 'é', '\u{2603}']).collect();
    for (k, &ch) in chars.iter().enumerate() {
        let rows = font16::glyph(ch);
        let (fg, bg) = (0x10_2030 + k as u32 * 0x01_0305, 0xC0_B0A0 ^ (k as u32 * 0x0F_0F0F));
        for (x, y) in [(0, 0), (29, 24), (13, 7)] {
            let mut want = vec![0xDEAD_BEEFu32; stride * height];
            let mut got = want.clone();
            by_pixel(&mut want, x, y, rows, fg, bg);
            let cell = unsafe { cellpaint::Pixels::at(got.as_mut_ptr(), width, height, stride) };
            assert!(cell.glyph(x, y, rows, fg, bg), "{:?} at ({}, {}) drawn", ch, x, y);
            assert!(got == want, "{:?} at ({}, {}): the same pixels, and none beside it", ch, x, y);
        }
    }
    // off the right or the bottom edge, even by a pixel: nothing drawn
    let mut pixels = vec![7u32; stride * height];
    let cell = unsafe { cellpaint::Pixels::at(pixels.as_mut_ptr(), width, height, stride) };
    for (x, y) in [(30, 0), (0, 25), (36, 39)] { assert!(!cell.glyph(x, y, font16::glyph('A'), 1, 2), "({}, {})", x, y); }
    assert!(pixels.iter().all(|&p| p == 7));
    // a row: the high bit leftmost
    assert_eq!(cellpaint::row(0b1000_0001, 9, 4), [9, 4, 4, 4, 4, 4, 4, 9]);
}

#[test]
fn a_minute_of_screen_sleep_holds_the_reef_and_wakes_without_time_debt() {
    use panel_sleep::{Change, Sleep};
    let mut sleep = Sleep::default();
    let mut settings = Config::phone_defaults().aquarium;
    settings.intelligence = true;
    let mut scene = aquarium::Aquarium::new(settings, 7, 90, 103).unwrap();
    scene.advance(250);
    scene.render();
    let snapshot = |s: &aquarium::Aquarium| (s.digest(), s.world().time(), s.frames, s.dropped_ms, s.brain.made, s.seed);
    let before = snapshot(&scene);
    assert!(before.4 > 0);
    let mut last = 250usize;
    let mut next = 250usize;
    let mut renders = 0;
    for t in (250..=60250).step_by(20) {
        let change = sleep.update(t, true, || if t == 350 { None } else { Some(t == 60250) });
        if t == 250 { assert_eq!(change, Change::Hold); }
        if t == 60250 {
            assert_eq!(change, Change::Resume);
            assert_eq!(renders, 0);
            assert_eq!(snapshot(&scene), before);
            last = t;
            next = t + 83;
        }
        if !sleep.held() {
            if t >= next { scene.advance((t-last) as u64); }
            scene.render();
            renders += 1;
        }
    }
    assert_eq!(renders, 1);
    assert_eq!(scene.world().time(), before.1);
    assert_eq!(scene.dropped_ms, before.3);
    assert_eq!(scene.advance(100), 2);
    scene.settings.paused = true;
    assert_eq!(sleep.update(60270, true, || panic!("too soon")), Change::Same);
    assert_eq!(sleep.update(60350, true, || Some(false)), Change::Hold);
    assert_eq!(sleep.update(60355, false, || panic!("a second monitor is visible")), Change::Resume);
    assert_eq!(scene.advance(100), 0);
}

#[test]
fn an_inputs_time_to_its_frame_a_minute_at_a_time() {
    use latency::{Latency, Pass, Samples, Stamps, KEPT, LATE_NS, SPAN_NS};
    // Nearest-rank percentiles of 1..=100 ms, and the worst; none without a time (205-APP-0193).
    let mut s = Samples::default();
    assert_eq!(s.percentile(50), None);
    for ms in (1..=100u64).rev() { s.add(ms * 1_000_000); }
    assert_eq!((s.percentile(50), s.percentile(95), s.percentile(100), s.percentile(0), s.worst()), (Some(50_000_000), Some(95_000_000), Some(100_000_000), Some(1_000_000), 100_000_000));
    // Bounded: a hundred thousand times hold at most KEPT, thinned evenly, the worst and the count exact.
    let mut s = Samples::default();
    for i in 0..100_000u64 { s.add(i); }
    assert!(s.held() <= KEPT && s.held() >= KEPT / 2, "{}", s.held());
    assert_eq!((s.seen(), s.worst()), (100_000, 99_999));
    let p50 = s.percentile(50).unwrap();
    assert!((49_000..=51_000).contains(&p50), "{}", p50);
    let p95 = s.percentile(95).unwrap();
    assert!((94_000..=96_000).contains(&p95), "{}", p95);
    // A single worst time among many short ones moves the worst, not the median.
    let mut s = Samples::default();
    for _ in 0..5000 { s.add(1_000_000); }
    s.add(80_000_000);
    assert_eq!((s.percentile(50), s.percentile(95), s.worst()), (Some(1_000_000), Some(1_000_000), 80_000_000));
    // The wait before a read: the time wm was awake since it last found no input; its sleep ends at an input.
    let mut st = Stamps::default();
    assert_eq!(st.waiting(5_000_000), 0);
    st.read(10_000_000);
    st.sleep(30_000_000);
    assert_eq!(st.waiting(45_000_000), 5_000_000);
    st.sleep(20_000_000);
    assert_eq!(st.waiting(45_000_000), 0);
    st.read(50_000_000);
    assert_eq!(st.waiting(62_000_000), 12_000_000);
    // A span's line: its passes, events and the most in one, each stage's p50/p95/worst in ms, those with a background frame.
    let mut l = Latency::new(1_000_000_000);
    assert_eq!(l.line(2_000_000_000), None);
    assert!(!l.due(1_000_000_000 + SPAN_NS - 1) && l.due(1_000_000_000 + SPAN_NS));
    l.add(Pass { waiting: 400_000, to_frame: 100_000, frame: 800_000, events: 1, background: false });
    l.add(Pass { waiting: 12_000_000, to_frame: 2_000_000, frame: 9_000_000, events: 9, background: true });
    assert_eq!(l.line(61_000_000_000).unwrap(), "2 PASSES WITH 10 EVENTS, AT MOST 9 IN ONE, IN 60.0 S; MS AS P50/P95/WORST: WAITING AT MOST 0.4/12.0/12.0, \
                                                TO ITS FRAME 0.1/2.0/2.0, ITS FRAME 0.8/9.0/9.0, IN ALL 1.3/23.0/23.0; 1 WITH A BACKGROUND FRAME IN OR JUST BEFORE THEM, \
                                                IN ALL 23.0/23.0/23.0; NO SLEEP ENDED OVER 10 MS LATE");
    // A sleep that ended past the time asked by more than LATE_NS counts, with the most past it; one ended early by an
    // input, or on time, does not.
    l.slept(30_000_000, 5_000_000);
    l.slept(30_000_000, 30_000_000 + LATE_NS);
    assert_eq!(l.late, 0);
    l.slept(5_000_000, 417_000_000);
    assert!(l.line(61_000_000_000).unwrap().ends_with("; 1 SLEEP ENDED OVER 10 MS LATE, AT MOST 412.0 MS"));
    l.slept(30_000_000, 95_500_000);
    assert_eq!((l.late, l.late_worst), (2, 412_000_000));
    assert!(l.line(61_000_000_000).unwrap().ends_with("; 2 SLEEPS ENDED OVER 10 MS LATE, AT MOST 412.0 MS"));
    assert_eq!(l.stage(3).seen(), 2);
    let mut l = Latency::new(0);
    l.add(Pass { waiting: 0, to_frame: 0, frame: 1_000_000, events: 3, background: false });
    assert!(l.line(1_500_000_000).unwrap().ends_with("IN ALL 1.0/1.0/1.0; NONE WITH A BACKGROUND FRAME IN OR JUST BEFORE THEM; NO SLEEP ENDED OVER 10 MS LATE"));
}

#[test]
fn a_pixel_windows_pointer_is_a_pixel_of_its_content() {
    // 205-KRN-0394: the content has 8 × 16 pixels a cell, shown over wm's cell as `blit` draws it.
    let inner = Rect::new(10, 3, 40, 15);
    assert_eq!(desk::content_pixel((10 * 8, 3 * 16), (8, 16), inner), (0, 0), "100 %: the content's first pixel");
    assert_eq!(desk::content_pixel((10 * 8 + 44, 3 * 16 + 56), (8, 16), inner), (44, 56));
    // 150 %: cells of 12 × 24; a pixel of the grid shows content pixel (x × 8 / 12, y × 16 / 24).
    assert_eq!(desk::content_pixel((10 * 12 + 67, 3 * 24 + 85), (12, 24), inner), (44, 56));
    assert_eq!(desk::content_pixel((10 * 12 + 66, 3 * 24 + 84), (12, 24), inner), (44, 56));
    assert_eq!(desk::content_pixel((10 * 12 + 65, 3 * 24 + 83), (12, 24), inner), (43, 55));
    // 200 %: two pixels of the grid a pixel of the content.
    assert_eq!(desk::content_pixel((10 * 16 + 89, 3 * 32 + 113), (16, 32), inner), (44, 56));
    // Outside its content (on its frame, or the grid beyond), the nearest pixel of it.
    assert_eq!(desk::content_pixel((0, 0), (12, 24), inner), (0, 0));
    assert_eq!(desk::content_pixel((5000, 5000), (12, 24), inner), (40 * 8 - 1, 15 * 16 - 1));
    assert_eq!(desk::content_pixel((10 * 8 + 3, 0), (8, 16), Rect::new(10, 3, 0, 0)), (0, 0), "no content: its corner");
}

#[test]
fn the_background_in_bands_and_the_pointer_between_them() {
    use bands::{bands, in_bands, meets, rows_per_band, Held, Step, BANDS, HELD};
    // 205-APP-0193: the rows in at most BANDS bands of two rows or more, each row once, in order.
    assert_eq!(rows_per_band(90), 6);
    assert_eq!((rows_per_band(10), rows_per_band(0)), (2, 2));
    for rows in [0usize, 1, 2, 7, 37, 90, 135, 300] {
        let all: Vec<(usize, usize)> = bands(rows, rows_per_band(rows)).collect();
        assert!(all.len() <= BANDS, "{} rows: {:?}", rows, all);
        assert_eq!(all.iter().flat_map(|&(a, b)| a..b).collect::<Vec<_>>(), (0..rows).collect::<Vec<_>>());
        assert!(all.iter().all(|&(a, b)| b > a));
    }
    assert_eq!(bands(7, 2).collect::<Vec<_>>(), vec![(0, 2), (2, 4), (4, 6), (6, 7)]);
    // A band meets the pointer's rows when they share one.
    assert!(meets(0, 96, 90, 20) && meets(96, 192, 90, 20) && !meets(112, 208, 90, 20) && !meets(0, 90, 90, 20) && !meets(0, 96, 10, 0));
    // A move during a long frame is drawn within one band: 15 bands of 4 ms, moves coming at 13 ms and 37 ms are drawn
    // at the next moment between bands; the frame's end would have been 60 ms.
    let (mut now, arrivals, mut drawn, mut steps) = (0u64, [13u64, 37], Vec::new(), Vec::new());
    in_bands(90, |step| {
        steps.push(step);
        match step {
            Step::Band(..) => now += 4,
            Step::Between => if let Some(&a) = arrivals.iter().find(|&&a| a <= now && !drawn.iter().any(|&(was, _)| was == a)) { drawn.push((a, now)); },
        }
    });
    assert_eq!(now, 60);
    assert_eq!(drawn, vec![(13, 16), (37, 40)]);
    assert!(drawn.iter().all(|&(a, at)| at - a <= 4));
    assert_eq!(steps.iter().filter(|s| matches!(s, Step::Between)).count(), 14);
    assert!(matches!(steps.first(), Some(Step::Band(0, 6))) && matches!(steps.last(), Some(Step::Band(84, 90))));
    // A burst read between bands is kept in order, a key's release and a button's included, and the next pass takes it
    // before anything newer.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum E { Move(i32), Press(u8), Release(u8), Down, Up, Wheel(i8) }
    let mut queue: std::collections::VecDeque<E> = [E::Move(1), E::Press(30), E::Release(30), E::Down, E::Move(2), E::Up, E::Wheel(-1)].into_iter().collect();
    let mut held = Held::default();
    let mut read = 0;
    in_bands(20, |step| if step == Step::Between && read == 0 { read = held.take(|| queue.pop_front()); });
    assert_eq!((read, held.len(), queue.len()), (7, 7, 0));
    queue.push_back(E::Move(3));
    let next_pass: Vec<E> = core::iter::from_fn(|| held.pop().or_else(|| queue.pop_front())).collect();
    assert_eq!(next_pass, vec![E::Move(1), E::Press(30), E::Release(30), E::Down, E::Move(2), E::Up, E::Wheel(-1), E::Move(3)]);
    // At most HELD are kept; the rest wait where they were.
    let mut many: std::collections::VecDeque<u32> = (0..HELD as u32 + 10).collect();
    let mut held = Held::default();
    assert_eq!(held.take(|| many.pop_front()), HELD);
    assert!(!held.room() && !held.push(0) && many.len() == 10 && held.pop() == Some(0));
    assert!(held.push(7) && held.len() == HELD);
}

// 100005-APP-0204: Settings on a phone at 200%: 45 × 51 cells upright, the pages' list above the page in two columns;
// 103 × 22 turned, beside it and shorter, the background page scrolling. Nothing is drawn outside the window, and the
// keys' line stays.
#[test]
fn settings_reflow_on_a_phone() {
    use settings::{layout, Outcome, Settings, LEAST, PAGES, ROWS};
    let config = background::Config::default();
    let upright = layout((45, 51));
    assert!(upright.stacked && upright.columns == 2, "{:?}", upright);
    assert!(upright.window.w == 45 && upright.window.h <= 51 - 3, "{:?}", upright.window);
    assert!(upright.page.w >= LEAST.0 - 4 && upright.page.h >= ROWS.len(), "{:?}", upright.page);
    assert_eq!(upright.help.h, 2);
    let turned = layout((103, 22));
    assert!(!turned.stacked && turned.window.w == 84 && turned.window.h == 19, "{:?}", turned);
    // Each of the background's pages fits it whole, the aquarium's too (100005-APP-0214); a short window scrolls them.
    let aquarium = background::Config { picture: background::Picture::Aquarium, ..config.clone() };
    for c in [&config, &aquarium] {
        for page in [settings::PICTURE, settings::TIME, settings::MOTION] { assert!(turned.rows_shown() >= settings::row_count(c, page), "page {}", page); }
    }
    assert_eq!(layout((160, 50)).window.h, 23, "a large screen as before");
    for (cols, rows) in [(45, 51), (103, 22), (40, 20)] {
        let l = layout((cols, rows));
        assert!(l.window.right() <= cols && l.window.bottom() <= rows && l.page.bottom() <= l.help.y && (!l.stacked || l.pages.bottom() < l.page.y), "{:?}", l);
        for page in 0..PAGES.len() {
            let mut s = Settings::new(&config, (cols, rows));
            let (px, py, _) = l.page_at(page);
            assert_eq!(s.click(px + 1, py, &config), Outcome::Stay);
            assert_eq!(s.page, page);
            let mut cells = vec![Cell::BLANK; cols * rows];
            let mut grid = Grid::new(&mut cells, cols, rows);
            s.draw(&mut grid, &DARK, &config);
            for y in 0..rows {
                for x in 0..cols {
                    assert!(l.window.contains(x, y) || grid.get(x, y).ch == ' ', "page {} at {}x{}: ({}, {}) drawn outside", page, cols, rows, x, y);
                }
            }
            let keys: String = (l.help.y..l.help.bottom()).flat_map(|y| (l.help.x..l.help.right()).map(move |x| (x, y))).map(|(x, y)| grid.get(x, y).ch).collect();
            assert!(keys.contains("Esc"), "page {} at {}x{}: {:?}", page, cols, rows, keys);
            let (px, py, _) = l.page_at(page);
            let name: String = (px..px + 15).map(|x| grid.get(x, py).ch).collect();
            assert!(name.trim() == PAGES[page] || PAGES[page].starts_with(name.trim()), "{:?}", name);
        }
    }
    // Upright: a tap on a page's name opens it, a tap on a row of the background page changes that row.
    let mut s = Settings::new(&config, (45, 51));
    let (px, py, _) = upright.page_at(settings::SCREEN);
    assert_eq!(s.click(px + 2, py, &config), Outcome::Stay);
    assert_eq!(s.page, settings::SCREEN);
    let mut s = Settings::new(&config, (45, 51));
    match s.click(upright.page.x + 5, upright.page.y + 1 + 2, &config) { Outcome::Changed(c) => assert_ne!(c.pattern, config.pattern), other => panic!("{:?}", other) }
    // A short window: the time page's last row is reached by scrolling and drawn.
    let short = layout((40, 20));
    let mut s = Settings::new(&config, (40, 20));
    let (px, py, _) = short.page_at(settings::TIME);
    s.click(px + 1, py, &config);
    s.on_pages = false;
    for _ in 0..ROWS.len() { s.key(key(KEY_DOWN), &config); }
    let mut cells = vec![Cell::BLANK; 40 * 20];
    let mut grid = Grid::new(&mut cells, 40, 20);
    s.draw(&mut grid, &DARK, &config);
    let page: Vec<String> = (short.page.y..short.page.bottom()).map(|y| (short.page.x..short.page.right()).map(|x| grid.get(x, y).ch).collect()).collect();
    assert!(page[0].contains("Kept in data/wm.conf:  ↑ more rows"), "{:?}", page[0]);
    assert!(page.iter().any(|line| line.starts_with(settings::row_name(&config, s.row))), "{:?}", page);
    // Scrolled half way, both arrows fit too.
    let mut s2 = Settings::new(&config, (40, 20));
    s2.click(px + 1, py, &config);
    s2.on_pages = false;
    for _ in 0..4 { s2.key(key(KEY_DOWN), &config); }
    s2.press(short.page.x + 2, short.page.y + 4);
    s2.release(short.page.x + 2, short.page.y + 2, &config);
    let mut cells = vec![Cell::BLANK; 40 * 20];
    let mut grid = Grid::new(&mut cells, 40, 20);
    s2.draw(&mut grid, &DARK, &config);
    let title: String = (short.page.x..short.page.right()).map(|x| grid.get(x, short.page.y).ch).collect();
    assert!(title.contains("↑↓ more rows"), "{:?}", title);
}

#[test]
fn the_list_of_programs_comes_into_an_open_launcher() {
    let (note, read) = (Item::note("Looking for programs…", "not yet"), menu::with_shell(catalogue(&programs(true))));
    let shell = || vec![read[0].clone(), note.clone()];
    let press = |wm: &mut Wm, x: usize, y: usize, down: bool| wm.pointer(x, y, down as u8, 0);
    // The launcher that shows the shell and the note takes the list; a finger on the note then lifts on nothing.
    let mut wm = Wm::new(160, 50);
    (wm.touch, wm.programs) = (true, shell());
    wm.open_launcher();
    press(&mut wm, 20, 13, true);
    assert!(wm.programs_read(&read));
    assert_eq!(wm.programs, read);
    assert_eq!(press(&mut wm, 20, 13, false), Action::Redraw);
    assert!(wm.status().contains("LAUNCHER=top "), "{}", wm.status());
    press(&mut wm, 20, 13, true);
    press(&mut wm, 20, 13, false);
    assert!(wm.status().contains("LAUNCHER=Files "), "{}", wm.status());
    // Another list does not move what is open: in a group, and at the top.
    let other = catalogue(&programs(false));
    assert!(!wm.programs_read(&other));
    wm.open_launcher();
    assert!(!wm.programs_read(&other) && wm.programs == read);
    wm.mode = Mode::Normal;
    assert!(wm.programs_read(&other) && wm.programs == other);
    // Nor one that has something else before the note.
    wm.programs = vec![Item::program("Other", "other"), note.clone()];
    wm.open_launcher();
    assert!(!wm.programs_read(&read));
    // What stands behind the note goes down.
    wm.programs = shell();
    wm.programs.push(Item::submenu("Backgrounds", vec![Item::program("Text", "text")]));
    wm.open_launcher();
    assert!(wm.programs_read(&read));
    // The menu takes it where it stays in its place, and not at the foot of the screen, where it would go up.
    for (y, taken) in [(1, true), (45, false)] {
        wm.programs = shell();
        wm.mode = Mode::Menu(menu::Menu::new(10, y));
        assert_eq!(wm.programs_read(&read), taken, "at row {}", y);
        assert_eq!(wm.programs.len(), if taken { read.len() } else { 2 });
    }
}

#[test]
fn the_touch_launcher() {
    use launcher::{icon, target, Launcher, Outcome, HOLD_MS};
    let root = menu::with_shell(catalogue(&programs(true)));
    // A target is about 7 mm whatever the text's scale: 72 pixels, 3 rows of 32 at 200 %, 5 of 16 at 100 %.
    let cell = scale::cell(200);
    assert_eq!(target(cell), (5, 3));
    assert_eq!(target(scale::cell(100)), (9, 5));
    // The POCO's 720 x 1650 at 200 %: 45 x 51 cells, the area between the bars; the icon at its bottom-left.
    let area = Rect::new(0, 1, 45, 49);
    let r = icon(area, cell);
    assert_eq!((r.x, r.y, r.w, r.h), (0, 47, 5, 3));
    let mut l = Launcher::new();
    let lay = l.layout(area, cell);
    assert!(lay.row == 3 && lay.back.is_none() && lay.list.y == 4, "{:?}", lay);
    let tap = |l: &mut Launcher, x: usize, y: usize, at: usize| { let lay = l.layout(area, cell); l.press(&root, &lay, x, y, at); l.release(&root, &lay, x, y, at + 80) };
    // A tap on a group enters it; inside, Back is there.
    assert_eq!(tap(&mut l, 10, 11, 0), Outcome::Stay);
    assert_eq!(l.title(&root), "Programs › System");
    assert!(l.layout(area, cell).back.is_some());
    // A tap on a program starts it, once.
    assert_eq!(tap(&mut l, 10, 8, 1000), Outcome::Run("top".into()));
    assert_eq!(l.release(&root, &l.layout(area, cell), 10, 8, 1100), Outcome::Stay);
    // A finger that wanders less than a cell of 16 pixels still taps.
    let lay = l.layout(area, cell);
    l.press(&root, &lay, 10, 8, 1200);
    l.drag(&root, &lay, 11, 8);
    assert_eq!(l.release(&root, &lay, 11, 8, 1300), Outcome::Run("top".into()));
    // Held still for HOLD_MS, a program is pinned and not started; the hold shows before the finger lifts.
    l.press(&root, &lay, 10, 11, 2000);
    assert!(!l.tick(&root, 2000 + HOLD_MS - 1));
    assert!(l.tick(&root, 2000 + HOLD_MS));
    assert_eq!(l.held(), Some(2));
    match l.release(&root, &lay, 10, 11, 2000 + HOLD_MS + 50) { Outcome::Pin(item) => assert_eq!(item.command.as_deref(), Some("console uptime")), other => panic!("{:?}", other) }
    // Without a tick between, the time held at the lift decides the same.
    l.press(&root, &lay, 10, 11, 3000);
    assert!(matches!(l.release(&root, &lay, 10, 11, 3000 + HOLD_MS), Outcome::Pin(_)));
    // A move ends the hold: neither pinned nor started.
    l.press(&root, &lay, 10, 11, 4000);
    l.drag(&root, &lay, 10, 12);
    assert!(!l.tick(&root, 4000 + HOLD_MS));
    assert_eq!(l.release(&root, &lay, 10, 12, 4000 + HOLD_MS), Outcome::Stay);
    // So does the screen turning.
    l.press(&root, &lay, 10, 11, 5000);
    l.cancel();
    assert_eq!(l.release(&root, &lay, 10, 11, 5000 + HOLD_MS), Outcome::Stay);
    // A group is never held: only a program is pinned.
    let mut top = Launcher::new();
    let tl = top.layout(area, cell);
    top.press(&root, &tl, 10, 8, 0);
    assert!(!top.tick(&root, HOLD_MS));
    // Back to the group above, where System is chosen; then the close button, and a tap off the launcher, close it.
    assert_eq!(tap(&mut l, 1, 2, 6000), Outcome::Stay);
    assert!(l.path.is_empty() && l.chosen == Some(2));
    assert_eq!(tap(&mut l, 42, 2, 7000), Outcome::Close);
    assert_eq!(tap(&mut l, 10, 0, 8000), Outcome::Close);
    // The shell's window is the first entry.
    assert_eq!(tap(&mut l, 10, 5, 9000), Outcome::Run("shell".into()));
    // Scrolling: five entries of three rows in a list of seven rows scroll by eight at most.
    let small = Rect::new(0, 1, 45, 10);
    let mut s = Launcher::new();
    let lay = s.layout(small, cell);
    assert_eq!((lay.list.h, s.most(&root, &lay)), (7, 8));
    s.press(&root, &lay, 10, 8, 0);
    s.drag(&root, &lay, 10, 4);
    assert_eq!(s.scroll, 4);
    assert_eq!(s.release(&root, &lay, 10, 4, 100), Outcome::Stay, "a drag starts nothing");
    s.press(&root, &lay, 10, 9, 200);
    s.drag(&root, &lay, 10, 0);
    assert_eq!(s.scroll, 8);
    s.release(&root, &lay, 10, 0, 300);
    assert_eq!(s.entry(&lay, 0), None, "Shell scrolled away");
    s.wheel(&root, &lay, -10);
    assert_eq!(s.scroll, 0);
    // The keys: Down chooses, Enter opens, Left goes back and closes at the top, Esc closes.
    let mut k = Launcher::new();
    assert_eq!(k.key(&root, &lay, key(KEY_DOWN)), Outcome::Stay);
    assert_eq!(k.key(&root, &lay, key(KEY_DOWN)), Outcome::Stay);
    assert_eq!(k.chosen, Some(1));
    assert_eq!(k.key(&root, &lay, key(KEY_ENTER)), Outcome::Stay);
    assert_eq!(k.title(&root), "Programs › Files");
    assert_eq!(k.key(&root, &lay, key(KEY_ENTER)), Outcome::Stay, "nothing chosen inside yet");
    assert_eq!(k.key(&root, &lay, key(KEY_DOWN)), Outcome::Stay);
    assert_eq!(k.key(&root, &lay, key(KEY_ENTER)), Outcome::Run("fm".into()));
    assert_eq!(k.key(&root, &lay, key(KEY_LEFT)), Outcome::Stay);
    assert_eq!((k.path.len(), k.chosen), (0, Some(1)));
    assert_eq!(k.key(&root, &lay, key(KEY_LEFT)), Outcome::Close);
    assert_eq!(k.key(&root, &lay, key(KEY_ESC)), Outcome::Close);
    // Drawn: the title, the entries and the close button in their places.
    let mut cells = vec![Cell::BLANK; 45 * 51];
    let mut grid = Grid::new(&mut cells, 45, 51);
    let mut d = Launcher::new();
    let lay = d.layout(area, cell);
    d.draw(&root, &lay, &mut grid);
    let row = |grid: &Grid, y: usize| (0..45).map(|x| grid.get(x, y).ch).collect::<String>();
    assert!(row(&grid, 2).contains("Programs") && row(&grid, 2).contains('×'), "{}", row(&grid, 2));
    assert!(row(&grid, 5).contains("Shell") && row(&grid, 8).contains("Files") && row(&grid, 8).contains('›'), "{}", row(&grid, 8));
    assert!(row(&grid, 6).contains('─'));
    tap(&mut d, 10, 11, 0);
    let lay = d.layout(area, cell);
    d.draw(&root, &lay, &mut grid);
    assert!(row(&grid, 2).contains("‹ Back") && row(&grid, 2).contains("Programs › System"), "{}", row(&grid, 2));
}

#[test]
fn shortcuts_kept_found_and_said() {
    use shortcuts::{find, format, parse, pin, said, Shortcut, MOST};
    let sc = |label: &str, command: &str| Shortcut { label: label.to_string(), command: command.to_string() };
    // The kept line read back, and what it refuses.
    let list = vec![sc("fm", "fm"), sc("top", "console top"), sc("clock --text", "clock --text")];
    assert_eq!(format(&list), "fm: fm, top: console top, clock --text: clock --text");
    assert_eq!(parse(&format(&list)), Ok(list.clone()));
    assert_eq!(parse("none"), Ok(vec![]));
    assert_eq!(format(&[]), "none");
    assert!(parse("fm fm").is_err() && parse("fm: fm, top: fm").is_err() && parse("x: y=z").is_err() && parse(": fm").is_err());
    let many = (0..=MOST).map(|i| format!("p{i}: p{i}")).collect::<Vec<_>>().join(", ");
    assert!(parse(&many).is_err());
    // In wm.conf with touch mode, through the whole file.
    let config = background::Config { touch: launcher::Touch::On, shortcuts: list.clone(), ..background::Config::default() };
    let (back, problems) = background::Config::parse(&config.format());
    assert!(problems.is_empty(), "{:?}", problems);
    assert_eq!(back, config);
    let (_, problems) = background::Config::parse("touch = sometimes\nshortcuts = fm\n");
    assert_eq!(problems.len(), 2, "{:?}", problems);
    // Touch mode's auto: on when the panel stands upright, as the POCO's 720 x 1650 does.
    use launcher::{touch_on, Touch};
    assert!(touch_on(Touch::Auto, (720, 1650)) && !touch_on(Touch::Auto, (1280, 800)));
    assert!(touch_on(Touch::On, (1280, 800)) && !touch_on(Touch::Off, (720, 1650)));
    // Found again in the catalogue as it is now: a program in another group keeps its shortcut, one whose command changed
    // is found by its name, a missing one is not found.
    let root = menu::with_shell(catalogue(&programs(true)));
    assert_eq!(find(&root, &sc("uptime", "console uptime")).and_then(|i| i.command.clone()), Some("console uptime".into()));
    assert_eq!(find(&root, &sc("top", "console top")).and_then(|i| i.command.clone()), Some("top".into()));
    assert!(find(&root, &sc("gone", "gone")).is_none());
    // No duplicate, and no group.
    let mut kept = Vec::new();
    let uptime = Item::program("uptime", "console uptime");
    assert_eq!(pin(&mut kept, &uptime), Ok(()));
    assert_eq!(pin(&mut kept, &uptime), Err("uptime is on the desk already".into()));
    assert!(pin(&mut kept, &root[1]).is_err());
    assert!(pin(&mut kept, &Item::program("a,b", "a,b")).is_err());
    assert_eq!(kept.len(), 1);
    // Where data/wm.conf cannot be written, the status line says once that they last for this session.
    let mut warned = false;
    assert_eq!(said("fm is on the desk", true, &mut warned), "fm is on the desk");
    assert!(said("fm is on the desk", false, &mut warned).contains("for this session only"));
    assert_eq!(said("top is on the desk", false, &mut warned), "top is on the desk");
}

#[test]
fn a_program_pinned_started_and_removed_by_touch() {
    use launcher::HOLD_MS;
    // The POCO's 720 x 1650 at 200 %, touch mode on.
    let mut wm = Wm::new(45, 51);
    (wm.scale, wm.touch) = (200, true);
    wm.programs = menu::with_shell(catalogue(&programs(true)));
    assert_eq!(wm.icon().map(|r| (r.x, r.y, r.w, r.h)), Some((0, 47, 5, 3)));
    let tap = |wm: &mut Wm, x: usize, y: usize| { wm.pointer(x, y, 1, 0); wm.pointer(x, y, 0, 0) };
    // The icon opens the launcher; a tap on System enters it.
    tap(&mut wm, 1, 48);
    assert!(matches!(wm.mode, Mode::Launcher(_)), "{}", wm.status());
    assert!(wm.status().contains("LAUNCHER=top SCROLL=0") && wm.status().contains("TOUCH=ON"), "{}", wm.status());
    wm.now = 100;
    tap(&mut wm, 10, 11);
    assert!(wm.status().contains("LAUNCHER=System SCROLL=0"), "{}", wm.status());
    // Holding uptime pins it: the launcher closes on the desk, which shows the new shortcut.
    wm.now = 200;
    wm.pointer(10, 11, 1, 0);
    wm.now = 200 + HOLD_MS;
    assert!(wm.tick());
    match wm.pointer(10, 11, 0, 0) {
        Action::Pinned(config, line) => { assert_eq!(shortcuts::format(&config.shortcuts), "uptime: console uptime"); assert!(line.starts_with("uptime is on the desk"), "{}", line); }
        other => panic!("{:?}", other),
    }
    assert!(matches!(wm.mode, Mode::Normal) && wm.status().contains("SHORTCUTS=uptime"), "{}", wm.status());
    let tile = wm.tiles()[0];
    assert_eq!((tile.x, tile.y, tile.h), (1, 2, 3));
    let mut cells = vec![Cell::BLANK; 45 * 51];
    let mut grid = Grid::new(&mut cells, 45, 51);
    wm.draw(&mut grid, &DARK, &mut |_, _, _| None, None);
    let row = |grid: &Grid, y: usize| (0..45).map(|x| grid.get(x, y).ch).collect::<String>();
    assert!(row(&grid, 3).contains("uptime") && row(&grid, 48).contains('≡'), "{}\n{}", row(&grid, 3), row(&grid, 48));
    // A tap on the shortcut starts the program, once.
    wm.now = 1000;
    assert_eq!(tap(&mut wm, tile.x + 1, tile.y + 1), Action::Run("console uptime".into()));
    assert_eq!(wm.pointer(tile.x + 1, tile.y + 1, 0, 0), Action::Redraw);
    // A window over the shortcut hides it from the finger.
    wm.desk.add(text(1, "fm"));
    wm.desk.place(1, Rect::new(0, 1, 30, 20));
    wm.now = 1100;
    assert!(!matches!(tap(&mut wm, tile.x + 1, tile.y + 1), Action::Run(_)));
    wm.desk.remove(1);
    // Pinned again: no duplicate, the status line says why.
    tap(&mut wm, 1, 48);
    wm.now = 2000;
    tap(&mut wm, 10, 11);
    wm.pointer(10, 11, 1, 0);
    wm.now = 2000 + HOLD_MS;
    assert_eq!(wm.pointer(10, 11, 0, 0), Action::Redraw);
    assert_eq!(wm.notice.as_deref(), Some("uptime is on the desk already"));
    wm.key(key(KEY_ESC));
    assert!(matches!(wm.mode, Mode::Normal));
    // A finger moving off the shortcut lets it go: nothing starts and nothing is offered.
    wm.now = 3000;
    wm.pointer(tile.x + 1, tile.y + 1, 1, 0);
    wm.pointer(tile.x + 1, tile.y + 4, 1, 0);
    wm.now = 3000 + HOLD_MS;
    assert!(!wm.tick());
    assert_eq!(wm.pointer(tile.x + 1, tile.y + 4, 0, 0), Action::Redraw);
    assert!(matches!(wm.mode, Mode::Normal));
    // Holding the shortcut offers to remove it; Keep, then Remove.
    let hold = |wm: &mut Wm, at: usize| { wm.now = at; wm.pointer(tile.x + 1, tile.y + 1, 1, 0); wm.now = at + HOLD_MS; assert!(wm.tick()); wm.pointer(tile.x + 1, tile.y + 1, 0, 0) };
    hold(&mut wm, 4000);
    assert!(matches!(wm.mode, Mode::Unpin { index: 0, selected: 1 }) && wm.status().contains("UNPIN=uptime"), "{}", wm.status());
    let (_, remove, keep) = shortcuts::offer_rects(wm.launcher_area(), wm.cell());
    assert_eq!(tap(&mut wm, keep.x + 1, keep.y + 1), Action::Redraw);
    assert!(matches!(wm.mode, Mode::Normal) && wm.background.shortcuts.len() == 1);
    hold(&mut wm, 5000);
    // The offer answers the press, as Settings' buttons do; the lift that follows does nothing more.
    match wm.pointer(remove.x + 1, remove.y + 1, 1, 0) {
        Action::Pinned(config, line) => { assert!(config.shortcuts.is_empty()); assert_eq!(line, "uptime is off the desk"); }
        other => panic!("{:?}", other),
    }
    assert_eq!(wm.pointer(remove.x + 1, remove.y + 1, 0, 0), Action::Redraw);
    assert!(!wm.status().contains("SHORTCUTS"));
    // The keys answer the offer too: Enter on the chosen Keep.
    wm.background.shortcuts = vec![shortcuts::Shortcut { label: "gone".into(), command: "gone".into() }];
    hold(&mut wm, 6000);
    assert_eq!(wm.key(key(KEY_ENTER)), Action::Redraw);
    assert_eq!(wm.background.shortcuts.len(), 1);
    // A missing program's shortcut says why it does not start.
    wm.now = 7000;
    assert_eq!(tap(&mut wm, tile.x + 1, tile.y + 1), Action::Redraw);
    assert_eq!(wm.notice.as_deref(), Some("gone is not among the programs now: hold its shortcut to remove it"));
    // A turn of the screen while a finger holds a program in the launcher forgets the press.
    tap(&mut wm, 1, 48);
    wm.now = 8000;
    wm.pointer(10, 5, 1, 0);
    wm.relayout(screens::layout((103, 22), &[]), 200);
    wm.now = 8000 + HOLD_MS;
    assert!(!wm.tick());
    // Without touch mode there is no icon, and a tap there is the desk's.
    wm.mode = Mode::Normal;
    wm.touch = false;
    assert!(wm.icon().is_none());
}

#[test]
fn a_value_steps_down_and_up_on_its_arrows_and_by_a_swipe_along_its_row() {
    // 100005-APP-0208: a click on a value's `<` steps it down and on its `>` up, a cell beside each too; elsewhere on
    // the row as before. A swipe along the row of SWIPE cells or more steps the value of the row where it began, down to
    // the left and up to the right; a shorter move is a click where it went down; a move up or down does nothing.
    use background::{Config, Picture};
    use settings::{Outcome, Settings, SWIPE};
    let config = Config::default();
    let mut s = Settings::new(&config, (160, 50));
    s.on_pages = false;
    let page = s.layout().page;
    // Contrast, row 4, the fourth on the picture's page: `< 20% >`, its `<` 12 cells into the row and its `>` 6 cells
    // after that.
    let (v, y) = (page.x + 12, page.y + 1 + 3);
    let contrast = |o: Outcome| match o { Outcome::Changed(c) => c.contrast, other => panic!("{:?}", other) };
    for (at, want) in [(v - 1, 15), (v, 15), (v + 1, 15), (v + 3, 25), (v + 5, 25), (v + 6, 25), (v + 7, 25), (v + 20, 25)] {
        assert_eq!(contrast(s.click(at, y, &config)), want, "a click {} cells into the value", at as i64 - v as i64);
        assert_eq!(s.row, 4);
    }
    // At its end it stays, and says so.
    let lowest = Config { contrast: 0, ..config.clone() };
    assert_eq!(s.click(v, y, &lowest), Outcome::Stay);
    assert!(s.message.as_deref().is_some_and(|m| m.contains("at its lowest already")), "{:?}", s.message);
    // Swipes.
    s.press(v + 8, y);
    assert_eq!(contrast(s.release(v + 8 + SWIPE, y, &config)), 25, "to the right: up");
    s.press(v + 20, y);
    assert_eq!(contrast(s.release(v + 20 - SWIPE, y + 1, &config)), 15, "to the left: down, the row where it began");
    s.press(v, y);
    assert_eq!(contrast(s.release(v + SWIPE - 1, y, &config)), 15, "a shorter move: a click on the `<` where it went down");
    s.press(v + 8, y);
    assert_eq!(s.release(v + 8 + SWIPE, y + 3, &config), Outcome::Stay, "more up or down than across: nothing");
    assert_eq!(s.release(v, y, &config), Outcome::Stay, "no press: nothing");
    // A swipe on the file's row or outside the window changes nothing and closes nothing.
    s.press(v, page.y + 2);
    assert_eq!(s.release(v + SWIPE, page.y + 2, &config), Outcome::Stay);
    s.press(0, 0);
    assert_eq!(s.release(SWIPE, 0, &config), Outcome::Stay);
    // The aquarium's rows on its motion's page: the arrows do what ← and → do, its motion's row (the file's elsewhere)
    // and Steering's too.
    let aquarium = Config { picture: Picture::Aquarium, ..config.clone() };
    for row in [1, settings::STEER_ROW] {
        let mut s = Settings::new(&aquarium, (160, 50));
        s.page = settings::MOTION;
        s.on_pages = false;
        s.row = row;
        let place = settings::page_rows(&aquarium, settings::MOTION).iter().position(|&r| r == row).unwrap();
        let y = page.y + 1 + place - settings::first_row_in(&aquarium, settings::MOTION, row, s.layout().rows_shown());
        let close = s.rows(&aquarium)[row].1.chars().position(|c| c == '>').unwrap();
        let (left, right) = (s.click(v, y, &aquarium), s.click(v + close, y, &aquarium));
        assert_eq!(s.row, row);
        assert_ne!(left, right, "row {}", row);
        assert_eq!(left, s.key(key(KEY_LEFT), &aquarium), "row {}: < as ←", row);
        assert_eq!(right, s.key(key(KEY_RIGHT), &aquarium), "row {}: > as →", row);
        s.press(v + close + 2, y);
        assert_eq!(s.release(v + close + 2 + SWIPE, y, &aquarium), right, "row {}: a swipe to the right as →", row);
        s.press(v + close + 2, y);
        assert_eq!(s.release(v + close + 2 - SWIPE, y, &aquarium), left, "row {}: a swipe to the left as ←", row);
    }
    // The date page: a field's arrows and a swipe along it step it around its ends; on the button, a swipe sets nothing.
    let mut s = Settings::new(&config, (160, 50));
    let (px, py, _) = s.layout().page_at(settings::DATE);
    s.click(px + 2, py, &config);
    let row = |r: usize| page.y + 1 + r;
    assert_eq!(s.click(v + 7, row(0), &config), Outcome::Stay);
    assert_eq!((s.fields[0], s.clock_row, s.edited), (2027, 0, true), "the year's >");
    s.click(v - 1, row(0), &config);
    assert_eq!(s.fields[0], 2026, "the year's <");
    s.press(v + 10, row(1));
    s.release(v + 10 - SWIPE, row(1), &config);
    assert_eq!(s.fields[1], 12, "the month swiped left, around from January");
    s.press(v, row(7));
    assert_eq!(s.release(v + SWIPE, row(7), &config), Outcome::Stay, "no clock set by a swipe");
}

#[test]
fn a_finger_reaches_steering_from_picture_and_returns_without_editing_other_rows() {
    use background::{Config, Picture};
    use settings::{page_rows, Outcome, Settings, MOTION, STEER_ROW, SWIPE};
    for screen in [(45, 51), (103, 22), (40, 20), (90, 103), (206, 45)] {
        let config = Config { picture: Picture::Aquarium, ..Config::default() };
        let mut s = Settings::new(&config, screen);
        let layout = s.layout();
        let (shown, page) = (layout.rows_shown(), layout.page);
        let (x, top, bottom) = (page.x + 12, page.y + 1, page.y + shown);
        // Steering is on the motion's page (100005-APP-0214), opened by a tap on its name.
        let (px, py, _) = layout.page_at(MOTION);
        s.press(px + 1, py);
        assert_eq!(s.release(px + 1, py, &config), Outcome::Stay);
        assert_eq!((s.page, s.row, s.on_pages), (MOTION, 1, true), "{:?}", screen);
        let (rows, place) = (page_rows(&config, MOTION).len(), page_rows(&config, MOTION).iter().position(|&r| r == STEER_ROW).unwrap());
        assert!(shown >= 3);
        s.press(x, page.y);
        assert_eq!(s.release(x, 0, &config), Outcome::Stay);
        assert_eq!((s.row, s.first_shown(&config, shown)), (1, 0), "the title does not scroll");
        for _ in 0..rows {
            if s.first_shown(&config, shown) + shown > place { break; }
            s.press(x, bottom);
            assert_eq!(s.release(x + 1, top, &config), Outcome::Stay);
        }
        // 100005-APP-0211: the rows scroll and the selection stays where it was, the pages keeping the keys.
        let first = s.first_shown(&config, shown);
        assert!(first <= place && place < first + shown, "{:?}", screen);
        assert!(s.row == 1 && s.on_pages);
        let y = top + place - first;
        s.press(x, y);
        let Outcome::Changed(next) = s.release(x + SWIPE, y, &config) else { panic!("forward") };
        assert_eq!(next.aquarium.steer, aquarium::Steering::Forward);
        s.press(x + SWIPE, y);
        assert_eq!(s.release(x, y, &next), Outcome::Changed(config.clone()));
        for _ in 0..rows {
            if s.first_shown(&config, shown) == 0 { break; }
            s.press(x, top);
            assert_eq!(s.release(x, bottom, &config), Outcome::Stay);
        }
        assert_eq!((s.first_shown(&config, shown), s.row), (0, STEER_ROW), "Motion shown again, Steering still chosen");
    }
}

#[test]
fn settings_take_a_swipe_from_the_desk_when_the_finger_comes_up() {
    // 100005-APP-0208: wm gives Settings the press and the release; the press alone changes nothing.
    let mut wm = Wm::new(160, 50);
    wm.key(alt_char('s'));
    wm.key(key(KEY_RIGHT));
    let Mode::Settings(s) = &wm.mode else { panic!() };
    let page = s.layout().page;
    let (v, y) = (page.x + 12, page.y + 1 + 3);
    let contrast = wm.background.contrast;
    assert_eq!(wm.pointer(v + 9, y, 1, 0), Action::Redraw);
    assert_eq!(wm.pointer(v + 11, y, 1, 0), Action::Redraw);
    assert_eq!(wm.background.contrast, contrast, "nothing while it is down");
    match wm.pointer(v + 9 + settings::SWIPE, y, 0, 0) { Action::Settings(c) => assert_eq!(c.contrast, contrast + 5), other => panic!("{:?}", other) }
    wm.pointer(v, y, 1, 0);
    match wm.pointer(v, y, 0, 0) { Action::Settings(c) => assert_eq!(c.contrast, contrast), other => panic!("{:?}", other) }
    assert!(wm.status().starts_with("MODE=SETTINGS"), "{}", wm.status());
}

#[test]
fn the_background_rows_reach_steering_by_a_finger() {
    // 100005-APP-0211: a vertical swipe on the background rows scrolls them, the rows following the finger, and changes
    // and chooses nothing; at the far end a swipe along Steering and its arrows step it; back at the top the first row is
    // tapped; a key brings the chosen row back into sight. Steering is on the motion's page (100005-APP-0214), opened by
    // a tap on its name; where the page's rows all fit, it is there at once.
    use settings::{row_count, Outcome, Settings, HORIZON_ROW, MOTION, STEER_ROW, TIME};
    fn draw(wm: &mut Wm) -> Vec<String> {
        let (w, h) = (wm.desk.cols, wm.desk.rows);
        let mut cells = vec![Cell::BLANK; w * h];
        let mut grid = Grid::new(&mut cells, w, h);
        wm.draw(&mut grid, &DARK, &mut |_: u32, _: usize, _: usize| None, None);
        (0..h).map(|y| (0..w).map(|x| grid.get(x, y).ch).collect()).collect()
    }
    fn row_at(wm: &mut Wm, page: Rect, shown: usize, name: &str) -> Option<usize> {
        let lines = draw(wm);
        (page.y + 1..=page.y + shown).find(|&y| lines[y].chars().skip(page.x).collect::<String>().starts_with(name))
    }
    fn swipe(wm: &mut Wm, x: usize, from: usize, to: usize) -> Action {
        assert_eq!(wm.pointer(x, from, 1, 0), Action::Redraw);
        wm.pointer(x, to, 0, 0)
    }
    // A phone upright and turned at 200 %, a short window, upright and turned at 100 %, and a desktop.
    let mut scrolled_somewhere = false;
    for (w, h, touch) in [(45, 51, true), (103, 22, true), (40, 20, true), (90, 103, true), (206, 45, true), (160, 50, false)] {
        let mut wm = Wm::new(w, h);
        wm.touch = touch;
        wm.background.picture = Picture::Aquarium;
        let config = wm.background.clone();
        wm.key(alt_char('s'));
        let Mode::Settings(s) = &wm.mode else { panic!() };
        let (layout, shown) = (s.layout(), s.layout().rows_shown());
        let page = layout.page;
        let (px, py, _) = layout.page_at(MOTION);
        assert_eq!(swipe(&mut wm, px + 1, py, py), Action::Redraw, "{}x{}: the motion's page tapped", w, h);
        let Mode::Settings(s) = &wm.mode else { panic!() };
        assert_eq!((s.page, s.row, s.on_pages), (MOTION, 1, true), "{}x{}", w, h);
        let rows = row_count(&config, MOTION);
        let x = page.x + 2;
        assert_eq!(row_at(&mut wm, page, shown, "Motion"), Some(page.y + 1), "{}x{}", w, h);
        if shown < rows {
            scrolled_somewhere = true;
            assert_eq!(row_at(&mut wm, page, shown, "Steering"), None, "{}x{}", w, h);
            // Up the screen to the end, by swipes of two rows or more; nothing changes and nothing is chosen.
            let mut swipes = 0;
            while row_at(&mut wm, page, shown, "Horizon").is_none() {
                let from = page.y + shown;
                assert_eq!(swipe(&mut wm, x, from, from - (shown - 1).max(2)), Action::Redraw, "{}x{}", w, h);
                swipes += 1;
                assert!(swipes <= rows, "{}x{}: Horizon not reached", w, h);
            }
            assert_eq!(wm.background, config, "{}x{}: scrolling changed a setting", w, h);
            let Mode::Settings(s) = &wm.mode else { panic!() };
            assert!((s.row, s.on_pages) == (1, true), "{}x{}: scrolling chose a row", w, h);
            assert_eq!(s.first_shown(&config, shown), rows - shown, "{}x{}: Horizon is the last row", w, h);
            let lines = draw(&mut wm);
            assert!(lines[page.y].contains('↑') && !lines[page.y].contains('↓'), "{}x{}: the title says more rows are above: {}", w, h, lines[page.y]);
            // Further up it stays at the end.
            swipe(&mut wm, x, page.y + shown, page.y + 1);
            assert_eq!(row_at(&mut wm, page, shown, "Horizon"), Some(page.y + shown), "{}x{}: the last row at the page's foot", w, h);
        }
        let place = settings::page_rows(&config, MOTION).iter().position(|&r| r == STEER_ROW).unwrap();
        assert_eq!(settings::page_rows(&config, MOTION).last(), Some(&HORIZON_ROW));
        let y = row_at(&mut wm, page, shown, "Steering").unwrap_or_else(|| panic!("{}x{}: no Steering", w, h));
        assert_eq!(y, page.y + 1 + place - rows.saturating_sub(shown), "{}x{}", w, h);
        // Steering stepped both ways: along it, then by its arrows; the rows stay where they are.
        let v = page.x + 12;
        let steer = |c: &Config| c.aquarium.steer;
        let before = steer(&config);
        wm.pointer(v + 6, y, 1, 0);
        let Action::Settings(right) = wm.pointer(v + 6 + settings::SWIPE, y, 0, 0) else { panic!("{}x{}: a swipe to the right", w, h) };
        assert_ne!(steer(&right), before, "{}x{}", w, h);
        wm.pointer(v + 6 + settings::SWIPE, y, 1, 0);
        let Action::Settings(left) = wm.pointer(v + 6, y, 0, 0) else { panic!("{}x{}: a swipe to the left", w, h) };
        assert_eq!(steer(&left), before, "{}x{}: back", w, h);
        let line = draw(&mut wm)[y].clone();
        let close = line.chars().skip(v).position(|c| c == '>').unwrap();
        for (at, what) in [(v, "<"), (v + close, ">")] {
            wm.pointer(at, y, 1, 0);
            let Action::Settings(c) = wm.pointer(at, y, 0, 0) else { panic!("{}x{}: {}", w, h, what) };
            assert_ne!(steer(&c), steer(&left), "{}x{}: {}", w, h, what);
            wm.pointer(if at == v { v + close } else { v }, y, 1, 0);
            let Action::Settings(c) = wm.pointer(if at == v { v + close } else { v }, y, 0, 0) else { panic!() };
            assert_eq!(steer(&c), before, "{}x{}: {} undone", w, h, what);
        }
        assert_eq!(row_at(&mut wm, page, shown, "Steering"), Some(y), "{}x{}: stepping kept the rows", w, h);
        let Mode::Settings(s) = &wm.mode else { panic!() };
        assert_eq!(s.row, STEER_ROW);
        // Down the screen back to the top, then the first row, the motion's, tapped on its arrow.
        let mut swipes = 0;
        while row_at(&mut wm, page, shown, "Motion").is_none() {
            swipe(&mut wm, x, page.y + 1, page.y + 1 + (shown - 1).max(2));
            swipes += 1;
            assert!(swipes <= rows, "{}x{}: the first row not reached", w, h);
        }
        assert_eq!(row_at(&mut wm, page, shown, "Motion"), Some(page.y + 1), "{}x{}", w, h);
        assert_eq!(wm.background.aquarium.steer, before);
        assert_eq!(draw(&mut wm)[page.y].contains('↓'), shown < rows, "{}x{}: more rows below", w, h);
        wm.pointer(v, page.y + 1, 1, 0);
        let Action::Settings(c) = wm.pointer(v, page.y + 1, 0, 0) else { panic!("{}x{}: the motion's <", w, h) };
        assert_ne!(c.aquarium.motion, config.aquarium.motion, "{}x{}", w, h);
        let Mode::Settings(s) = &wm.mode else { panic!() };
        assert_eq!((s.row, s.on_pages), (1, false), "{}x{}", w, h);
    }
    assert!(scrolled_somewhere, "a screen where the motion's rows do not all fit");
    // A swipe begun off the rows scrolls nothing; a key brings the chosen row back into sight. The time's page on a short
    // window: more rows than fit.
    let aquarium = Config { picture: Picture::Aquarium, ..Config::default() };
    let mut s = Settings::new(&aquarium, (40, 20));
    let (layout, shown) = (s.layout(), s.layout().rows_shown());
    let (page, x) = (layout.page, layout.page.x + 2);
    let (px, py, _) = layout.page_at(TIME);
    s.click(px + 1, py, &aquarium);
    assert_eq!(s.page, TIME);
    assert!(row_count(&aquarium, TIME) >= shown + 5, "{} rows shown", shown);
    s.press(x, page.y + shown);
    assert_eq!(s.release(x, page.y + 1, &aquarium), Outcome::Stay);
    assert_eq!(s.first_shown(&aquarium, shown), (shown - 1).min(row_count(&aquarium, TIME) - shown), "as far as the finger went, to the end");
    s.press(x, page.y + 1);
    s.release(x, page.y + shown, &aquarium);
    s.press(x, page.y + 5);
    s.release(x, page.y + 2, &aquarium);
    let scrolled = s.first_shown(&aquarium, shown);
    assert_eq!(scrolled, 3, "back at the top, then three rows");
    s.press(x, layout.window.y);
    s.release(x, layout.window.y + 4, &aquarium);
    assert_eq!(s.first_shown(&aquarium, shown), scrolled, "a swipe on the frame");
    s.press(x, page.y);
    s.release(x, page.y + 4, &aquarium);
    assert_eq!(s.first_shown(&aquarium, shown), scrolled, "a swipe on the page's title");
    s.press(x, page.y + 4);
    s.release(x + 1, page.y + 2, &aquarium);
    assert_eq!(s.first_shown(&aquarium, shown), scrolled + 2, "a short swipe, a little across");
    s.press(x, page.y + 2);
    s.release(x + 3, page.y + 4, &aquarium);
    assert_eq!(s.first_shown(&aquarium, shown), scrolled + 2, "more across than up or down: nothing");
    s.key(key(KEY_DOWN), &aquarium);
    assert_eq!(s.first_shown(&aquarium, shown), 0, "Down from the pages chooses the first row and shows it");
    // Rows that all fit do not scroll.
    let plain = Config::default();
    let mut s = Settings::new(&plain, (160, 50));
    let (page, shown) = (s.layout().page, s.layout().rows_shown());
    assert!(shown >= row_count(&plain, TIME));
    let (px, py, _) = s.layout().page_at(TIME);
    s.click(px + 1, py, &plain);
    s.press(page.x + 2, page.y + shown);
    s.release(page.x + 2, page.y + 1, &plain);
    assert_eq!(s.first_shown(&plain, shown), 0);
}

#[test]
fn the_run_dialog_closes_by_its_buttons_its_cross_and_a_press_outside_it() {
    // 100005-APP-0209: a phone has no Esc: Cancel, the × on its frame and a press outside the Run dialog close it; Run
    // starts what was typed, as Enter does; a press elsewhere on it leaves it open.
    let mut wm = Wm::new(160, 50);
    let (frame, run, cancel, close) = desk::run_rects(160, 50);
    wm.key(alt_char('r'));
    let lines = draw_wm(&mut wm);
    assert!(lines[run.y].contains("[ Run ]  [ Cancel ]"), "{}", lines[run.y]);
    assert_eq!(lines[run.y].chars().skip(run.x).take(run.w).collect::<String>(), "[ Run ]");
    assert_eq!(lines[cancel.y].chars().skip(cancel.x).take(cancel.w).collect::<String>(), "[ Cancel ]");
    assert_eq!(lines[close.y].chars().skip(close.x).take(close.w).collect::<String>(), " × ");
    assert!(lines[frame.y].contains("Run in a window") && lines[frame.y + 1].contains("Program and arguments"), "{:?}", &lines[frame.y..frame.bottom()]);
    assert!(lines[49].contains("Esc, Cancel, × or a tap elsewhere: close"), "{}", lines[49]);
    for (x, y, what) in [(cancel.x, cancel.y, "Cancel"), (cancel.right() - 1, cancel.y, "Cancel's end"), (close.x + 1, close.y, "the ×"),
                         (frame.x - 1, frame.y + 2, "left of it"), (frame.x + 3, frame.bottom(), "under it")] {
        if !matches!(wm.mode, Mode::Run(_)) { wm.key(alt_char('r')); }
        assert!(wm.status().starts_with("MODE=RUN"), "{}", wm.status());
        assert_eq!(wm.pointer(x, y, 1, 0), Action::Redraw);
        wm.pointer(x, y, 0, 0);
        assert!(wm.status().starts_with("MODE=NORMAL"), "{}: {}", what, wm.status());
    }
    // A press on the line or the frame's title leaves it, with what was typed.
    wm.key(alt_char('r'));
    for ch in "clock".chars() { wm.key(chr(ch)); }
    for (x, y) in [(frame.x + 5, frame.y + 2), (frame.x + 20, frame.y), (run.x - 1, run.y)] {
        wm.pointer(x, y, 1, 0);
        wm.pointer(x, y, 0, 0);
        assert!(matches!(&wm.mode, Mode::Run(l) if l.as_str() == "clock"), "{},{}: {}", x, y, wm.status());
    }
    assert_eq!(wm.pointer(run.x + 3, run.y, 1, 0), Action::Run(String::from("clock")));
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    // Run with nothing typed only closes it, as Enter does.
    wm.pointer(run.x + 3, run.y, 0, 0);
    wm.key(alt_char('r'));
    assert_eq!(wm.pointer(run.x, run.y, 1, 0), Action::Redraw);
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    wm.pointer(run.x, run.y, 0, 0);
    // Run acts on the press. When its release goes elsewhere (MOB's panel check takes the pointer, 100005-MOB-0077),
    // wm still holds the button and the next press is no press; `let_go` forgets it, and the next press is one.
    wm.key(alt_char('r'));
    for ch in "panelgrid".chars() { wm.key(chr(ch)); }
    assert_eq!(wm.pointer(run.x + 3, run.y, 1, 0), Action::Run(String::from("panelgrid")));
    wm.key(alt_char('r'));
    wm.pointer(cancel.x + 1, cancel.y, 1, 0);
    assert!(matches!(wm.mode, Mode::Run(_)), "a press after a release wm never saw: {}", wm.status());
    wm.let_go();
    wm.pointer(cancel.x + 1, cancel.y, 1, 0);
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    // On a phone's narrow screen it fits, its buttons and × inside.
    let (frame, run, cancel, close) = desk::run_rects(45, 25);
    assert!(frame.w == 45 && run.right() < cancel.x && cancel.right() <= frame.inner().right() && close.right() < frame.right(), "{:?}", (frame, run, cancel, close));
}

#[test]
fn phone_controls_clear_the_cutout_in_each_turn_without_cropping_the_reef() {
    for scale in [100, 150, 200] {
        for turn in 0..4 {
            let size = if turn % 2 == 0 { (720,1650) } else { (1650,720) };
            let cell = scale::cell(scale);
            let grid = scale::cells(scale, size);
            let mut margins = [80, 0, 0, 0, 40];
            margins[..4].rotate_left(turn);
            let mut layout = screens::layout(grid, &[]);
            screens::inset(&mut layout, cell, margins);
            let mut w = desk::Wm::new(grid.0, grid.1);
            w.relayout(layout, scale);
            w.touch = true;
            let first = w.first();
            assert!(first.x * cell.0 >= margins[3] as usize && first.y * cell.1 >= margins[0] as usize);
            assert!(first.right() * cell.0 <= size.0 - margins[1] as usize);
            assert!(first.bottom() * cell.1 <= size.1 - margins[2] as usize);
            assert!(first.w >= scale::FEWEST.0 && first.h >= scale::FEWEST.1);
            let icon = w.icon().unwrap();
            assert!(first.contains(icon.x, icon.y) && first.contains(icon.right()-1, icon.bottom()-1));
            assert_eq!((w.desk.cols,w.desk.rows), grid);
        }
    }
}

// The middle of the face of the first key that is `cap` over `panel`, on the row of its label.
fn key_middle(k: &keyboard::Keyboard, panel: Rect, cap: keyboard::Cap) -> (usize, usize) {
    let f = k.slots(panel).into_iter().find(|s| s.cap == cap).unwrap_or_else(|| panic!("{:?} in {:?}", cap, k.layer)).face;
    (f.x + f.w / 2, f.y + f.h.saturating_sub(1) / 2)
}

#[test]
fn the_on_screen_keyboards_keys() {
    use keyboard::{panel, Cap, Keyboard, Layer, Outcome, ROWS};
    // Five rows above the status line, capped at half the usable height on a phone.
    for (screen, scale, at, height) in [((720, 1650), 100, 77, 25), ((720, 1650), 150, 52, 15), ((720, 1650), 200, 35, 15),
                                        ((1650, 720), 100, 23, 21), ((1650, 720), 150, 15, 14), ((1650, 720), 200, 11, 10)] {
        let cell = scale::cell(scale);
        let (cols, rows) = scale::cells(scale, screen);
        let first = Rect::new(0, 0, cols, rows);
        let p = panel(first, cell);
        assert_eq!((p.x, p.y, p.w, p.h), (0, at, cols, height), "{:?} at {} %", screen, scale);
        assert_eq!(p.bottom() + 1, rows, "the status line stays under the keys");
        assert!(p.h <= (rows - 2) / 2 && (p.h * cell.1 >= ROWS * launcher::TARGET_PX || p.h == (rows - 2) / 2));
        // Every cell of the panel is one key's, in each layer; a key's face is inside its place, a letter at least 7 cells
        // of 8 pixels wide on the narrowest screen at 100 %.
        for layer in [Layer::Latin, Layer::Cyrillic, Layer::Digits, Layer::Signs] {
            let mut k = Keyboard::new();
            k.layer = layer;
            let slots = k.slots(p);
            assert_eq!(slots.iter().filter(|s| s.hit.x == p.x).count(), 5);
            for (cap, code, ch) in [(Cap::Esc, KEY_ESC, 27), (Cap::Tab, KEY_TAB, 9)] {
                let (x, y) = key_middle(&k, p, cap);
                k.press(p, x, y, 0);
                assert_eq!(k.release(p, x, y, 90), Outcome::Type(event(code, ch, 0)));
            }
            for y in p.y..p.bottom() { for x in p.x..p.right() { assert_eq!(slots.iter().filter(|s| s.hit.contains(x, y)).count(), 1, "{:?} {:?} at {},{}", screen, layer, x, y); } }
            for s in &slots { assert!(s.face.x >= s.hit.x && s.face.right() <= s.hit.right() && s.face.y == s.hit.y && s.face.bottom() <= s.hit.bottom() && s.face.w > 0 && s.face.h > 0, "{:?}", s); }
            if (screen, scale) == ((720, 1650), 100) { assert!(slots.iter().filter(|s| matches!(s.cap, Cap::Char(_))).all(|s| s.face.w >= 7), "{:?}", layer); }
        }
    }
    // A touch-only loop: English with Shift, a comma from the digits and a space, Russian, digits and signs, Backspace
    // and Enter.
    let p = panel(Rect::new(0, 0, 90, 103), scale::cell(100));
    let mut k = Keyboard::new();
    let mut typed = String::new();
    let mut words = Vec::new();
    let mut now = 0;
    for cap in [Cap::Shift, Cap::Char('h'), Cap::Char('i'), Cap::Digits, Cap::Char(','), Cap::Letters, Cap::Space, Cap::Language, Cap::Char('м'), Cap::Char('и'), Cap::Char('р'),
                Cap::Digits, Cap::Char('!'), Cap::Space, Cap::Char('4'), Cap::Char('2'), Cap::Backspace, Cap::Signs, Cap::Char('№'), Cap::Letters,
                Cap::Language, Cap::Char('q'), Cap::Enter] {
        let (x, y) = key_middle(&k, p, cap);
        k.press(p, x, y, now);
        assert_eq!(k.pressed().map(|i| k.slots(p)[i].cap), Some(cap));
        if let Outcome::Type(word) = k.release(p, x, y, now + 90) {
            words.push(word);
            let key = Key::from_event(word).expect("a key press");
            match key.code() { keys::Code::Backspace => { typed.pop(); } keys::Code::Enter => typed.push('\n'), _ => typed.push(key.text().expect("a character")) }
        }
        now += 200;
    }
    assert_eq!(typed, "Hi, мир! 4№q\n");
    // The words are a keyboard's: Shift's letter with MOD_SHIFT, Backspace and Enter as the PS/2 decoder makes them.
    assert_eq!(words[0], event(0, 'H' as u32, MOD_SHIFT));
    assert!(words.contains(&event(KEY_BACKSPACE, 0x08, 0)) && words.last() == Some(&event(KEY_ENTER, '\n' as u32, 0)));
    // Shift once is for one letter; twice it holds for every letter until a third tap.
    assert_eq!(k.tap(Cap::Shift, false), Outcome::Stay);
    assert_eq!(k.tap(Cap::Shift, false), Outcome::Stay);
    assert_eq!(k.name(), "EN+CAPS");
    assert_eq!((k.tap(Cap::Char('a'), false), k.tap(Cap::Char('b'), false)), (Outcome::Type(event(0, 'A' as u32, MOD_CAPS)), Outcome::Type(event(0, 'B' as u32, MOD_CAPS))));
    k.tap(Cap::Shift, false);
    assert_eq!(k.tap(Cap::Char('c'), false), Outcome::Type(event(0, 'c' as u32, 0)));
    // A hold gives a letter's other form: е → ё, ь → ъ; other keys type as tapped.
    k.tap(Cap::Language, false);
    let (x, y) = key_middle(&k, p, Cap::Char('е'));
    k.press(p, x, y, 10_000);
    assert_eq!(k.release(p, x, y, 10_000 + launcher::HOLD_MS), Outcome::Type(event(0, 'ё' as u32, 0)));
    assert_eq!(k.tap(Cap::Char('ь'), true), Outcome::Type(event(0, 'ъ' as u32, 0)));
    assert_eq!(k.tap(Cap::Char('ж'), true), Outcome::Type(event(0, 'ж' as u32, 0)));
    // A finger that lifts off the key it pressed types nothing, nor does one cancelled meanwhile.
    let (x, y) = key_middle(&k, p, Cap::Char('ж'));
    let (ox, oy) = key_middle(&k, p, Cap::Char('э'));
    k.press(p, x, y, 11_000);
    k.drag(p, ox, oy);
    assert_eq!(k.pressed(), None);
    assert_eq!(k.release(p, ox, oy, 11_090), Outcome::Stay);
    k.press(p, x, y, 12_000);
    k.cancel();
    assert_eq!(k.release(p, x, y, 12_090), Outcome::Stay);
    // A finger that wanders within its key still types it.
    k.press(p, x, y, 13_000);
    k.drag(p, x + 1, y + 1);
    assert_eq!(k.release(p, x + 1, y + 1, 13_090), Outcome::Type(event(0, 'ж' as u32, 0)));
}

#[test]
fn the_on_screen_keyboard_opened_and_hidden_by_touch() {
    use keyboard::Cap;
    // The POCO's 720 x 1650 at 100 %, touch mode on: the shell's window fills the area, in front; another lies low.
    let mut wm = Wm::new(90, 103);
    (wm.scale, wm.touch) = (100, true);
    wm.sync_keyboard();
    wm.desk.add(text(2, "fm"));
    wm.desk.place(2, Rect::new(10, 60, 40, 30));
    wm.desk.add(text(1, "shell"));
    wm.desk.place(1, wm.desk.area());
    assert_eq!(rect(&wm.desk, 1), (0, 1, 90, 96), "above the icons (100005-APP-0401)");
    wm.desk.take_changed();
    let tap = |wm: &mut Wm, x: usize, y: usize| { let a = wm.pointer(x, y, 1, 0); assert_eq!(a, Action::Redraw); wm.pointer(x, y, 0, 0) };
    // The keyboard's icon beside the launcher's opens it: no click reaches a window, the focus stays.
    let launcher = wm.icon().unwrap();
    let icon = wm.keyboard_icon().unwrap();
    assert_eq!((icon.x, icon.y, icon.w, icon.h), (launcher.right() + 1, launcher.y, launcher.w, launcher.h));
    assert_eq!(tap(&mut wm, icon.x + 1, icon.y + 1), Action::Redraw);
    let panel = wm.keyboard_panel().expect("shown");
    assert_eq!((panel.y, panel.h), (77, 25));
    assert!(wm.status().contains(" KEYBOARD=EN") && wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    assert_eq!(wm.desk.focus(), Some(1));
    // The windows keep above the keys: the one filling the area fills what is left, the low one moves up.
    assert_eq!(rect(&wm.desk, 1), (0, 1, 90, 76));
    assert_eq!(rect(&wm.desk, 2), (10, 47, 40, 30));
    let mut changed = wm.desk.take_changed();
    changed.sort();
    assert_eq!(changed, vec![1, 2]);
    // The icons leave the window's last lines clear while the keys show.
    assert!(wm.icon().is_none() && wm.keyboard_icon().is_none());
    // A key's tap is a key's word for whatever has the keys: in the desk's mode, the window in front.
    let (x, y) = key_middle(&wm.keyboard, panel, Cap::Char('h'));
    assert_eq!(tap(&mut wm, x, y), Action::Typed(event(0, 'h' as u32, 0)));
    assert_eq!(wm.key(Key(event(0, 'h' as u32, 0))), Action::Forward);
    // A press on the keys that ends over a window reaches no window; one on a window that ends on the keys stays the
    // window's.
    wm.pointer(x, y, 1, 0);
    assert_eq!(wm.pointer(x, 10, 1, 0), Action::Redraw);
    assert_eq!(wm.pointer(x, 10, 0, 0), Action::Redraw);
    // In touch mode a press on a window waits until it is known (100005-APP-0197 item 4); moved onto the keys, it is
    // the window's, its press given late.
    assert_eq!(wm.pointer(30, 10, 1, 0), Action::Redraw);
    assert!(matches!(wm.pointer(x, y, 1, 0), Action::Pointer { id: 1, buttons: 1, .. }));
    assert!(matches!(wm.owed.drain(..).collect::<Vec<_>>()[..], [Action::Pointer { id: 1, buttons: 1, .. }]));
    assert!(matches!(wm.pointer(x, y, 0, 0), Action::Pointer { id: 1, buttons: 0, .. }));
    // Drawn: the keys over the foot of the screen, the status line under them.
    let mut cells = vec![Cell::BLANK; 90 * 103];
    let mut grid = Grid::new(&mut cells, 90, 103);
    wm.draw(&mut grid, &DARK, &mut |_, _, _| None, None);
    let row = |grid: &Grid, y: usize| (0..90).map(|x| grid.get(x, y).ch).collect::<String>();
    let letters = row(&grid, key_middle(&wm.keyboard, panel, Cap::Char('q')).1);
    assert!(letters.contains('q') && letters.contains('p'), "{}", letters);
    assert!(row(&grid, key_middle(&wm.keyboard, panel, Cap::Space).1).contains("English"));
    // ▼ hides it: each window gets its frame back, the focus is the same.
    let (x, y) = key_middle(&wm.keyboard, panel, Cap::Hide);
    assert_eq!(tap(&mut wm, x, y), Action::Redraw);
    assert!(wm.keyboard_panel().is_none() && !wm.status().contains("KEYBOARD"), "{}", wm.status());
    assert_eq!((rect(&wm.desk, 1), rect(&wm.desk, 2), wm.desk.focus()), ((0, 1, 90, 96), (10, 60, 40, 30), Some(1)));
    // A window moved while the keys show stays where it was put.
    tap(&mut wm, icon.x + 1, icon.y + 1);
    wm.desk.place(2, Rect::new(5, 20, 40, 30));
    let (x, y) = key_middle(&wm.keyboard, panel, Cap::Hide);
    tap(&mut wm, x, y);
    assert_eq!(rect(&wm.desk, 2), (5, 20, 40, 30));
    // Run asks for text: the keys show with it and its line above them; the keys edit the line as a keyboard's do.
    wm.key(alt_char('r'));
    let panel = wm.keyboard_panel().expect("shown for Run");
    let (frame, run, _, _) = desk::run_rects(90, panel.y);
    assert!(frame.bottom() <= panel.y, "{:?} {:?}", frame, panel);
    let typing = |wm: &mut Wm, cap: Cap| {
        let (x, y) = key_middle(&wm.keyboard, wm.keyboard_panel().unwrap(), cap);
        match tap(wm, x, y) { Action::Typed(word) => wm.key(Key(word)), other => other }
    };
    for c in "ls".chars() { typing(&mut wm, Cap::Char(c)); }
    assert!(matches!(&wm.mode, Mode::Run(l) if l.as_str() == "ls"), "{}", wm.status());
    // ▼ hides the keys; they stay hidden while that line is edited, and Run stays.
    typing(&mut wm, Cap::Hide);
    wm.key(chr('x'));
    assert!(wm.keyboard_panel().is_none() && matches!(&wm.mode, Mode::Run(l) if l.as_str() == "lsx"), "{}", wm.status());
    // Their icon brings them back without closing Run or losing its line.
    let icon = wm.keyboard_icon().unwrap();
    assert_eq!(tap(&mut wm, icon.x + 1, icon.y + 1), Action::Redraw);
    assert!(wm.keyboard_panel().is_some() && matches!(&wm.mode, Mode::Run(l) if l.as_str() == "lsx"), "{}", wm.status());
    // Run's own button is where it is drawn, above the keys.
    let mut cells = vec![Cell::BLANK; 90 * 103];
    let mut grid = Grid::new(&mut cells, 90, 103);
    wm.draw(&mut grid, &DARK, &mut |_, _, _| None, None);
    assert_eq!(row(&grid, run.y).chars().skip(run.x).take(7).collect::<String>(), "[ Run ]");
    // Enter on the keys runs the line; the keys opened by hand stay.
    assert_eq!(typing(&mut wm, Cap::Enter), Action::Run(String::from("lsx")));
    assert!(wm.keyboard_panel().is_some() && wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    // The keys Run opened go with it.
    typing(&mut wm, Cap::Hide);
    wm.key(alt_char('r'));
    assert!(wm.keyboard_panel().is_some());
    wm.key(key(KEY_ESC));
    assert!(wm.keyboard_panel().is_none() && wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    assert_eq!(rect(&wm.desk, 1), (0, 1, 90, 96));
}

#[test]
fn the_on_screen_keyboard_turned_and_left() {
    use keyboard::Cap;
    // The panel turned with the keys open and a finger on one: the press is let go, the keys and the window follow.
    let mut wm = Wm::new(90, 103);
    (wm.scale, wm.touch) = (100, true);
    wm.desk.add(text(1, "shell"));
    wm.desk.place(1, wm.desk.area());
    wm.show_keyboard(false);
    let panel = wm.keyboard_panel().unwrap();
    let (x, y) = key_middle(&wm.keyboard, panel, Cap::Char('a'));
    wm.pointer(x, y, 1, 0);
    wm.relayout(screens::layout((206, 45), &[]), 100);
    let panel = wm.keyboard_panel().expect("still shown");
    assert_eq!((panel.y, panel.w, panel.h), (23, 206, 21));
    assert_eq!(rect(&wm.desk, 1), (0, 1, 206, 22));
    assert_eq!(wm.pointer(x, y, 0, 0), Action::Redraw);
    // At 200 % turned the keys take half the room between the bars, the window the rest.
    wm.relayout(screens::layout((103, 22), &[]), 200);
    let panel = wm.keyboard_panel().unwrap();
    assert_eq!((panel.y, panel.h), (11, 10));
    assert_eq!(rect(&wm.desk, 1), (0, 1, 103, 10));
    // Back upright at 200 %; then touch mode turned off hides the keys and gives the window its area.
    wm.relayout(screens::layout((45, 51), &[]), 200);
    assert_eq!((wm.keyboard_panel().unwrap().y, rect(&wm.desk, 1)), (35, (0, 1, 45, 34)));
    wm.touch = false;
    wm.sync_keyboard();
    assert!(wm.keyboard_panel().is_none() && !wm.keyboard.open);
    assert_eq!(rect(&wm.desk, 1), (0, 1, 45, 49));
    // Out of touch mode there is no keyboard to show, and Run asks for none.
    wm.show_keyboard(false);
    wm.key(alt_char('r'));
    assert!(wm.keyboard_panel().is_none() && wm.keyboard_icon().is_none());
    // A full-screen window keeps above the keys too.
    wm.key(key(KEY_ESC));
    wm.touch = true;
    wm.desk.toggle_full(1);
    wm.show_keyboard(false);
    assert_eq!(wm.desk.content(1), Rect::new(0, 0, 45, 35));
}

#[test]
fn paused_level_reef_reads_without_steering_and_only_repaints_a_changed_angle() {
    use aquarium::{Horizon, Reading, Steering, Turn};
    let config = Config { picture: Picture::Aquarium, aquarium: aquarium::Settings {
        seed: Some(7), paused: true, horizon: Horizon::Level, steer: Steering::Off, ..Default::default()
    }, ..Default::default() };
    let (mut b, problem) = Backdrop::new(config, (800, 480), &mut |_| None);
    assert!(problem.is_none());
    assert!(b.place(background::Cells { origin: (0, 0), size: (8, 16), cols: 100, rows: 30 }).is_none());
    let state = |s: &aquarium::Aquarium| (s.digest(), s.world().steps, s.brain.made, s.frames);
    let still = state(b.scene.as_ref().unwrap());
    assert!(b.ticking() && !b.moving());
    let sample = |age| Some((Reading { x: -500, y: 866, z: 0 }, Turn::Up, age));
    let ms = b.interval();
    assert!(!b.tick(ms, || None));
    assert!(!b.tick(ms, || sample(1100)), "an old reading must not tilt the view");
    assert!(b.tick(ms, || sample(0)));
    assert!(b.moving() && b.scene.as_ref().unwrap().level.now > 0);
    for _ in 0..80 { b.tick(ms, || sample(0)); }
    assert!(b.ticking() && !b.moving());
    assert!(!b.tick(ms, || sample(0)), "a settled angle needs no repaint");
    assert!(b.tick(ms, || sample(1100)), "a stale reading lets the horizon return");
    for _ in 0..80 { b.tick(ms, || None); }
    let scene = b.scene.as_ref().unwrap();
    assert_eq!(scene.level.now, 0);
    assert_eq!(state(scene), still);
    b.scene.as_mut().unwrap().settings.horizon = Horizon::Screen;
    assert!(!b.ticking());
    b.scene.as_mut().unwrap().settings.steer = Steering::Forward;
    assert!(!b.ticking(), "steering alone does not wake a paused scene");
    b.scene.as_mut().unwrap().settings.paused = false;
    assert!(b.ticking() && b.tick(ms, || sample(0)));
    assert!(b.scene.as_ref().unwrap().world().steps > 0);
    b.scene.as_mut().unwrap().settings.steer = Steering::Off;
    assert!(b.tick(ms, || panic!("the default settings never read the sensor")));
}

#[test]
fn a_failed_gravity_read_backs_off_then_fresh_readings_resume_every_frame() {
    let mut poll = panel_sleep::GravityPoll::default();
    assert_eq!(poll.read(0, || Some(1)), Some(1));
    assert_eq!(poll.read(16, || None::<u8>), None);
    for t in [17, 32, 640, 1015] {
        assert_eq!(poll.read(t, || panic!("an early retry")), None::<u8>);
    }
    assert_eq!(poll.read(1016, || None::<u8>), None);
    assert_eq!(poll.read(2015, || panic!("second early retry")), None::<u8>);
    assert_eq!(poll.read(2016, || Some(2)), Some(2));
    assert_eq!(poll.read(2032, || Some(3)), Some(3));
}

// 100005-APP-0212: four arrow keys in every layer, upright and turned, at each scale and on a short screen; Shift,
// Backspace, Enter and Hide never look like an arrow.
#[test]
fn the_on_screen_keyboards_arrows() {
    use keyboard::{panel, Cap, Keyboard, Layer, Outcome};
    let arrows = [(Cap::Left, KEY_LEFT, '←'), (Cap::Up, KEY_UP, '↑'), (Cap::Down, KEY_DOWN, '↓'), (Cap::Right, KEY_RIGHT, '→')];
    for (screen, scale) in [((720, 1650), 100), ((720, 1650), 150), ((720, 1650), 200), ((1650, 720), 100), ((1650, 720), 150),
                            ((1650, 720), 200), ((1280, 400), 100), ((1280, 400), 200)] {
        let (cols, rows) = scale::cells(scale, screen);
        let p = panel(Rect::new(0, 0, cols, rows), scale::cell(scale));
        for layer in [Layer::Latin, Layer::Cyrillic, Layer::Digits, Layer::Signs] {
            for lock in [false, true] {
                let mut k = Keyboard::new();
                k.layer = layer;
                if lock { k.tap(Cap::Shift, false); k.tap(Cap::Shift, false); }
                let slots = k.slots(p);
                let mut cells = vec![Cell::BLANK; cols * rows];
                let mut grid = Grid::new(&mut cells, cols, rows);
                k.draw(&mut grid, p);
                let face = |cap: Cap| { let f = slots.iter().find(|s| s.cap == cap).unwrap_or_else(|| panic!("{:?} {:?}", cap, layer)).face; (f.x..f.right()).map(|x| grid.get(x, f.y + f.h.saturating_sub(1) / 2).ch).collect::<String>() };
                // Each arrow shows its arrow alone and types a keyboard's arrow: no text, no Shift.
                for &(cap, code, glyph) in &arrows {
                    assert_eq!(face(cap).trim(), glyph.to_string(), "{:?} at {} % {:?}", screen, scale, layer);
                    let mut tapped = k.clone();
                    let Outcome::Type(word) = tapped.tap(cap, false) else { panic!("{:?}", cap) };
                    assert_eq!(word, event(code, 0, 0));
                    let key = Key::from_event(word).expect("a key press");
                    assert!(key.text().is_none() && !key.shift(), "{:?}", cap);
                    assert_eq!(tapped.shift, k.shift, "an arrow leaves the shift as it was");
                }
                // Enter and Hide in every layer; the keys that are not arrows show none of the four.
                for s in slots.iter().filter(|s| !arrows.iter().any(|a| a.0 == s.cap)) {
                    let shown = face(s.cap);
                    assert!(!shown.contains(['←', '↑', '↓', '→']), "{:?} shows {:?} at {:?} {} % {:?}", s.cap, shown, screen, scale, layer);
                }
                assert!(face(Cap::Enter).contains('↵') && face(Cap::Hide).contains('▼'));
                if matches!(layer, Layer::Latin | Layer::Cyrillic) {
                    assert!(face(Cap::Shift).contains('⇑') && face(Cap::Backspace).contains('⇐'));
                    if lock { assert!(face(Cap::Shift).contains("⇑ Caps") || face(Cap::Shift).contains("⇑⇑"), "{:?}", face(Cap::Shift)); }
                }
                // Upright at 100 % the keys say what they are.
                if (screen, scale, layer, lock) == ((720, 1650), 100, Layer::Latin, false) {
                    for (cap, name) in [(Cap::Shift, "⇑ Shift"), (Cap::Backspace, "⇐ Bksp"), (Cap::Enter, "↵ Enter"), (Cap::Hide, "▼ Hide")] {
                        assert_eq!(face(cap).trim(), name);
                    }
                }
            }
        }
    }
}

// 100005-APP-0212: the keys open over the top menu and the launcher, which keep above them with the item chosen in
// sight, also after a turn; a key's tap clicks nothing behind it, and hiding the keys keeps the menu and its choice.
#[test]
fn the_on_screen_keyboard_over_the_menu_and_the_launcher() {
    use keyboard::Cap;
    let tools: Vec<Item> = (0..90).map(|i| Item::program(&format!("tool{:02}", i), &format!("tool{:02} -x", i))).collect();
    let programs = vec![Item::submenu("Files", vec![Item::program("fm", "fm")]), Item::submenu("Tools", tools), Item::program("edit", "edit")];
    let mut wm = Wm::new(90, 103);
    (wm.scale, wm.touch) = (100, true);
    wm.programs = programs.clone();
    wm.desk.add(text(1, "shell"));
    wm.desk.place(1, wm.desk.area());
    let tap = |wm: &mut Wm, x: usize, y: usize| { assert_eq!(wm.pointer(x, y, 1, 0), Action::Redraw); wm.pointer(x, y, 0, 0) };
    // A key of the keys: its word goes where a keyboard's would, as wm's main loop sends it.
    let press = |wm: &mut Wm, cap: Cap| {
        let (x, y) = key_middle(&wm.keyboard, wm.keyboard_panel().expect("keys shown"), cap);
        match tap(wm, x, y) { Action::Typed(word) => wm.key(Key(word)), other => other }
    };
    let screen = |wm: &mut Wm| {
        let (cols, rows) = (wm.desk.cols, wm.desk.rows);
        let mut cells = vec![Cell::BLANK; cols * rows];
        let mut grid = Grid::new(&mut cells, cols, rows);
        wm.draw(&mut grid, &DARK, &mut |_, _, _| None, None);
        (0..rows).map(|y| (0..cols).map(|x| grid.get(x, y).ch).collect::<String>()).collect::<Vec<_>>()
    };
    let path = |wm: &Wm| match &wm.mode { Mode::Menu(open) => open.path(&wm.programs), _ => String::from("closed") };
    // The top menu open, the keyboard's icon beside the launcher's takes a press and the menu stays.
    wm.key(alt_char('p'));
    let icon = wm.keyboard_icon().expect("the icon in the menu");
    assert_eq!(tap(&mut wm, icon.x + 1, icon.y + 1), Action::Redraw);
    let panel = wm.keyboard_panel().expect("shown over the menu");
    assert!(matches!(wm.mode, Mode::Menu(_)), "{}", wm.status());
    // ↓ chooses, → enters a group, ← comes back; a key's tap moves nothing behind it.
    press(&mut wm, Cap::Down);
    press(&mut wm, Cap::Down);
    assert_eq!(path(&wm), "Tools");
    let (x, y) = key_middle(&wm.keyboard, panel, Cap::Char('t'));
    assert_eq!(tap(&mut wm, x, y), Action::Typed(event(0, 't' as u32, 0)));
    assert_eq!(path(&wm), "Tools", "the tap reached no item behind the keys");
    press(&mut wm, Cap::Right);
    press(&mut wm, Cap::Up);
    assert_eq!(path(&wm), "Tools>tool89");
    // The group is taller than the room above the keys: its page with tool89 shows there, ▲ above it.
    let menu_rects = |wm: &Wm| { let Mode::Menu(open) = &wm.mode else { panic!() }; open.rects(&wm.programs, 90, panel.y) };
    let rects = menu_rects(&wm);
    assert!(rects.iter().all(|r| r.bottom() <= panel.y), "{:?} above {}", rects, panel.y);
    let shown = screen(&mut wm);
    let at = shown.iter().position(|l| l.contains("tool89")).expect("tool89 drawn");
    assert!(at > rects[1].y && at < panel.y, "tool89 on row {}", at);
    assert!(shown[rects[1].y].contains('▲') && !shown.iter().any(|l| l.contains("tool00")));
    // ▲ on the frame shows the page before; ▼ the one after.
    let Mode::Menu(open) = &wm.mode else { panic!() };
    let shown_rows = rects[1].h - 2;
    let first = open.first(1, shown_rows);
    assert_eq!(tap(&mut wm, rects[1].right() - 2, rects[1].y), Action::Redraw);
    assert_eq!(path(&wm), format!("Tools>tool{:02}", first - shown_rows));
    assert_eq!(tap(&mut wm, rects[1].right() - 2, rects[1].bottom() - 1), Action::Redraw);
    assert_eq!(path(&wm), format!("Tools>tool{:02}", first));
    for _ in 0..first { press(&mut wm, Cap::Up); }
    press(&mut wm, Cap::Up);
    assert_eq!(path(&wm), "Tools>tool89");
    // ▼ hides the keys: the menu and its choice stay, the whole screen its own again.
    press(&mut wm, Cap::Hide);
    assert!(wm.keyboard_panel().is_none() && path(&wm) == "Tools>tool89", "{}", wm.status());
    assert!(screen(&mut wm).iter().any(|l| l.contains("tool89")));
    // Back with the keys; the screen turned: the choice still in sight above them.
    let icon = wm.keyboard_icon().expect("the icon in the menu");
    tap(&mut wm, icon.x + 1, icon.y + 1);
    wm.relayout(screens::layout((206, 45), &[]), 100);
    let panel = wm.keyboard_panel().expect("still shown");
    let at = screen(&mut wm).iter().position(|l| l.contains("tool89")).expect("tool89 drawn after the turn");
    assert!(at < panel.y && path(&wm) == "Tools>tool89", "row {} above {}", at, panel.y);
    // Enter starts it once and closes the menu; the keys opened by hand stay.
    assert_eq!(press(&mut wm, Cap::Enter), Action::Run(String::from("tool89 -x")));
    assert!(wm.status().starts_with("MODE=NORMAL") && wm.keyboard_panel().is_some(), "{}", wm.status());
    // A window in front gets the arrows as a keyboard's.
    assert_eq!(press(&mut wm, Cap::Down), Action::Forward);
    // Upright again; the launcher opens over the desk and keeps above the keys.
    wm.relayout(screens::layout((90, 103), &[]), 100);
    wm.open_launcher();
    let panel = wm.keyboard_panel().expect("the keys stay with the launcher");
    let layout = |wm: &Wm| { let Mode::Launcher(open) = &wm.mode else { panic!("{}", wm.status()) }; open.layout_keys(wm.launcher_area(), wm.cell(), false) };
    assert!(layout(&wm).list.bottom() <= panel.y, "{:?} {:?}", layout(&wm), panel);
    // ↓ twice chooses Tools, → enters it, ↑ wraps to its last: in sight above the keys.
    press(&mut wm, Cap::Down);
    press(&mut wm, Cap::Down);
    press(&mut wm, Cap::Right);
    press(&mut wm, Cap::Up);
    let launcher_choice = |wm: &Wm| { let Mode::Launcher(open) = &wm.mode else { panic!() }; (open.title(&wm.programs), open.chosen) };
    assert_eq!(launcher_choice(&wm), (String::from("Programs › Tools"), Some(89)));
    let chosen_in_sight = |wm: &mut Wm| {
        let list = layout(wm).list;
        let rows = screen(wm);
        rows.iter().enumerate().any(|(y, l)| y >= list.y && y < list.bottom() && l.contains("tool89"))
    };
    assert!(chosen_in_sight(&mut wm));
    // A key's tap opens nothing behind the keys.
    let (x, y) = key_middle(&wm.keyboard, panel, Cap::Space);
    assert_eq!(tap(&mut wm, x, y), Action::Typed(event(0, ' ' as u32, 0)));
    assert_eq!(launcher_choice(&wm), (String::from("Programs › Tools"), Some(89)));
    // Hidden, the list reaches the status line and the choice stays; the launcher's head brings the keys back.
    press(&mut wm, Cap::Hide);
    assert!(wm.keyboard_panel().is_none() && launcher_choice(&wm).1 == Some(89));
    assert!(chosen_in_sight(&mut wm));
    let keys = { let Mode::Launcher(open) = &wm.mode else { panic!() }; open.layout_keys(wm.launcher_area(), wm.cell(), true).keys.expect("the keys' button") };
    let rows = screen(&mut wm);
    assert!((keys.y..keys.bottom()).any(|y| rows[y].chars().skip(keys.x).take(keys.w).collect::<String>().contains("•••")), "{:?}", &rows[keys.y..keys.bottom()]);
    assert_eq!(tap(&mut wm, keys.x + 1, keys.y + 1), Action::Redraw);
    assert!(wm.keyboard_panel().is_some() && launcher_choice(&wm).1 == Some(89) && chosen_in_sight(&mut wm));
    // Turned with the launcher and the keys: still in sight; ← goes back to the groups, Enter there enters Tools.
    wm.relayout(screens::layout((206, 45), &[]), 100);
    assert!(chosen_in_sight(&mut wm), "{:?} {:?}", layout(&wm), wm.keyboard_panel());
    press(&mut wm, Cap::Left);
    assert_eq!(launcher_choice(&wm), (String::from("Programs"), Some(1)));
    assert_eq!(press(&mut wm, Cap::Enter), Action::Redraw);
    press(&mut wm, Cap::Down);
    assert_eq!(press(&mut wm, Cap::Enter), Action::Run(String::from("tool00 -x")));
    assert!(wm.status().starts_with("MODE=NORMAL") && wm.keyboard_panel().is_some(), "{}", wm.status());
}

// 100005-APP-0198: the safe rectangle in cells keeps wm clear of the notch and the rounded corners, and of the ways to
// do so leaves the most cells; the POCO's edges in its four turns at 100, 150 and 200 %.
#[test]
fn the_safe_rectangle_clears_the_notch_and_the_corners() {
    use screens::{clear_of, Edges};
    // Whether insets in cells keep a rectangle on the grid inside the safe area, the grid from the screen's top left.
    fn safe(edges: Edges, size: (usize, usize), cell: (usize, usize), insets: [usize; 4]) -> bool {
        let [t, r, b, l, radius] = edges.map(usize::from);
        let [top, right, bottom, left] = insets;
        if left + right >= size.0 || top + bottom >= size.1 { return false; }
        let (x0, y0, x1, y1) = (left * cell.0, top * cell.1, right * cell.0, bottom * cell.1);
        if x0 < l || y0 < t || x1 < r || y1 < b { return false; }
        // Each corner of the rectangle by its distances from the screen's edges: inside the corner's arc.
        [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].iter().all(|&(dx, dy)| dx >= radius || dy >= radius || (radius - dx).pow(2) + (radius - dy).pow(2) <= radius.pow(2))
    }
    let cells = |size: (usize, usize), [top, right, bottom, left]: [usize; 4]| (size.0 - left - right) * (size.1 - top - bottom);
    for scale in [100, 150, 200] {
        let cell = scale::cell(scale);
        for turn in 0..4 {
            let mut edges: Edges = [0, 0, 0, 0, 40];
            edges[turn] = 80;
            let size = scale::cells(scale, if turn % 2 == 0 { (720, 1650) } else { (1650, 720) });
            let got = clear_of(edges, size, cell);
            assert!(safe(edges, size, cell, got), "{}% turn {}: {:?}", scale, turn, got);
            // No other insets in cells keep clear and leave more cells.
            let most = |px: usize, side: usize| (px + 40).div_ceil(side) + 1;
            let mut best = 0;
            for top in 0..=most(edges[0].into(), cell.1) { for bottom in 0..=most(edges[2].into(), cell.1) {
                for left in 0..=most(edges[3].into(), cell.0) { for right in 0..=most(edges[1].into(), cell.0) {
                    let insets = [top, right, bottom, left];
                    if safe(edges, size, cell, insets) { best = best.max(cells(size, insets)); }
                } }
            } }
            assert_eq!(cells(size, got), best, "{}% turn {}: {:?}", scale, turn, got);
        }
    }
    // Upright at 100 %: below the notch, and three rows at the foot rather than five columns at each side.
    assert_eq!(clear_of([80, 0, 0, 0, 40], (90, 103), (8, 16)), [5, 0, 3, 0]);
    assert_eq!(clear_of([80, 0, 0, 0, 40], (45, 51), (16, 32)), [3, 0, 2, 0]);
    // Turned so that the notch is at the left: ten columns there, and the right's corners cleared by its columns.
    assert_eq!(clear_of([0, 0, 0, 80, 40], (206, 45), (8, 16)), [0, 5, 0, 10]);
    assert_eq!(clear_of([0; 5], (90, 103), (8, 16)), [0; 4]);
}

// 100005-APP-0198: wm lays out its first screen inside the safe area: the bars, the windows and a window on the whole
// screen inside it, the margins the desk's own; a screen too small for it keeps the whole.
#[test]
fn wm_keeps_its_bars_and_windows_inside_the_safe_area() {
    fn draw(wm: &mut Wm) -> (Vec<String>, Vec<u16>) {
        let (w, h) = (wm.desk.cols, wm.desk.rows);
        let mut cells = vec![Cell::BLANK; w * h];
        let mut grid = Grid::new(&mut cells, w, h);
        let (owner, _) = wm.draw(&mut grid, &DARK, &mut |_: u32, _: usize, _: usize| None, None);
        ((0..h).map(|y| (0..w).map(|x| grid.get(x, y).ch).collect()).collect(), owner)
    }
    let poco = Some([80, 0, 0, 0, 40]);
    let mut wm = Wm::new(90, 103);
    wm.desk.add(pixels(1, "clock", 320, 176));
    wm.set_safe(poco);
    assert_eq!(wm.safe, poco);
    assert_eq!(wm.desk.screens.screens[0], Rect::new(0, 5, 90, 95));
    assert_eq!(wm.desk.area(), Rect::new(0, 6, 90, 93), "below the top bar, above the status line");
    let (frame, area) = (wm.desk.get(1).unwrap().rect, wm.desk.area());
    assert!(frame.y >= area.y && frame.bottom() <= area.bottom() && frame.right() <= area.right(), "{:?} in {:?}", frame, area);
    let (lines, _) = draw(&mut wm);
    for y in (0..5).chain(100..103) { assert!(lines[y].chars().all(|c| c == '░'), "row {}: {}", y, lines[y]); }
    assert!(lines[5].chars().any(|c| c != '░' && c != ' '), "the top bar below the notch: {}", lines[5]);
    // A window on the whole screen fills the safe area, not the margins.
    wm.desk.toggle_full(1);
    assert_eq!(wm.desk.content(1), Rect::new(0, 5, 90, 95));
    let (lines, owner) = draw(&mut wm);
    let tag = wm.desk.index(1).unwrap() as u16 + 1;
    for y in 0..103 { assert!((0..90).all(|x| (owner[y * 90 + x] == tag) == (5..100).contains(&y)), "row {}", y); }
    assert!(lines[0].chars().all(|c| c == '░') && lines[102].chars().all(|c| c == '░'));
    wm.desk.toggle_full(1);
    // At 200 % the same pixels take fewer cells.
    wm.rescale(45, 51, 200);
    assert_eq!(wm.desk.screens.screens[0], Rect::new(0, 3, 45, 46));
    // Off, or edges of nothing: the whole screen again.
    wm.set_safe(None);
    assert_eq!(wm.desk.screens.screens[0], Rect::new(0, 0, 45, 51));
    wm.set_safe(Some([0; 5]));
    assert_eq!((wm.safe, wm.desk.screens.screens[0]), (None, Rect::new(0, 0, 45, 51)));
    // Too few cells left for Settings: the whole screen.
    let mut small = Wm::new(45, 24);
    small.set_safe(poco);
    assert_eq!(small.desk.screens.screens[0], Rect::new(0, 0, 45, 24));
}

// 100005-APP-0198: data/wm.conf's safe-area and safe-insets, and Settings' screen page's Safe area row.
#[test]
fn the_safe_area_is_a_setting() {
    use settings::{Outcome, Settings, SAFE_ROW, SCREEN, SCREEN_ROWS};
    let on = background::Config::default();
    assert!(on.safe_area && on.safe_insets.is_none());
    assert!(on.format().ends_with("\nsafe-area = on\nsafe-insets = auto\nwhole-screen = none\n"), "{}", on.format());
    let (given, problems) = background::Config::parse("safe-insets = 80 0 0 0 40\n");
    assert!(problems.is_empty(), "{:?}", problems);
    assert_eq!(given.safe_insets, Some([80, 0, 0, 0, 40]));
    assert_eq!(background::Config::parse(&given.format()).0, given);
    let off = background::Config { safe_area: false, ..on.clone() };
    assert_eq!(background::Config::parse("safe-area = off\n").0, off);
    // By hand before the board's; none when off.
    assert_eq!((on.safe_edges(None), on.safe_edges(Some([1, 2, 3, 4, 5]))), (None, Some([1, 2, 3, 4, 5])));
    assert_eq!(given.safe_edges(Some([1, 2, 3, 4, 5])), Some([80, 0, 0, 0, 40]));
    assert_eq!(background::Config { safe_area: false, ..given.clone() }.safe_edges(Some([1, 2, 3, 4, 5])), None);
    let (_, problems) = background::Config::parse("safe-insets = 80 0 0\nsafe-area = maybe\nsafe-insets = 80 0 0 0 x\n");
    assert_eq!(problems.len(), 3, "{:?}", problems);
    // The row says which, and Enter, → and ← turn it.
    let mut s = Settings::new(&on, (160, 50));
    assert_eq!(s.screen_rows(&on)[SAFE_ROW], (SCREEN_ROWS[SAFE_ROW], String::from("[x]  clear of the board's notch and corners")));
    assert_eq!(s.screen_rows(&given)[SAFE_ROW].1, "[x]  clear of 80 0 0 0 px, corners 40 (wm.conf)");
    assert_eq!(s.screen_rows(&off)[SAFE_ROW].1, "[ ]  the whole screen");
    for _ in 0..SCREEN { s.key(key(KEY_DOWN), &on); }
    s.key(key(KEY_ENTER), &on);
    for _ in 0..SAFE_ROW { s.key(key(KEY_DOWN), &on); }
    assert_eq!(s.screen_row_name(), "Safe area");
    assert_eq!(s.key(key(KEY_ENTER), &on), Outcome::Changed(off.clone()));
    assert_eq!(s.key(key(KEY_RIGHT), &off), Outcome::Changed(on.clone()));
}

// A whole screen for a pixel window (100005-APP-0213): wm's cells, the owners of the pixels, and what each cell shows.
fn draw_whole(wm: &mut Wm) -> (Vec<String>, Vec<u16>) {
    let (w, h) = (wm.desk.cols, wm.desk.rows);
    let mut cells = vec![Cell::BLANK; w * h];
    let mut grid = Grid::new(&mut cells, w, h);
    let (owner, _) = wm.draw(&mut grid, &DARK, &mut |_: u32, _: usize, _: usize| None, None);
    ((0..h).map(|y| (0..w).map(|x| grid.get(x, y).ch).collect()).collect(), owner)
}

// The question's Allow and Refuse buttons on the desk, its view above the on-screen keyboard.
fn grant_buttons(wm: &Wm) -> ((usize, usize), (usize, usize)) {
    let mut view = wm.view();
    if let Some(p) = wm.keyboard_panel().filter(|p| p.y > view.y && view.contains(p.x, p.y)) { view.h = (p.y - view.y).min(view.h); }
    let (_, allow, refuse) = desk::grant_rects(view.w, view.h);
    ((view.x + allow.x + 1, view.y + allow.y), (view.x + refuse.x + 1, view.y + refuse.y))
}

#[test]
fn windows_end_above_the_icons_of_touch_mode() {
    for (w, h) in [(720, 1650), (1650, 720), (1280, 800), (1279, 799), (640, 480), (320, 240)] {
        for scale in [100u16, 150, 200] {
            for safe in [None, Some([80, 0, 48, 0, 40])] {
                let layout = || screens::from_pixels((w, h), &[screens::Placed { x: 0, y: 0, width: w, height: h, first: true }], scale::cell(scale));
                let case = format!("{}x{} at {} %, safe area {:?}", w, h, scale, safe);
                let first = layout();
                let mut wm = Wm::new(first.cols, first.rows);
                wm.relayout(first, scale);
                wm.set_safe(safe);
                let bars = wm.desk.area();
                for (id, name) in [(1, "whole"), (2, "own"), (3, "half")] { wm.desk.add(text(id, name)); }
                wm.desk.place(1, bars);
                wm.desk.place(2, Rect::new(bars.x + 1, bars.bottom() - 6, 12, 6));
                let own = wm.desk.get(2).unwrap().rect;
                wm.desk.take_changed();
                // Touch mode on: the window that fills the area ends above the icons, one with a frame of its own stays.
                wm.touch = true;
                wm.sync_keyboard();
                let icon = wm.icon().unwrap();
                assert_eq!(icon.bottom(), bars.bottom(), "{}", case);
                let filled = wm.desk.area();
                let low = bars.h < 3 * icon.h;
                assert_eq!(filled, Rect::new(bars.x, bars.y, bars.w, if low { bars.h } else { bars.h - icon.h }), "{}", case);
                assert_eq!((wm.desk.get(1).unwrap().rect, wm.desk.get(2).unwrap().rect), (filled, own), "{}", case);
                assert_eq!(wm.desk.take_changed(), if low { vec![] } else { vec![1] }, "{}", case);
                // Snapped, maximized or new there, it does too; a full screen is full.
                wm.desk.half(3, 3);
                assert!(low || wm.desk.get(3).unwrap().rect.bottom() <= icon.y, "{}", case);
                wm.desk.maximize(3);
                assert_eq!(wm.desk.get(3).unwrap().rect, filled, "{}", case);
                wm.desk.toggle_full(3);
                assert_eq!(wm.desk.content(3), wm.desk.screens.screens[0], "{}", case);
                wm.desk.toggle_full(3);
                // The keyboard has more rows than the icons; hidden, it gives the frames back.
                wm.show_keyboard(false);
                let keys = wm.keyboard_panel().unwrap();
                assert_eq!(wm.desk.get(1).unwrap().rect.bottom(), keys.y.min(filled.bottom()).max(bars.y + 1), "{}", case);
                wm.hide_keyboard();
                assert_eq!((wm.desk.get(1).unwrap().rect, wm.icon()), (filled, Some(icon)), "{}", case);
                // Laid out anew, it fills what there is then, and with touch mode off all between the bars.
                wm.relayout(layout(), scale);
                assert_eq!(wm.desk.get(1).unwrap().rect, filled, "{}", case);
                // Off while the keys show: they go, and so do the icons.
                wm.show_keyboard(false);
                wm.touch = false;
                wm.sync_keyboard();
                assert_eq!((wm.desk.area(), wm.desk.get(1).unwrap().rect, wm.icon()), (bars, bars, None), "{}", case);
            }
        }
    }
}

#[test]
fn a_pixel_window_gets_a_whole_screen_only_after_the_users_yes_and_gives_it_back() {
    use desk::WholeNews::*;
    for (w, h) in [(720, 1650), (1650, 720), (1280, 800), (1279, 799)] {
        for scale in [100u16, 150, 200] {
            for safe in [None, Some([80, 0, 0, 0, 40])] {
                let cell = scale::cell(scale);
                let layout = screens::from_pixels((w, h), &[screens::Placed { x: 0, y: 0, width: w, height: h, first: true }], cell);
                let mut wm = Wm::new(layout.cols, layout.rows);
                wm.touch = true;
                wm.relayout(layout, scale);
                wm.set_safe(safe);
                let all = Rect::new(0, 0, wm.desk.cols, wm.desk.rows);
                let case = format!("{}x{} at {} %, safe area {:?}", w, h, scale, safe);
                wm.desk.add(pixels(1, "panelgrid", 320, 176));
                wm.desk.add(text(2, "fm"));
                wm.show_keyboard(false);
                assert!(wm.keyboard_panel().is_some(), "{}", case);
                // Asks that cannot be granted: a text window, a screen that is not there.
                assert!(wm.ask_whole(2, 0, None).is_err() && wm.ask_whole(1, 1, None).is_err() && wm.ask_whole(9, 0, None).is_err(), "{}", case);
                // Refused by Esc, by Enter on Refuse (chosen first), by a press on Refuse and by a press outside the question.
                for refuse in 0..4 {
                    assert_eq!(wm.ask_whole(1, 0, None), Ok(false), "{}", case);
                    assert!(wm.status().starts_with("MODE=GRANT") && wm.status().contains(" GRANT=1@0"), "{}: {}", case, wm.status());
                    let (lines, _) = draw_whole(&mut wm);
                    assert!(lines.iter().any(|l| l.contains("Whole screen")) && lines.iter().any(|l| l.contains("[ Allow ]") && l.contains("[ Refuse ]")), "{}", case);
                    assert!(lines.iter().any(|l| l.contains("\"panelgrid\" asks for all")), "{}: {:?}", case, lines);
                    assert!(wm.ask_whole(1, 0, None).is_err(), "one question at a time: {}", case);
                    match refuse {
                        0 => { wm.key(key(KEY_ESC)); }
                        1 => { wm.key(key(KEY_ENTER)); }
                        2 => { let (_, (x, y)) = grant_buttons(&wm); wm.pointer(x, y, 1, 0); wm.pointer(x, y, 0, 0); }
                        _ => { let v = wm.view(); wm.pointer(v.x, v.y + 2, 1, 0); wm.pointer(v.x, v.y + 2, 0, 0); }
                    }
                    assert_eq!(wm.whole_news.drain(..).collect::<Vec<_>>(), vec![Refused { id: 1 }], "{} ({})", case, refuse);
                    assert!(wm.desk.whole.is_none() && wm.status().starts_with("MODE=NORMAL"), "{}: {}", case, wm.status());
                }
                // Granted by Allow, with the keys or with a finger; each end gives the desk back.
                for end in 0..5 {
                    wm.ask_whole(1, 0, None).unwrap();
                    if end % 2 == 0 { wm.key(key(KEY_LEFT)); wm.key(key(KEY_ENTER)); } else {
                        let ((x, y), _) = grant_buttons(&wm);
                        assert_eq!(wm.pointer(x, y, 1, 0), Action::Redraw);
                        // The finger's lift goes to no program.
                        assert_eq!(wm.pointer(x, y, 0, 0), Action::Redraw, "{}", case);
                    }
                    assert_eq!(wm.whole_news.drain(..).collect::<Vec<_>>(), vec![Granted { id: 1, screen: 0, listed: false }], "{} ({})", case, end);
                    assert_eq!(wm.desk.focus(), Some(1), "{}", case);
                    assert_eq!(wm.desk.content(1), all, "the whole screen, its safe area's margins too: {}", case);
                    assert!(wm.status().contains(" WHOLE=1") && wm.keyboard_panel().is_none() && wm.icon().is_none(), "{}: {}", case, wm.status());
                    let (lines, owner) = draw_whole(&mut wm);
                    let top = wm.desk.windows.len() as u16;
                    assert!(owner.iter().all(|&tag| tag == top), "every cell shows the window's pixels: {}", case);
                    assert!(lines.iter().all(|l| l.chars().all(|c| c == ' ')), "no bar, frame or key over it: {}", case);
                    // The pointer anywhere on it, and the keys, go to its program.
                    assert_eq!(wm.pointer(0, 0, 1, 0), Action::Pointer { id: 1, x: 0, y: 0, buttons: 1, wheel: 0, across: 0 }, "{}", case);
                    let (cx, cy) = (wm.desk.cols - 1, wm.desk.rows - 1);
                    assert_eq!(wm.pointer(cx, cy, 0, 0), Action::Pointer { id: 1, x: cx, y: cy, buttons: 0, wheel: 0, across: 0 }, "{}", case);
                    assert_eq!(wm.key(chr('n')), Action::Forward, "{}", case);
                    // A finger held on it when the grant ends: the release goes elsewhere, and the next press must be one.
                    wm.pointer(5, 5, 1, 0);
                    let why = match end {
                        0 => { assert_eq!(wm.key(alt_char('f')), Action::Redraw); "a key of wm" }
                        1 => { assert!(wm.end_whole("asleep")); "asleep" }
                        2 => { assert!(wm.remove(1).is_some()); wm.desk.add(pixels(1, "panelgrid", 320, 176)); "the window closed" }
                        3 => {
                            if safe.is_some() { wm.set_safe(None); wm.set_safe(safe); } else { let laid = wm.desk.screens.clone(); wm.relayout(laid, scale); }
                            "the screens changed"
                        }
                        _ => { assert!(wm.end_whole("the program asked")); "the program asked" }
                    };
                    assert_eq!(wm.whole_news.drain(..).collect::<Vec<_>>(), vec![Ended { id: 1, why }], "{} ({})", case, end);
                    assert!(wm.desk.whole.is_none() && !wm.status().contains("WHOLE"), "{}", case);
                    assert!(wm.keyboard_panel().is_some(), "the keys come back: {}", case);
                    assert!(wm.desk.get(1).is_some_and(|w| !w.full), "{}", case);
                    // The first tap after: the top bar's "wm" opens the programs.
                    // A finger's press waits for its lift in touch mode (100005-APP-0197 item 4).
                    let first = wm.first();
                    wm.pointer(first.x + 1, first.y, 1, 0);
                    wm.pointer(first.x + 1, first.y, 0, 0);
                    assert!(wm.status().starts_with("MODE=MENU"), "the first tap after the end ({}): {}: {}", why, case, wm.status());
                    wm.key(key(KEY_ESC));
                    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", case);
                }
                // A question the top bar closes is a refusal; one open while the screens change, too.
                wm.ask_whole(1, 0, None).unwrap();
                let first = wm.first();
                wm.pointer(first.x + 1, first.y, 1, 0);
                wm.pointer(first.x + 1, first.y, 0, 0);
                assert_eq!(wm.whole_news.drain(..).collect::<Vec<_>>(), vec![Refused { id: 1 }], "{}", case);
                wm.key(key(KEY_ESC));
                wm.ask_whole(1, 0, None).unwrap();
                let laid = wm.desk.screens.clone();
                wm.relayout(laid, scale);
                assert_eq!(wm.whole_news.drain(..).collect::<Vec<_>>(), vec![Refused { id: 1 }], "{}", case);
                // While another dialog is open, or another window has a whole screen, the ask waits for another time.
                wm.key(alt_char('r'));
                assert_eq!(wm.ask_whole(1, 0, None), Err("wm is asking something else"), "{}", case);
                wm.key(key(KEY_ESC));
                wm.desk.add(pixels(3, "pixwin", 64, 64));
                wm.ask_whole(3, 0, None).unwrap();
                wm.key(key(KEY_RIGHT));
                wm.key(key(KEY_ENTER));
                assert_eq!(wm.ask_whole(1, 0, None), Err("another window has a whole screen"), "{}", case);
                assert_eq!(wm.ask_whole(3, 0, None), Ok(true), "asked again, it keeps it: {}", case);
                assert!(wm.status().starts_with("MODE=NORMAL"), "{}", case);
            }
        }
    }
}

// 100005-APP-0213: the owner's list in data/wm.conf: a program named there gets the whole screen it asks for without the
// question, by its task's name; any other program, or one whose name wm could not learn, is asked about.
#[test]
fn a_program_on_the_owners_list_gets_a_whole_screen_without_the_question() {
    use desk::WholeNews::*;
    let (none, problems) = background::Config::parse("whole-screen = none\n");
    assert!(problems.is_empty() && none.whole.is_empty(), "{:?}", problems);
    let (listed, problems) = background::Config::parse("whole-screen = panelgrid, cam_test-2\n");
    assert!(problems.is_empty(), "{:?}", problems);
    assert_eq!(listed.whole, vec![String::from("panelgrid"), String::from("cam_test-2")]);
    assert!(listed.format().ends_with("\nwhole-screen = panelgrid, cam_test-2\n"), "{}", listed.format());
    assert_eq!(background::Config::parse(&listed.format()).0, listed);
    assert!(listed.whole_listed("panelgrid") && !listed.whole_listed("panel") && !listed.whole_listed("Panelgrid"));
    for wrong in ["whole-screen = pan grid", "whole-screen = a,,b", "whole-screen = seventeen-letters", "whole-screen = data/x", "whole-screen ="] {
        let (config, problems) = background::Config::parse(wrong);
        assert!(problems.len() == 1 && config.whole.is_empty(), "{}: {:?}", wrong, problems);
    }
    let layout = screens::from_pixels((1280, 800), &[screens::Placed { x: 0, y: 0, width: 1280, height: 800, first: true }], (8, 16));
    let mut wm = Wm::new(layout.cols, layout.rows);
    wm.relayout(layout, 100);
    wm.background = listed;
    wm.desk.add(pixels(1, "panelgrid", 320, 176));
    wm.desk.add(pixels(2, "pixwin", 64, 64));
    // Not on the list, or no name learnt: the question, as for everyone.
    for program in [Some("pixwin"), None] {
        assert_eq!(wm.ask_whole(2, 0, program), Ok(false), "{:?}", program);
        assert!(wm.status().starts_with("MODE=GRANT"), "{}", wm.status());
        wm.key(key(KEY_ESC));
        assert_eq!(wm.whole_news.drain(..).collect::<Vec<_>>(), vec![Refused { id: 2 }]);
    }
    // On the list: granted at once, in front over the whole screen, a press under way forgotten.
    wm.pointer(5, 5, 1, 0);
    assert_eq!(wm.ask_whole(1, 0, Some("panelgrid")), Ok(true));
    let news: Vec<_> = wm.whole_news.drain(..).collect();
    assert_eq!(news, vec![Granted { id: 1, screen: 0, listed: true }]);
    assert_eq!(format!("{}", news[0]), "WHOLE 1 GRANTED, SCREEN 0, ON THE OWNER'S LIST");
    assert!(wm.status().starts_with("MODE=NORMAL") && wm.status().contains(" WHOLE=1"), "{}", wm.status());
    assert_eq!((wm.desk.focus(), wm.desk.content(1)), (Some(1), Rect::new(0, 0, wm.desk.cols, wm.desk.rows)));
    // The way out is the same: a key of wm gives the desk back.
    assert_eq!(wm.key(alt_char('f')), Action::Redraw);
    assert_eq!(wm.whole_news.drain(..).collect::<Vec<_>>(), vec![Ended { id: 1, why: "a key of wm" }]);
    // While wm asks something else, a listed program waits too.
    wm.key(alt_char('r'));
    assert_eq!(wm.ask_whole(1, 0, Some("panelgrid")), Err("wm is asking something else"));
    wm.key(key(KEY_ESC));
}

#[test]
fn a_whole_screen_leaves_the_other_screen_to_the_desk() {
    use desk::WholeNews::*;
    let two = [screens::Placed { x: 0, y: 0, width: 1280, height: 800, first: true }, screens::Placed { x: 1280, y: 0, width: 720, height: 1600, first: false }];
    let layout = screens::from_pixels((2000, 1600), &two, (8, 16));
    let second = layout.screens[1];
    let mut wm = Wm::new(layout.cols, layout.rows);
    wm.relayout(layout, 100);
    wm.desk.add(pixels(1, "panelgrid", 320, 176));
    wm.desk.add(text(2, "fm"));
    assert_eq!(wm.desk.screen_of(wm.desk.get(2).unwrap().rect), 0);
    // The question shows on the screen asked for.
    wm.ask_whole(1, 1, None).unwrap();
    assert_eq!(wm.view(), second);
    let ((x, y), _) = grant_buttons(&wm);
    assert!(second.contains(x, y));
    wm.pointer(x, y, 1, 0);
    wm.pointer(x, y, 0, 0);
    assert_eq!(wm.whole_news.drain(..).collect::<Vec<_>>(), vec![Granted { id: 1, screen: 1, listed: false }]);
    assert_eq!(wm.desk.content(1), second);
    let (lines, owner) = draw_whole(&mut wm);
    let cols = wm.desk.cols;
    assert!((second.y..second.bottom()).all(|y| (second.x..second.right()).all(|x| owner[y * cols + x] == 2)), "the second screen is the window's");
    assert!(lines[0].chars().take(8).collect::<String>().contains("wm"), "the first keeps its bars: {}", lines[0].chars().take(40).collect::<String>());
    // The first screen answers: its window takes the keys, the top bar opens the programs; the grant stays.
    let fm = wm.desk.get(2).unwrap().rect;
    assert_eq!(wm.pointer(fm.x + 3, fm.y + 3, 1, 0), Action::Pointer { id: 2, x: 2, y: 2, buttons: 1, wheel: 0, across: 0 });
    wm.pointer(fm.x + 3, fm.y + 3, 0, 0);
    assert_eq!(wm.desk.focus(), Some(2));
    assert_eq!(wm.key(chr('q')), Action::Forward);
    wm.pointer(1, 0, 1, 0);
    assert!(wm.status().starts_with("MODE=MENU") && wm.status().contains(" WHOLE=1"), "{}", wm.status());
    wm.pointer(1, 0, 0, 0);
    wm.key(key(KEY_ESC));
    // A press on the second screen brings the window back in front, and goes to it.
    assert_eq!(wm.pointer(second.x, second.y + 10, 1, 0), Action::Pointer { id: 1, x: 0, y: 10, buttons: 1, wheel: 0, across: 0 });
    wm.pointer(second.x, second.y + 10, 0, 0);
    assert_eq!(wm.desk.focus(), Some(1));
    // A screen gone ends it.
    wm.relayout(screens::layout((160, 50), &[]), 100);
    assert_eq!(wm.whole_news.drain(..).collect::<Vec<_>>(), vec![Ended { id: 1, why: "the screens changed" }]);
    assert!(wm.desk.whole.is_none());
}

#[test]
fn the_window_in_front_opens_the_keys_for_its_field_and_no_other_does() {
    // window.wit 2.1's mark (100005-KRN-0412), as main.rs passes it: the window in front's, if it set it.
    let mut wm = Wm::new(90, 103);
    wm.touch = true;
    wm.desk.add(text(1, "edit"));
    wm.desk.add(text(2, "shell"));
    assert!(!wm.keyboard.open);
    assert!(!wm.text_wanted(Some(1)) && !wm.keyboard.open, "a window behind cannot open the keys");
    assert!(wm.text_wanted(Some(2)) && wm.keyboard.open && wm.keyboard_panel().is_some(), "the window in front opens them");
    assert!(!wm.text_wanted(Some(2)) && wm.keyboard.open, "the same mark again changes nothing");
    assert!(wm.text_wanted(None) && !wm.keyboard.open, "its mark cleared hides them");
    // The user hid them for the field: hidden while the mark stays, open when it comes again.
    wm.text_wanted(Some(2));
    wm.hide_keyboard();
    assert!(!wm.text_wanted(Some(2)) && !wm.keyboard.open);
    wm.text_wanted(None);
    assert!(wm.text_wanted(Some(2)) && wm.keyboard.open);
    // Another window brought in front without the mark: they hide.
    wm.desk.raise(1);
    assert!(wm.text_wanted(None) && !wm.keyboard.open);
    // Keys the user opened by their icon stay when no field wants them.
    wm.show_keyboard(false);
    wm.desk.raise(2);
    wm.text_wanted(Some(2));
    wm.desk.raise(1);
    wm.text_wanted(None);
    assert!(wm.keyboard.open, "the user's own keys");
    wm.hide_keyboard();
    // Under a dialog of wm a program's mark opens nothing; out of touch mode there are no keys.
    wm.key(alt_char('r'));
    assert!(wm.status().starts_with("MODE=RUN"), "{}", wm.status());
    wm.key(key(KEY_ESC));
    let mut wm = Wm::new(90, 103);
    wm.desk.add(text(1, "edit"));
    wm.text_wanted(Some(1));
    assert!(!wm.keyboard.open, "no touch mode");
}

#[test]
fn a_whole_screen_comes_from_wms_own_state_and_ends_by_the_programs_end_and_the_menu_key() {
    use desk::WholeNews::*;
    use window::{bytes, Grant, Kind, Surface};
    let layout = screens::from_pixels((720, 1650), &[screens::Placed { x: 0, y: 0, width: 720, height: 1650, first: true }], (8, 16));
    let mut wm = Wm::new(layout.cols, layout.rows);
    wm.touch = true;
    wm.relayout(layout, 100);
    wm.desk.add(pixels(1, "panelgrid", 320, 176));
    // A program that writes a grant into its own header has none: wm reads no grant from a header (100005-KRN-0413).
    #[repr(align(4096))]
    struct Page([u8; 4096]);
    let mut memory: Vec<Page> = (0..bytes(Kind::Pixels, 720, 1650).div_ceil(4096)).map(|_| Page([0; 4096])).collect();
    let surface = unsafe { Surface::new(memory.as_mut_ptr().cast::<u8>(), memory.len() * 4096) };
    surface.init(Kind::Pixels, 720, 1650, "panelgrid");
    surface.set_grant(Some(Grant { screen: 0, width: 720, height: 1650, generation: 0 }));
    assert_eq!(wm.whole(), None);
    assert_ne!(wm.desk.content(1), Rect::new(0, 0, wm.desk.cols, wm.desk.rows), "its frame, not the screen");
    // Its ask is a question; only the user's yes grants it.
    surface.ask_whole(Some(0));
    let (ask, _) = surface.whole_ask();
    wm.ask_whole(1, ask.unwrap(), None).unwrap();
    assert_eq!(wm.whole(), None, "asked, not granted");
    wm.key(key(KEY_LEFT));
    wm.key(key(KEY_ENTER));
    assert_eq!(wm.whole(), Some((1, 0)));
    assert_eq!(wm.whole_news.drain(..).collect::<Vec<_>>(), vec![Granted { id: 1, screen: 0, listed: false }]);
    // Ends: the program's 0 in its ask, the menu key (a phone's Power held, never the program's), the program's end.
    for (end, why) in [(0, "the program ended it"), (1, "the menu key"), (2, "the window closed")] {
        if wm.whole().is_none() { wm.ask_whole(1, 0, None).unwrap(); wm.key(key(KEY_LEFT)); wm.key(key(KEY_ENTER)); wm.whole_news.clear(); }
        assert_eq!(wm.whole(), Some((1, 0)));
        match end {
            0 => wm.drop_whole(1),
            1 => assert_eq!(wm.key(key(KEY_MENU)), Action::Redraw, "not forwarded"),
            _ => { wm.remove(1); }
        }
        assert_eq!(wm.whole_news.drain(..).collect::<Vec<_>>(), vec![Ended { id: 1, why }]);
        assert_eq!(wm.whole(), None);
    }
    // The program's 0 while the question is open: it closes as a refusal; the menu key without a grant goes on as before.
    wm.desk.add(pixels(1, "panelgrid", 320, 176));
    wm.ask_whole(1, 0, None).unwrap();
    wm.drop_whole(1);
    assert_eq!(wm.whole_news.drain(..).collect::<Vec<_>>(), vec![Refused { id: 1 }]);
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    assert_eq!(wm.key(key(KEY_MENU)), Action::Forward);
}

#[test]
fn a_finger_swipes_in_from_an_edge_or_holds_for_the_second_button() {
    use launcher::{edges, gesture, Edge, Gesture, EDGE_PX, HOLD_MS, SLOP_PX, SWIPE_PX};
    // The edges near a cell's middle, at 100 % (8 x 16) and 200 % (16 x 32) on the POCO's 720 x 1650.
    assert_eq!(edges(0, 50, (90, 103), (8, 16)), vec![Edge::Left]);
    assert_eq!(edges(2, 50, (90, 103), (8, 16)), vec![Edge::Left]);
    assert!(edges(3, 50, (90, 103), (8, 16)).is_empty(), "{} px", EDGE_PX);
    assert_eq!(edges(0, 102, (90, 103), (8, 16)), vec![Edge::Left, Edge::Bottom]);
    assert_eq!(edges(45, 0, (90, 103), (8, 16)), vec![Edge::Top]);
    assert!(edges(45, 1, (90, 103), (8, 16)).is_empty(), "a maximized window's title is no edge");
    assert_eq!(edges(0, 0, (45, 51), (16, 32)), vec![Edge::Left, Edge::Top]);
    assert!(edges(1, 1, (45, 51), (16, 32)).is_empty());
    // Undecided until `SWIPE_PX` in, mostly straight; a press once `SLOP_PX` any other way.
    let cell = (8, 16);
    assert_eq!(gesture(&[Edge::Left], (0, 50), (1, 50), cell), Gesture::Undecided);
    assert_eq!(gesture(&[Edge::Left], (0, 50), (7, 51), cell), Gesture::Undecided);
    assert_eq!(gesture(&[Edge::Left], (0, 50), (7, 52), cell), Gesture::Press, "less than twice as far in as across");
    assert_eq!(gesture(&[Edge::Left], (0, 50), (SWIPE_PX / 8, 51), cell), Gesture::Swipe(Edge::Left));
    assert_eq!(gesture(&[Edge::Left], (0, 50), (2, 56), cell), Gesture::Press, "down along the edge: a press");
    assert_eq!(gesture(&[Edge::Bottom], (45, 102), (46, 98), cell), Gesture::Swipe(Edge::Bottom));
    assert_eq!(gesture(&[Edge::Top], (45, 0), (45, 4), cell), Gesture::Swipe(Edge::Top));
    assert_eq!(gesture(&[Edge::Top], (45, 0), (40, 0), cell), Gesture::Press);
    assert_eq!(gesture(&[], (30, 30), (32, 31), cell), Gesture::Undecided, "within {} px", SLOP_PX);
    assert_eq!(gesture(&[], (30, 30), (33, 30), cell), Gesture::Press);

    // The POCO at 100 %, touch mode on: a window that comes fills the area between the bars; two of them.
    let mut wm = Wm::new(90, 103);
    (wm.scale, wm.touch) = (100, true);
    wm.programs = catalogue(&programs(false));
    let area = wm.desk.area();
    wm.adopt(text(1, "fm"));
    wm.adopt(text(2, "clock"));
    assert_eq!((rect(&wm.desk, 1), rect(&wm.desk, 2)), ((area.x, area.y, area.w, area.h), (area.x, area.y, area.w, area.h)));
    assert_eq!(wm.desk.focus(), Some(2));
    // Alt+Enter gives it its own frame back.
    assert_eq!(wm.key(alt(KEY_ENTER, '\0')), Action::Redraw);
    assert_ne!(rect(&wm.desk, 2), (area.x, area.y, area.w, area.h));
    assert_eq!(wm.key(alt(KEY_ENTER, '\0')), Action::Redraw);

    // From the left edge in: the launcher, the finger wm's until it lifts.
    assert_eq!(wm.pointer(0, 50, 1, 0), Action::Redraw);
    assert!(wm.status().ends_with(" FINGER=DOWN"), "{}", wm.status());
    assert_eq!(wm.pointer(5, 50, 1, 0), Action::Redraw);
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    assert_eq!(wm.pointer(9, 51, 1, 0), Action::Redraw);
    assert!(wm.status().starts_with("MODE=LAUNCHER") && wm.status().ends_with(" FINGER=WM"), "{}", wm.status());
    assert_eq!(wm.pointer(30, 51, 1, 0), Action::Redraw);
    assert_eq!(wm.pointer(30, 51, 0, 0), Action::Redraw);
    assert!(wm.status().starts_with("MODE=LAUNCHER") && !wm.status().contains("FINGER"), "{}", wm.status());
    wm.key(key(KEY_ESC));
    assert!(wm.owed.is_empty());

    // From the bottom up: the list of windows, a strip of entries a target high; a tap on fm's brings it to the front.
    wm.pointer(45, 102, 1, 0);
    wm.pointer(45, 99, 1, 0);
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    wm.pointer(46, 97, 1, 0);
    wm.pointer(46, 97, 0, 0);
    assert!(wm.status().starts_with("MODE=LIST"), "{}", wm.status());
    let (list, row) = (wm.list_area(), wm.list_row());
    assert_eq!((row, list.h), (5, 10));
    let fm = wm.desk.listing().iter().position(|(id, _)| *id == 1).unwrap();
    wm.pointer(list.x + 2, list.y + fm * row + 4, 1, 0);
    wm.pointer(list.x + 2, list.y + fm * row + 4, 0, 0);
    assert!(wm.status().starts_with("MODE=NORMAL") && wm.desk.focus() == Some(1), "{}", wm.status());
    let mut cells = vec![Cell::BLANK; 90 * 103];
    let mut grid = Grid::new(&mut cells, 90, 103);
    wm.key(alt_char('l'));
    wm.draw(&mut grid, &DARK, &mut |_, _, _| None, None);
    let line = |grid: &Grid, y: usize| (0..90).map(|x| grid.get(x, y).ch).collect::<String>();
    let list = wm.list_area();
    assert!(line(&grid, list.y + 2).contains("fm") && !line(&grid, list.y).contains("fm"), "the line in the entry's middle");
    wm.key(key(KEY_ESC));

    // From the top down: what waits for the user, MIND Hub's window.
    wm.pointer(45, 0, 1, 0);
    assert_eq!(wm.pointer(45, 4, 1, 0), Action::HubWindow);
    assert_eq!(wm.pointer(45, 4, 0, 0), Action::Redraw);
    assert!(wm.status().starts_with("MODE=NORMAL") && !wm.status().contains("FINGER"), "{}", wm.status());

    // A tap on the top bar's first item is given at its lift: the programs.
    assert_eq!(wm.pointer(1, 0, 1, 0), Action::Redraw);
    assert!(wm.status().starts_with("MODE=NORMAL"), "{}", wm.status());
    wm.pointer(1, 0, 0, 0);
    assert!(wm.status().starts_with("MODE=MENU"), "{}", wm.status());
    wm.key(key(KEY_ESC));

    // A tap on a window: its press owed, its release now, both at the cell it came down on.
    let inner = wm.desk.content(1);
    let (cx, cy) = (inner.x + 10, inner.y + 20);
    wm.now = 1_000;
    assert_eq!(wm.pointer(cx, cy, 1, 0), Action::Redraw);
    assert_eq!(wm.pointer(cx + 1, cy, 1, 0), Action::Redraw, "within the slop");
    assert_eq!(wm.pointer(cx + 1, cy, 0, 0), Action::Pointer { id: 1, x: 11, y: 20, buttons: 0, wheel: 0, across: 0 });
    assert_eq!(wm.owed.drain(..).collect::<Vec<_>>(), vec![Action::Pointer { id: 1, x: 10, y: 20, buttons: 1, wheel: 0, across: 0 }]);
    // A drag on it: the press owed, then the moves the window's.
    assert_eq!(wm.pointer(cx, cy, 1, 0), Action::Redraw);
    assert_eq!(wm.pointer(cx, cy + 4, 1, 0), Action::Pointer { id: 1, x: 10, y: 24, buttons: 1, wheel: 0, across: 0 });
    assert_eq!(wm.owed.drain(..).collect::<Vec<_>>(), vec![Action::Pointer { id: 1, x: 10, y: 20, buttons: 1, wheel: 0, across: 0 }]);
    assert_eq!(wm.pointer(cx, cy + 8, 0, 0), Action::Pointer { id: 1, x: 10, y: 28, buttons: 0, wheel: 0, across: 0 });
    // Held still for `HOLD_MS`: the second button at the lift, both its press and release owed at the cell it came down
    // on; a move within the slop after the hold kept, one past it letting the hold go.
    wm.now = 5_000;
    wm.pointer(cx, cy, 1, 0);
    wm.now += HOLD_MS - 1;
    assert!(!wm.tick());
    wm.now += 1;
    assert!(wm.tick());
    assert!(wm.status().ends_with(" FINGER=HELD"), "{}", wm.status());
    assert_eq!(wm.pointer(cx + 2, cy, 1, 0), Action::Redraw);
    assert_eq!(wm.pointer(cx + 2, cy, 0, 0), Action::Redraw);
    assert_eq!(wm.owed.drain(..).collect::<Vec<_>>(), vec![Action::Pointer { id: 1, x: 10, y: 20, buttons: 2, wheel: 0, across: 0 },
                                                         Action::Pointer { id: 1, x: 10, y: 20, buttons: 0, wheel: 0, across: 0 }]);
    wm.now = 7_000;
    wm.pointer(cx, cy, 1, 0);
    wm.now += HOLD_MS;
    assert!(wm.tick());
    assert_eq!(wm.pointer(cx + 3, cy, 1, 0), Action::Redraw);
    assert!(wm.status().ends_with(" FINGER=WM"), "{}", wm.status());
    assert_eq!(wm.pointer(cx + 3, cy, 0, 0), Action::Redraw);
    assert!(wm.owed.is_empty() && !wm.status().contains("FINGER"), "{}", wm.status());
    // A hold on a title is a press like any other: the drag moves the window.
    let title = wm.desk.get(1).unwrap().rect;
    wm.now = 9_000;
    wm.pointer(title.x + 20, title.y, 1, 0);
    wm.now += HOLD_MS;
    assert!(!wm.tick());
    wm.pointer(title.x + 20, title.y + 10, 1, 0);
    wm.pointer(title.x + 20, title.y + 10, 0, 0);
    assert!(wm.owed.is_empty());
    assert_ne!(rect(&wm.desk, 1), (area.x, area.y, area.w, area.h), "dragged off the maximized place");

    // On the desktop a hold opens the menu at once, where the finger is; its lift leaves it open.
    let mut wm = Wm::new(90, 103);
    (wm.scale, wm.touch) = (100, true);
    wm.programs = catalogue(&programs(false));
    wm.now = 1_000;
    wm.pointer(30, 40, 1, 0);
    wm.now += HOLD_MS;
    assert!(wm.tick());
    assert!(wm.status().starts_with("MODE=MENU") && wm.status().ends_with(" FINGER=WM"), "{}", wm.status());
    assert_eq!(wm.pointer(30, 40, 0, 0), Action::Redraw);
    assert!(wm.status().starts_with("MODE=MENU") && !wm.status().contains("FINGER"), "{}", wm.status());

    // Without touch mode nothing waits: a press reaches the window at once, and a window keeps its own place.
    let mut wm = Wm::new(90, 103);
    wm.adopt(text(1, "fm"));
    assert_ne!(rect(&wm.desk, 1), (area.x, area.y, area.w, area.h));
    let inner = wm.desk.content(1);
    assert!(matches!(wm.pointer(inner.x + 1, inner.y + 1, 1, 0), Action::Pointer { id: 1, buttons: 1, .. }));
    wm.pointer(0, 50, 1, 0);
    assert!(!wm.status().contains("FINGER"), "{}", wm.status());
}

#[test]
fn a_program_may_ask_before_its_window_closes() {
    use closing::{Closing, Turn, TAKEN_MS};
    use window::{STATE_ASKS, STATE_CLOSE, STATE_SHOWN};
    // Told, taken, asking, answered: each is seen once, and one that took the close is not one that asks yet.
    let mut one = Closing::Told;
    let last = TAKEN_MS + 100;
    let turns: Vec<_> = [(STATE_CLOSE, 0), (STATE_CLOSE, 90), (STATE_ASKS, 100), (STATE_ASKS, last - 1), (STATE_ASKS, last), (STATE_ASKS, last + 9), (STATE_SHOWN, 900), (STATE_SHOWN, 910)]
        .iter().map(|&(state, now)| one.step(state, now, true)).collect();
    assert_eq!((turns, one), (vec![None, None, None, None, Some(Turn::Asks), None, Some(Turn::Stays), None], Closing::No));
    // Its program has ended, and its window goes a moment later.
    let mut one = Closing::Took(0);
    assert_eq!((one.step(STATE_ASKS, 9000, false), one), (None, Closing::Took(0)));
    // It may stay before wm saw it ask, and is told again while it asks.
    for mut one in [Closing::Told, Closing::Took(5)] { assert_eq!((one.step(STATE_SHOWN, 6, true), one), (Some(Turn::Stays), Closing::No)); }
    let mut one = Closing::Asks;
    assert_eq!((one.step(STATE_CLOSE, 0, true), one.step(STATE_ASKS, 1, true), one), (None, None, Closing::Asks));
    // One that wm did not close asks nothing, whatever it writes.
    let mut one = Closing::No;
    for state in [STATE_ASKS, STATE_CLOSE, STATE_ASKS, 77, STATE_SHOWN] { assert_eq!((one.step(state, 9000, true), one), (None, Closing::No)); }
}

#[test]
fn settings_tabs_match_every_drawn_cell_and_dismiss_works_by_touch() {
    use settings::{layout, Outcome, Settings, PAGES};
    let config = background::Config::default();
    for cols in 40..=85 {
        let l = layout((cols, 51));
        for i in 0..PAGES.len() {
            let (x, y, w) = l.page_at(i);
            for col in x..x + w { assert_eq!(l.page_of(col, y), Some(i), "{cols} columns, cell {col}"); }
            if i % l.columns == l.columns - 1 { assert_eq!(x + w, l.pages.right()); }
        }
    }
    for (cols, rows) in [(40, 20), (45, 51), (103, 22), (160, 50)] {
        let mut s = Settings::new(&config, (cols, rows));
        let l = s.layout();
        let button = l.dismiss();
        assert!(button.y >= l.page.bottom() && button.right() <= l.window.inner().right());
        let mut cells = vec![Cell::BLANK; cols * rows];
        let mut grid = Grid::new(&mut cells, cols, rows);
        s.draw(&mut grid, &DARK, &config);
        let label = |grid: &Grid<'_>| (button.x..button.right()).map(|x| grid.get(x, button.y).ch).collect::<String>();
        assert!(label(&grid).contains("Close"));
        let (x, y) = (button.right() - 1, button.bottom() - 1);
        s.press(x, y);
        assert_eq!(s.release(x - settings::SWIPE, y, &config), Outcome::Stay);
        s.key(key(KEY_ENTER), &config);
        s.key(key(KEY_DOWN), &config);
        s.key(key(KEY_ENTER), &config);
        assert!(s.browser.is_some());
        s.draw(&mut grid, &DARK, &config);
        assert!(label(&grid).contains("Back"));
        assert_eq!(s.click(x, y, &config), Outcome::Stay);
        assert!(s.browser.is_none());
        s.press(x, y);
        assert_eq!(s.release(x, y, &config), Outcome::Close);
    }
}

#[test]
fn settings_icon_fade_steps_on_both_pictures_by_key_and_touch() {
    use settings::{page_rows, Outcome, Settings, PICTURE};
    for picture in [background::Picture::Abstract, background::Picture::Aquarium] {
        for (cols, rows) in [(40, 20), (45, 51), (103, 22), (160, 50)] {
            let mut c = background::Config { picture: picture.clone(), ..Default::default() };
            let mut s = Settings::new(&c, (cols, rows));
            let ids = page_rows(&c, PICTURE);
            s.key(key(KEY_ENTER), &c);
            for _ in 1..ids.len() { s.key(key(KEY_DOWN), &c); }
            assert_eq!(Some(&s.row), ids.last());
            assert_eq!(settings::row_name(&c, s.row), "Icon fade");
            assert_eq!(c.icon_transparency, 0);
            assert_eq!(s.key(key(KEY_LEFT), &c), Outcome::Stay);
            for value in [25, 50, 75, 100] {
                let Outcome::Changed(next) = s.key(key(KEY_RIGHT), &c) else { panic!("missing step {value}") };
                c.icon_transparency = value;
                assert_eq!(next, c);
            }
            assert_eq!(s.key(key(KEY_RIGHT), &c), Outcome::Stay);
            let l = s.layout();
            let y = l.page.y + ids.len().min(l.rows_shown());
            let x = l.page.x + 12;
            let mut cells = vec![Cell::BLANK; cols * rows];
            let mut grid = Grid::new(&mut cells, cols, rows);
            s.draw(&mut grid, &DARK, &c);
            let line: String = (l.page.x..l.page.right()).map(|col| grid.get(col, y).ch).collect();
            assert!(line.starts_with("Icon fade   < 100% >"), "{line}");
            assert_eq!(grid.get(x, y).style, DARK.selected);
            let Outcome::Changed(lower) = s.click(x, y, &c) else { panic!("left arrow") };
            assert_eq!(lower.icon_transparency, 75);
            s.press(x, y);
            assert_eq!(s.release(x + settings::SWIPE, y, &lower), Outcome::Changed(c.clone()));
            let Outcome::Changed(first) = s.key(key(KEY_ENTER), &c) else { panic!("wrap") };
            assert_eq!(first.icon_transparency, 0);
        }
    }
}

#[test]
fn background_presets_in_the_programs_menu_apply_without_a_shell() {
    use background::Preset;
    let mut wm = Wm::new(120, 40);
    wm.programs = menu::with_backgrounds(menu::with_shell(catalogue(&programs(true))));
    for (index, preset) in [Preset::Aquarium, Preset::Text, Preset::Blobs].iter().copied().enumerate() {
        wm.key(alt_char('p'));
        wm.key(key(KEY_UP));
        wm.key(key(KEY_RIGHT));
        for _ in 0..index { wm.key(key(KEY_DOWN)); }
        assert!(wm.status().contains("MENU=Backgrounds>"), "{}", wm.status());
        let mut expected = wm.background.clone();
        expected.apply_preset(preset);
        assert_eq!(wm.key(key(KEY_ENTER)), Action::Settings(expected.clone()));
        assert_eq!(wm.background, expected);
        assert!(matches!(wm.mode, Mode::Normal));
    }
}

#[test]
fn a_background_applied_by_touch_or_pinned_then_reloaded_and_removed() {
    use background::{Config, Preset};
    let mut wm = Wm::new(45, 51);
    (wm.scale, wm.touch) = (200, true);
    wm.programs = menu::with_backgrounds(Vec::new());
    let entry = |wm: &Wm, index| {
        let Mode::Launcher(open) = &wm.mode else { panic!("{}", wm.status()) };
        open.entry(&open.layout_keys(wm.launcher_area(), wm.cell(), true), index).unwrap()
    };
    let touch = |wm: &mut Wm, r: Rect, hold: bool| {
        wm.now += 100;
        wm.pointer(r.x + 1, r.y + 1, 1, 0);
        if hold { wm.now += launcher::HOLD_MS; assert!(wm.tick()); }
        wm.pointer(r.x + 1, r.y + 1, 0, 0)
    };
    let backgrounds = |wm: &mut Wm| {
        wm.open_launcher();
        let group = entry(wm, 0);
        touch(wm, group, false);
        assert!(wm.status().contains("LAUNCHER=Backgrounds"), "{}", wm.status());
    };
    backgrounds(&mut wm);
    let text = entry(&wm, 1);
    let mut expected = wm.background.clone();
    expected.apply_preset(Preset::Text);
    assert_eq!(touch(&mut wm, text, false), Action::Settings(expected.clone()));
    for index in 0..3 {
        backgrounds(&mut wm);
        let row = entry(&wm, index);
        let Action::Pinned(config, _) = touch(&mut wm, row, true) else { panic!("{}", wm.status()) };
        expected.shortcuts = config.shortcuts.clone();
        assert_eq!(config, expected, "holding a shortcut must not apply the preset");
    }
    let (config, errors) = Config::parse(&wm.background.format());
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(config.shortcuts, expected.shortcuts);
    wm.background = config;
    assert_eq!(shortcuts::format(&wm.background.shortcuts), "Aqua+tilt: @background/aquarium, Text: @background/text, Blobs: @background/blobs");
    for (index, preset) in [Preset::Aquarium, Preset::Text, Preset::Blobs].iter().copied().enumerate() {
        let tile = wm.tiles()[index];
        let mut applied = wm.background.clone();
        applied.apply_preset(preset);
        assert_eq!(touch(&mut wm, tile, false), Action::Settings(applied));
        assert_eq!(wm.background.shortcuts, expected.shortcuts);
    }
    let tile = wm.tiles()[1];
    touch(&mut wm, tile, true);
    assert!(matches!(wm.mode, Mode::Unpin { index: 1, .. }));
    let (_, remove, _) = shortcuts::offer_rects(wm.launcher_area(), wm.cell());
    assert!(matches!(wm.pointer(remove.x + 1, remove.y + 1, 1, 0), Action::Pinned(..)));
    expected.shortcuts.remove(1);
    assert_eq!(wm.background.shortcuts, expected.shortcuts);
}

#[test]
fn a_background_shortcut_never_runs_a_program_named_like_it() {
    let root = menu::with_backgrounds(vec![Item::program("Text", "editor")]);
    let mut list = Vec::new();
    shortcuts::pin(&mut list, &root[0]).unwrap();
    shortcuts::pin(&mut list, &root[1].children[1]).unwrap();
    assert!(shortcuts::pin(&mut list, &root[1].children[1]).is_err());
    assert_eq!(shortcuts::find(&root, &list[0]), Some(&root[0]));
    assert_eq!(shortcuts::find(&root, &list[1]), Some(&root[1].children[1]));
    assert_eq!(shortcuts::find(&root[..1], &list[1]), None);
    assert_eq!(shortcuts::find(&root[1..], &list[0]), None);
}

#[test]
fn icon_fade_keeps_captions_and_press_feedback_and_round_trips() {
    use background::{Config, Preset};
    assert_eq!(shortcuts::tint(0xffffff, 0), 0x24405c);
    assert_eq!(shortcuts::tint(0x000000, 50), 0x12202e);
    assert_eq!(shortcuts::tint(0xab1234, 100), 0xab1234);
    assert!(!Config::parse("icon-transparency = 17\n").1.is_empty());
    let mut wm = Wm::new(45, 51);
    (wm.scale, wm.touch, wm.desk.background) = (200, true, true);
    wm.programs = menu::with_backgrounds(Vec::new());
    wm.background.apply_preset(Preset::Aquarium);
    shortcuts::pin(&mut wm.background.shortcuts, &wm.programs[0].children[1]).unwrap();
    let r = wm.tiles()[0];
    let mut cells = vec![Cell::BLANK; 45 * 51];
    let mut grid = Grid::new(&mut cells, 45, 51);
    for fade in [0, 25, 50, 75, 100] {
        wm.background.icon_transparency = fade;
        let (loaded, why) = Config::parse(&wm.background.format());
        assert!(why.is_empty(), "{why:?}");
        assert_eq!(loaded, wm.background);
        wm.draw(&mut grid, &DARK, &mut |_, _, _| None, None);
        let label: String = (r.x..r.right()).map(|x| grid.get(x, r.y + (r.h - 1) / 2).ch).collect();
        assert_eq!(label.trim(), "Text");
        let corner = grid.get(r.x, r.y);
        match fade {
            0 => assert_eq!(corner.style, tui::Style::new(0xffffff, 0x24405c)),
            100 => assert_eq!(corner, desk::BACKGROUND),
            _ => assert_eq!(corner, shortcuts::GLASS),
        }
    }
    wm.pointer(r.x, r.y, 1, 0);
    wm.draw(&mut grid, &DARK, &mut |_, _, _| None, None);
    assert_eq!(grid.get(r.x, r.y).style.bg, 0x4a7aa8);
    assert!(matches!(wm.pointer(r.x, r.y, 0, 0), Action::Settings(config) if config.icon_transparency == 100 && config.contrast == 0));
}

#[test]
fn status_hints_fit_the_phone_without_losing_pin_or_notice() {
    for cols in [40, 45, 60, 85, 102, 160] {
        let mut wm = Wm::new(cols, 51);
        wm.touch = true;
        wm.programs = menu::with_backgrounds(Vec::new());
        let mut cells = vec![Cell::BLANK; cols * 51];
        let mut grid = Grid::new(&mut cells, cols, 51);
        let mut status = |wm: &mut Wm| {
            wm.draw(&mut grid, &DARK, &mut |_, _, _| None, None);
            (0..cols).map(|x| grid.get(x, 50).ch).collect::<String>().trim_end().to_string()
        };
        assert_eq!(status(&mut wm), "No windows. Tap ≡ to open Programs");
        wm.open_launcher();
        let help = status(&mut wm);
        assert!(help.contains("Hold to pin") && (help.ends_with("scroll") || help.ends_with("closes")), "{cols} {help}");
        wm.notice = Some("Text is on the desk".into());
        assert_eq!(status(&mut wm), "Text is on the desk");
        wm.notice = None;
        wm.open_settings();
        let help = status(&mut wm);
        assert!(help.ends_with("immediately") || help.ends_with("closes"), "{cols} {help}");
    }
}

#[test]
fn text_preset_fits_the_clock_and_graphs_on_both_phone_axes() {
    let mut c = Config::phone_defaults();
    c.apply_preset(background::Preset::Text);
    c.seconds = true;
    c.battery = true;
    let info = Info { seconds: Some(3600), date: Some((2026, 12, 29)), cpu: &[20], ..Info::default() };
    for (w, h) in [(720, 1650), (1648, 720), (656, 1408), (1456, 608)] {
        for unit in [1, 2] {
            let (fw, fh) = (w / unit, h / unit);
            let ((x, y, width, height), clock, text) = layout(&c, fw, fh, unit, 200).unwrap();
            assert!(x >= 64 / unit && y >= 64 / unit && x + width <= fw - 64 / unit && y + height <= fh - 64 / unit);
            assert!(clock > 0 && text > 0 && width >= 64 * clock && width >= 192 * text);
            let mut frame = vec![0; fw * fh];
            overlay(&mut frame, fw, fh, unit, 200, &c, &info, &glyph);
            let line_lit = |a: usize, b: usize| frame[a * fw..b * fw].contains(&background::ink(c.info).0);
            assert!(line_lit(y, y + 16 * clock), "clock");
            assert!(line_lit(y + height - 16 * text, y + height), "network legend");
            assert!(frame[(fh - 32 / unit) * fw..].iter().all(|&v| v == 0), "status bar");
        }
    }
    assert_eq!(layout(&c, 1920, 1080, 1, 200).map(|(_, b, s)| (b, s)), Some((12, 4)));
    c.time_size = 50;
    c.text_size = 300;
    overlay(&mut vec![0; 1920 * 1080], 1920, 1080, 1, 100, &c, &info, &glyph);
    assert_eq!((c.time_size, c.text_size), (50, 300));
}

#[test]
fn portrait_touch_keys_leave_the_whole_network_legend_visible() {
    let mut c = Config::phone_defaults();
    c.apply_preset(background::Preset::Text);
    for (cols, rows, scale) in [(45, 51, 200), (41, 45, 200), (60, 66, 150), (90, 95, 100)] {
        let mut wm = Wm::new(cols, rows);
        wm.scale = scale;
        assert_eq!(wm.wallpaper_bounds(), wm.first());
        wm.touch = true;
        let bounds = wm.wallpaper_bounds();
        let (cw, ch) = wm.cell();
        let ((_, y, _, h), _, _) = layout(&c, bounds.w * cw, bounds.h * ch, 1, scale as usize).unwrap();
        assert!(y + h < wm.keyboard_icon().unwrap().y * ch);
        assert!(y + h < wm.icon().unwrap().y * ch);
    }
    let mut wide = Wm::new(103, 22);
    wide.touch = true;
    wide.scale = 200;
    assert_eq!(wide.wallpaper_bounds(), wide.first());
}
