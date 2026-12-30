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
#[path = "../libmind/src/bmp.rs"] mod bmp;
#[path = "../libmind/src/jpeg.rs"] mod jpeg;
#[path = "../libmind/src/jpegdec.rs"] mod jpegdec;
#[path = "../wm/src/keyboard.rs"] mod keyboard;
#[path = "../wm/src/desk.rs"] mod desk;
#[path = "../tools/jr510_uboot/phone_keys.rs"] mod phone_keys;
#[path = "../tools/jr510_uboot/phone_status.rs"] mod phone_status;
#[path = "../common/panel_turn.rs"] mod panel_turn;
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
    deliver_turned(wm, pen, raw, 0)
}

fn deliver_turned(wm: &mut desk::Wm, pen: &mut report::Pointer, raw: [u8; report::BYTES], turn: u8) -> Option<(usize, usize, u8)> {
    let report::Report::Fingers(points, n) = report::parse(&raw, pen.x_max, pen.y_max) else { return None };
    pen.feed(&points[..n], &mut |m| {
        let (x, y) = panel_turn::touch(turn, abi::POINTER_SCALE, abi::POINTER_SCALE, m.x, m.y);
        sys::submit(abi::pointer_absolute(if m.pressed { abi::POINTER_LEFT } else { 0 }, x, y, 0));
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
    // Use the same input test because the pointer area and the pending tablet report are global.
    for turn in 0..4 {
        for scale in [100, 150, 200] { touch_horizon(turn, scale); }
    }
}

// 100005-MOB-0073: native panel contacts reach Motion and its last row even after a quarter turn at 200%.
fn touch_horizon(turn: u8, scale: u16) {
    use aquarium::{Horizon, Steering};
    let screen = panel_turn::size(turn, SIZE.0, SIZE.1);
    assert!(scale::fits(scale, screen));
    let (cols, rows) = scale::cells(scale, screen);
    let cell = scale::cell(scale);
    let origin = ((screen.0 - cols * cell.0) / 2, (screen.1 - rows * cell.1) / 2);
    input::pointer_area_cells(screen, origin.0, origin.1, cols * cell.0, rows * cell.1, cell);
    let mut wm = desk::Wm::new(cols, rows);
    wm.touch = true;
    wm.scale = scale;
    wm.tilt = true;
    wm.background.picture = background::Picture::Aquarium;
    let before = wm.background.clone();
    assert_eq!((before.aquarium.steer, before.aquarium.horizon), (Steering::Off, Horizon::Screen));
    wm.key(keys::Key(keys::event(0, 's' as u32, abi::MOD_ALT)));
    let mut pen = report::Pointer::new(SIZE.0 as u16, SIZE.1 as u16, abi::POINTER_SCALE);
    let mut gesture = |wm: &mut desk::Wm, from: (usize, usize), to: (usize, usize)| {
        for (state, (x, y)) in [(1, from), (2, to), (0, to)] {
            if state == 2 && from == to { continue; }
            let (px, py) = panel_turn::scan(turn, SIZE.0, SIZE.1,
                origin.0 + x * cell.0 + cell.0 / 2, origin.1 + y * cell.1 + cell.1 / 2);
            let raw = if state == 0 { [0; report::BYTES] } else { packet(state, px as u16, py as u16) };
            assert_eq!(deliver_turned(wm, &mut pen, raw, turn), Some((x, y, if state == 0 { 0 } else { abi::POINTER_LEFT })));
        }
    };
    let desk::Mode::Settings(s) = &wm.mode else { panic!() };
    let layout = s.layout();
    let (px, py, _) = layout.page_at(settings::MOTION);
    gesture(&mut wm, (px + 1, py), (px + 1, py));
    let (page, shown) = (layout.page, layout.rows_shown());
    let rows = settings::page_rows(&before, settings::MOTION);
    assert_eq!(rows.last(), Some(&settings::HORIZON_ROW));
    let end = rows.len().saturating_sub(shown);
    let first = |wm: &desk::Wm| {
        let desk::Mode::Settings(s) = &wm.mode else { panic!() };
        assert_eq!(s.page, settings::MOTION);
        s.first_shown(&wm.background, shown)
    };
    while first(&wm) != end {
        let start = first(&wm);
        gesture(&mut wm, (page.x + 2, page.y + shown), (page.x + 2, page.y + 1));
        assert!(first(&wm) > start);
    }
    assert_eq!(wm.background, before);
    let (x, y) = (page.x + 14, page.y + rows.len() - end);
    assert_eq!(rows[rows.len() - 2], settings::SWIM_ROW);
    let box_at = (page.x + 13, y - 1);
    let mut stops = before.clone();
    stops.aquarium.always_swim = false;
    gesture(&mut wm, box_at, box_at);
    assert_eq!(wm.background, stops);
    gesture(&mut wm, box_at, box_at);
    assert_eq!(wm.background, before);
    gesture(&mut wm, (x, y), (x + settings::SWIPE, y));
    let mut level = before.clone();
    level.aquarium.horizon = Horizon::Level;
    assert_eq!(wm.background, level);
    assert_eq!(background::Config::parse(&wm.background.format()), (level, Vec::new()));
    gesture(&mut wm, (x + settings::SWIPE, y), (x, y));
    assert_eq!(wm.background, before);
}

#[test]
fn the_wallpaper_date_and_its_shadow_clear_the_phones_bottom_row() {
    use background::{Backdrop, Config, Face, Place, layout_in};

    for turn in 0..4 {
        let pixels = panel_turn::size(turn, SIZE.0, SIZE.1);
        let (mut bg, problem) = Backdrop::new(Config::phone_defaults(), pixels, &mut |_| None);
        assert!(problem.is_none());
        for scale in [100, 150, 200] {
            let (cw, ch) = scale::cell(scale);
            let (cols, rows) = scale::cells(scale, pixels);
            let origin = ((pixels.0 % cw) / 2, (pixels.1 % ch) / 2);
            let mut wm = desk::Wm::new(cols, rows);
            wm.rescale(cols, rows, scale);
            bg.zoom = scale as usize;
            assert!(bg.place(background::Cells { origin, size: (cw, ch), cols, rows }).is_none());
            let info = background::Info { seconds: Some(43200), date: Some((2026, 12, 17)), ..Default::default() };
            let mut edges = panel_turn::Insets::board("panel=poco-c40", SIZE).turned(turn);
            for radius in [40, 68] {
                edges[4] = radius;
                wm.set_safe(Some(edges));
                let desk = wm.first();
                let bar = origin.1 + (desk.bottom() - 1) * ch;
                if turn == 0 && scale == 100 && radius == 40 {
                    let ((_, y, _, h), _, small) = layout_in(&bg.config, (0, 0, bg.width, bg.height), bg.unit, bg.zoom).unwrap();
                    assert!((y + h) * bg.unit > bar && (y + h - 16 * small) * bg.unit < bar + ch);
                }
                bg.area = Some(phone_status::wallpaper_area(desk, (cw, ch), origin));
                for place in [Place::BottomRight, Place::BottomLeft] {
                    for face in [Face::Digital, Face::Analog] {
                        let mut cfg = Config::phone_defaults();
                        cfg.place = place;
                        cfg.face = face;
                        if scale == 200 { cfg.seconds = false; }
                        let ((x, y, w, h), _, edge) = layout_in(&cfg, bg.info_area(), bg.unit, bg.zoom).expect("clock and date");
                        assert!((y + h + edge) * bg.unit <= bar, "turn {turn}, scale {scale}, radius {radius}");
                        assert!((x - edge) * bg.unit >= origin.0 + desk.x * cw);
                        assert!((x + w + edge) * bg.unit <= origin.0 + desk.right() * cw);
                        bg.config = cfg;
                        bg.render(&info, &|_| [0xff; 16]);
                        assert!(bg.over((x * bg.unit - origin.0) / cw, ((y + h - 1) * bg.unit - origin.1) / ch));
                        assert!((0..cols).all(|col| !bg.over(col, desk.bottom() - 1)));
                    }
                }
            }
        }
    }
}

#[test]
fn the_phone_indicators_miss_the_cutout_corners_controls_and_compositor_marks() {
    use phone_status::{Link, Status, Strip};
    use tui::{Cell, Grid};

    for turn in 0..4 {
        let pixels = panel_turn::size(turn, SIZE.0, SIZE.1);
        for scale in [100, 150, 200] {
            let (cw, ch) = scale::cell(scale);
            let (cols, rows) = scale::cells(scale, pixels);
            let (ox, oy) = ((pixels.0 % cw) / 2, (pixels.1 % ch) / 2);
            let mut edges = panel_turn::Insets::board("panel=poco-c40", SIZE).turned(turn);
            for radius in [40, 68] {
                edges[4] = radius;
                let mut wm = desk::Wm::new(cols, rows);
                wm.safe = Some(edges);
                wm.rescale(cols, rows, scale);
                let desk = wm.first();
                wm.set_safe(Some(edges));
                assert_eq!(wm.first(), desk);
                let strip = Strip::fit(pixels, (cw, ch), (ox, oy), edges, desk).expect("space for status");
                let mut cells = vec![Cell::BLANK; cols * rows];
                let mut grid = Grid::new(&mut cells, cols, rows);
                let full = Status { minute: Some(1439), link: Some(Link::Both), cpu: Some(100), battery: Some(100) };
                strip.draw_supply(&mut grid, full, false);
                let mut text = String::new();
                for y in 0..rows {
                    for x in 0..cols {
                        let c = grid.get(x, y);
                        if c == Cell::BLANK { continue; }
                        text.push(c.ch);
                        assert!(strip.first.contains(x, y) || strip.second.contains(x, y));
                        assert!(!desk.contains(x, y));
                        for i in [0, cw - 1] {
                            for j in [0, ch - 1] {
                                let (a, b) = panel_turn::scan(turn, SIZE.0, SIZE.1, ox + x * cw + i, oy + y * ch + j);
                                assert!(b < 80 + usize::from(strip.side && scale == 200) && (72..648).contains(&a) && !(304..416).contains(&a),
                                        "turn {turn}, scale {scale}, native ({a},{b})");
                                assert!(a < 618 || b > 24, "Effector or Link");
                            }
                        }
                    }
                }
                let compact = text.replace(' ', "");
                for expected in ["23:59", if strip.side { "USBWi-Fi" } else { "USB+WiFi" }, "CPU100%", "▮100%"] {
                    assert!(compact.contains(expected), "turn {turn}, scale {scale}, {compact}");
                }
                for (level, plugged, label) in [(10, false, "LOW"), (5, false, "LOW!"), (3, false, "PLUG!"), (0, true, "CPU")] {
                    let mut cells = vec![Cell::BLANK; cols * rows];
                    let mut grid = Grid::new(&mut cells, cols, rows);
                    strip.draw_supply(&mut grid, Status { battery: Some(level), ..full }, plugged);
                    let mut text = String::new();
                    for y in 0..rows {
                        for x in 0..cols {
                            let c = grid.get(x, y);
                            if c == Cell::BLANK { continue; }
                            assert!(strip.first.contains(x, y) || strip.second.contains(x, y));
                            text.push(c.ch);
                        }
                    }
                    let text = text.replace(' ', "");
                    assert!(text.contains(label) && text.contains(&format!("▮{level}%")), "{text}");
                    assert_eq!(text.contains("CPU"), plugged);
                }
                wm.set_safe(None);
                assert!(Strip::fit(pixels, (cw, ch), (ox, oy), edges, wm.first()).is_none());
            }
        }
    }
}

#[test]
fn the_status_does_not_guess_missing_values_or_reuse_samples() {
    use phone_status::{load, recent, Link, Status, Strip};
    use tui::{Cell, Grid, Rect};
    let mut old = None;
    assert_eq!(load(&mut old, Some((50, 50))), None);
    assert_eq!(load(&mut old, Some((75, 125))), Some(25));
    assert_eq!(load(&mut old, Some((75, 125))), None);
    assert_eq!(load(&mut old, Some((10, 180))), None);
    assert_eq!(load(&mut old, None), None);
    assert_eq!(load(&mut old, Some((20, 200))), None);
    assert_eq!(load(&mut old, Some((u64::MAX, 200))), Some(100));
    assert_eq!(Link::read(None, None), None);
    assert_eq!(Link::read(Some(false), None), Some(Link::Down));
    assert_eq!(Link::read(Some(true), Some(false)), Some(Link::Wired));
    assert_eq!(Link::read(None, Some(true)), Some(Link::Wifi));
    assert_eq!(Link::read(Some(true), Some(true)), Some(Link::Both));
    assert!(recent(0, 10_000) && recent(100, 0));
    assert!(!recent(101, 0) && !recent(45, 10_001));
    let safe = Rect::new(0, 5, 90, 95);
    assert_eq!(phone_status::margins(false, SIZE, None), None);
    let fallback = phone_status::margins(true, SIZE, None).unwrap();
    assert_eq!(fallback, [80, 0, 80, 0, 68]);
    assert!(Strip::fit(SIZE, (8, 16), (0, 1), fallback, safe).is_none());
    assert_eq!(phone_status::margins(true, (1650, 720), None), Some([0, 80, 0, 80, 68]));
    assert!(Strip::fit(SIZE, (8, 16), (0, 1), [0; 5], safe).is_none());
    assert!(Strip::fit((1080, 2400), (8, 16), (0, 1), [80, 0, 0, 0, 40], safe).is_none());
    let strip = Strip::fit(SIZE, (8, 16), (0, 1), [80, 0, 0, 0, 40], safe).unwrap();
    let mut cells = vec![Cell::BLANK; 90 * 103];
    let mut grid = Grid::new(&mut cells, 90, 103);
    strip.draw_supply(&mut grid, Status::default(), false);
    strip.draw_supply(&mut grid, Status { minute: Some(1440), cpu: Some(101), battery: Some(255), link: None }, false);
    assert!(cells.iter().all(|c| *c == Cell::BLANK));
}

#[test]
fn missed_margins_retry_only_the_read_and_stop_after_an_answer_or_turn() {
    let mut retry = phone_status::MarginRetry::default();
    let quiet = || panic!("unexpected display read");
    assert_eq!(retry.poll(0, quiet), None);
    retry.begin(10, true);
    for due in [2010, 6010, 14010, 30010, 60010, 90010] {
        assert_eq!(retry.poll(due - 1, quiet), None);
        let mut called = false;
        assert_eq!(retry.poll(due, || { called = true; None }), None);
        assert!(called);
    }
    let edges = [0, 80, 0, 0, 40];
    assert_eq!(retry.poll(120010, || Some(edges)), Some(edges));
    assert_eq!(retry.poll(160010, quiet), None);
    retry.begin(170000, true);
    assert_eq!(retry.poll(172000, || Some(edges)), Some(edges));
    retry.begin(180000, true);
    retry.begin(181000, false);
    assert_eq!(retry.poll(182000, quiet), None);
}
