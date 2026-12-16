//! 100005-MOB-0043: a frost report through the tablet ABI, libmind and wm. The syscall boundary is a single word.
#![allow(dead_code)]
extern crate alloc;
#[path = "../common/abi.rs"] mod abi;
#[path = "../nvt_ts/src/report.rs"] mod report;
#[path = "../libmind/src/input.rs"] pub mod input;
#[path = "../libmind/src/keys.rs"] mod keys;
#[path = "../libmind/src/util.rs"] mod util;
#[path = "../libmind/src/tui/mod.rs"] mod tui;
#[path = "../libmind/src/inflate.rs"] mod inflate;
#[path = "../libmind/src/png.rs"] mod png;
#[path = "../libmind/src/jpeg.rs"] mod jpeg;
#[path = "../libmind/src/jpegdec.rs"] mod jpegdec;
#[path = "../wm/src/keyboard.rs"] mod keyboard;
#[path = "../wm/src/desk.rs"] mod desk;
#[path = "../tools/jr510_uboot/phone_keys.rs"] mod phone_keys;
#[path = "../wm/src/launcher.rs"] mod launcher;
#[path = "../wm/src/shortcuts.rs"] mod shortcuts;
#[path = "../wm/src/menu.rs"] mod menu;
#[path = "../wm/src/scale.rs"] mod scale;
#[path = "../wm/src/screens.rs"] mod screens;
#[path = "../wm/src/pointer.rs"] mod pointer;
#[path = "../wm/src/aquarium/mod.rs"] mod aquarium;
#[path = "../wm/src/background.rs"] mod background;
#[path = "../wm/src/settings.rs"] mod settings;
#[path = "../shell/src/proxymode.rs"] mod proxymode;
#[path = "../improve/app/src/waiting.rs"] mod waiting;

mod sys {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static WORD: AtomicUsize = AtomicUsize::new(0);
    pub fn submit(word: usize) { assert_eq!(WORD.swap(word, Ordering::Relaxed), 0); }
    pub fn call(number: usize, _: usize, _: usize) -> usize {
        assert_eq!(number, crate::abi::SYSCALL_READ_INPUT);
        WORD.swap(0, Ordering::Relaxed)
    }
    pub type Result<T> = core::result::Result<T, ()>;
    pub fn check(_: usize) -> Result<usize> { unreachable!() }
}
mod windowed {
    pub fn active() -> bool { false }
    pub fn event() -> usize { unreachable!() }
    pub fn resize_pending() -> bool { unreachable!() }
}
mod time { pub fn sleep(_: usize) { unreachable!() } }
mod process { pub fn exit() -> ! { unreachable!() } }

const SIZE: (usize, usize) = (720, 1650);

fn packet(state: u8, x: u16, y: u16) -> [u8; report::BYTES] {
    let mut raw = [0; report::BYTES];
    raw[..6].copy_from_slice(&[8 | state, (x >> 4) as u8, (y >> 4) as u8,
        ((x & 15) << 4 | (y & 15)) as u8, 3, 20]);
    raw[report::BYTES - 1] = report::checksum(&raw);
    raw
}

fn deliver(wm: &mut desk::Wm, pen: &mut report::Pointer, raw: [u8; report::BYTES]) -> Option<(usize, usize, u8)> {
    let report::Report::Fingers(points, n) = report::parse(&raw, pen.x_max, pen.y_max) else { return None };
    pen.feed(&points[..n], &mut |m| {
        sys::submit(abi::pointer_absolute(if m.pressed { abi::POINTER_LEFT } else { 0 }, m.x, m.y, 0));
    });
    let input::Input::Pointer(p) = input::read_input()? else { panic!("a contact must be a pointer") };
    wm.pointer_scroll(p.x, p.y, p.buttons, p.wheel, p.across);
    Some((p.x, p.y, p.buttons))
}

#[test]
fn a_frost_tap_opens_and_closes_the_top_menu_and_a_drag_moves_a_title() {
    // Terminal::scaled centres the grid. A two-pixel remainder leaves one pixel on either edge of the screen.
    let scale = scale::resolve(None, SIZE);
    let cell = scale::cell(scale);
    let (cols, rows) = scale::cells(scale, SIZE);
    let (w, h) = (cols * cell.0, rows * cell.1);
    assert_eq!((cols, rows, cell), (90, 103, (8, 16)));
    input::pointer_area_cells(SIZE, (SIZE.0 - w) / 2, (SIZE.1 - h) / 2, w, h, cell);
    let mut wm = desk::Wm::new(cols, rows);
    wm.programs = menu::catalogue(&[("fm".to_string(), menu::Kind::Window)]);
    let mut pen = report::Pointer::new(SIZE.0 as u16, SIZE.1 as u16, abi::POINTER_SCALE);
    let up = [0; report::BYTES];
    let mut bad = packet(1, 12, 8);
    bad[3] ^= 1;
    assert_eq!(deliver(&mut wm, &mut pen, bad), None);
    assert!(matches!(wm.mode, desk::Mode::Normal));
    for (y, open) in [(8, true), (0, false)] {
        assert_eq!(deliver(&mut wm, &mut pen, packet(1, 12, y)), Some((1, 0, abi::POINTER_LEFT)));
        assert_eq!(deliver(&mut wm, &mut pen, packet(2, 12, y)), None);
        assert_eq!(deliver(&mut wm, &mut pen, up), Some((1, 0, 0)));
        assert_eq!(matches!(wm.mode, desk::Mode::Menu(_)), open);
    }
    wm.desk.add(desk::Win::new(1, 101, desk::Content::Text, (40, 20), "fm"));
    wm.desk.place(1, tui::Rect::new(5, 10, 42, 22));
    assert_eq!(deliver(&mut wm, &mut pen, packet(1, 124, 169)), Some((15, 10, abi::POINTER_LEFT)));
    assert_eq!(deliver(&mut wm, &mut pen, packet(2, 204, 329)), Some((25, 20, abi::POINTER_LEFT)));
    assert_eq!(deliver(&mut wm, &mut pen, up), Some((25, 20, 0)));
    let rect = wm.desk.get(1).unwrap().rect;
    assert_eq!((rect.x, rect.y), (15, 20));
    assert_eq!(deliver(&mut wm, &mut pen, packet(1, 719, 1649)), Some((89, 102, abi::POINTER_LEFT)));
    assert_eq!(deliver(&mut wm, &mut pen, up), Some((89, 102, 0)));
    assert_eq!(deliver(&mut wm, &mut pen, up), None);
}
