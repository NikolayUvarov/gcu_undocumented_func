//! Host tests of window surfaces (libmind/src/window.rs, issue 157): the header the broker writes, what the manager
//! accepts from a program it cannot trust, the input queue and the changed rectangle; a surface drawn as a frame for
//! a recorder (issue u014); window.wit 2.1's bound by area and the header's fields for the keys and a whole screen
//! (100005-KRN-0412, 100005-KRN-0413).
#[allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[allow(dead_code)]
#[path = "../common/font16.rs"]
mod font16;
#[allow(dead_code)]
#[path = "../libmind/src/window.rs"]
mod window;

use window::{bytes, Kind, Surface, EVENTS, STATE_ASKS, STATE_CLOSE, STATE_HIDDEN, STATE_SHOWN};

#[allow(dead_code)]
#[repr(align(4096))]
struct Page([u8; 4096]);

fn region(len: usize) -> Vec<Page> { (0..len.div_ceil(4096)).map(|_| Page([0; 4096])).collect() }
fn surface(memory: &mut [Page]) -> Surface { unsafe { Surface::new(memory.as_mut_ptr().cast::<u8>(), memory.len() * 4096) } }
fn raw(memory: &mut [Page]) -> &mut [u8] { unsafe { core::slice::from_raw_parts_mut(memory.as_mut_ptr().cast::<u8>(), memory.len() * 4096) } }

#[test]
fn text_cells_title_and_damage() {
    let mut memory = region(bytes(Kind::Text, 24, 2));
    let s = surface(&mut memory);
    assert_eq!(s.check(), None, "no header yet");
    s.init(Kind::Text, 24, 2, "");
    assert_eq!(s.check(), Some((Kind::Text, 24, 2)));
    s.set_title("часы — clock");
    let mut title = [0u8; window::TITLE];
    let len = s.title(&mut title);
    assert_eq!(core::str::from_utf8(&title[..len]).unwrap(), "часы — clock");
    s.set_cell(3, 1, 'Ж', 0xFFFFFF, 0x000080);
    assert_eq!(s.cell(3, 1), Some(('Ж', 0xFFFFFF, 0x000080)));
    assert_eq!(s.cell(24, 0), None);
    let before = s.changes();
    s.changed(Some((20, 1, 10, 5)));
    assert_eq!(s.changes(), before + 1);
    assert_eq!(s.damage(), Some((20, 1, 4, 1)), "clipped to the surface");
}

#[test]
fn a_hostile_program_cannot_claim_more_than_the_memory() {
    let mut memory = region(bytes(Kind::Text, 24, 2));
    let s = surface(&mut memory);
    s.init(Kind::Text, 24, 2, "");
    assert!(!s.set_size(200, 100), "the program's own call refuses");
    // Written behind the library's back: a size beyond the memory, an unknown kind, a title without UTF-8.
    raw(&mut memory)[8..12].copy_from_slice(&(200u32 | 100 << 16).to_le_bytes());
    let s = surface(&mut memory);
    assert_eq!(s.check(), None);
    assert_eq!(s.cell(0, 0), None);
    raw(&mut memory)[8..12].copy_from_slice(&(24u32 | 2 << 16).to_le_bytes());
    raw(&mut memory)[4..8].copy_from_slice(&7u32.to_le_bytes());
    assert_eq!(surface(&mut memory).check(), None);
    raw(&mut memory)[4..8].copy_from_slice(&1u32.to_le_bytes());
    raw(&mut memory)[32..36].copy_from_slice(&[b'o', b'k', 0xFF, b'x']);
    let mut title = [0u8; window::TITLE];
    assert_eq!(surface(&mut memory).title(&mut title), 2);
}

#[test]
fn events_size_requests_and_state() {
    let mut memory = region(bytes(Kind::Pixels, 16, 16));
    let s = surface(&mut memory);
    s.init(Kind::Pixels, 16, 16, "p");
    for n in 0..EVENTS { assert!(s.push_event(n + 1)); }
    assert!(!s.push_event(99), "full");
    for n in 0..EVENTS { assert_eq!(s.event(), Some(n + 1)); }
    assert_eq!(s.event(), None);
    // A head counter nobody could have written is ignored.
    raw(&mut memory)[192..196].copy_from_slice(&1000u32.to_le_bytes());
    assert_eq!(surface(&mut memory).event(), None);
    let s = surface(&mut memory);
    s.ask_size(32, 8);
    assert_eq!(s.wanted(), Some((32, 8)));
    assert_eq!(s.wanted(), None, "taken once");
    s.set_state(STATE_CLOSE);
    assert_eq!(s.state(), STATE_CLOSE);
}

// window.wit 2.2 (000-KRN-0447): the program answers a close, and nothing else of the manager's.
#[test]
fn a_program_takes_a_close_and_stays() {
    let mut memory = region(bytes(Kind::Text, 4, 2));
    let s = surface(&mut memory);
    s.init(Kind::Text, 4, 2, "edit");
    assert!(!s.take_close() && !s.stay(), "nothing was closed");
    s.set_state(STATE_HIDDEN);
    assert!(!s.take_close() && s.state() == STATE_HIDDEN);
    s.set_state(STATE_CLOSE);
    assert!(!s.stay() && s.state() == STATE_CLOSE, "not taken yet");
    assert!(s.take_close() && s.state() == STATE_ASKS);
    assert!(!s.take_close(), "taken once");
    // Closed again while it asks: a new close to take, and no staying over it.
    s.set_state(STATE_CLOSE);
    assert!(!s.stay() && s.take_close());
    assert!(s.stay() && s.state() == STATE_SHOWN);
}

#[test]
fn cursor_resize_and_pixels() {
    // A text surface made for the screen's cells, drawn smaller: the size changes within the memory.
    let mut memory = region(bytes(Kind::Text, 80, 25));
    let s = surface(&mut memory);
    s.init(Kind::Text, 80, 25, "fm");
    assert!(s.fits(80, 25) && !s.fits(80, 40), "the memory is whole pages");
    assert!(s.set_size(40, 10));
    assert_eq!((s.size(), s.check()), ((40, 10), Some((Kind::Text, 40, 10))));
    assert_eq!(s.cursor(), None);
    s.set_cursor(Some((39, 9)));
    assert_eq!(s.cursor(), Some((39, 9)));
    assert!(s.set_size(20, 5));
    assert_eq!(s.cursor(), None, "a cursor outside the size is not shown");
    s.set_cursor(None);
    assert!(s.set_size(40, 10));
    assert_eq!(s.cursor(), None);
    // Pixels: the manager reads what the program wrote, inside the size only.
    let mut memory = region(bytes(Kind::Pixels, 8, 4));
    let p = surface(&mut memory);
    p.init(Kind::Pixels, 8, 4, "clock");
    unsafe { p.content().cast::<u32>().add(3 * 8 + 7).write(0x00A6E3A1); }
    assert_eq!(p.pixel(7, 3), Some(0x00A6E3A1));
    assert_eq!((p.pixel(8, 0), p.pixel(0, 4), s.pixel(0, 0)), (None, None, None), "outside, or not a pixel surface");
}

#[test]
fn a_surface_of_another_layout_is_refused() {
    // 205-KRN-0394: the broker writes layout 2; one without the field (window.wit 1.0) reads as 1 and is refused.
    let mut memory = region(bytes(Kind::Pixels, 32, 16));
    let s = surface(&mut memory);
    assert_eq!(s.layout(), None, "no header yet");
    s.init(Kind::Pixels, 32, 16, "");
    assert_eq!((s.layout(), s.check()), (Some(window::LAYOUT), Some((Kind::Pixels, 32, 16))));
    for (written, read) in [(0u32, 1u32), (1, 1), (3, 3)] {
        raw(&mut memory)[28..32].copy_from_slice(&written.to_le_bytes());
        let s = surface(&mut memory);
        assert_eq!((s.layout(), s.check(), s.pixel(0, 0)), (Some(read), None, None), "layout {written}");
    }
}

#[test]
fn pointer_events_of_a_window() {
    use abi::{event_key, pointer_absolute_fields, pointer_event, KEY_POINTER, POINTER_LEFT, POINTER_SCALE};
    let word = window::pointer_at(POINTER_LEFT, 77, 21, -1, 0);
    assert_eq!(event_key(word), KEY_POINTER);
    assert_eq!(window::pointer_position(word), Some((77, 21)));
    assert_eq!(pointer_absolute_fields(word), Some((POINTER_LEFT, 77, 21, -1)));
    assert_eq!(window::pointer_position(window::pointer_at(0, 300, 5000, 9, 0)), Some((300, POINTER_SCALE - 1)), "kept within the field");
    let side = window::MAX_SIDE;
    assert_eq!(window::pointer_position(window::pointer_at(0, side - 1, side - 1, 0, 0)), Some((side - 1, side - 1)), "a pixel window's last pixel (205-KRN-0394, 100005-KRN-0413)");
    assert_eq!(pointer_absolute_fields(window::pointer_at(0, 1, 2, 9, 0)), Some((0, 1, 2, 7)), "the wheel too");
    assert_eq!(abi::pointer_across(window::pointer_at(0, 1, 2, 0, -3)), -3, "the horizontal steps too (211-APP-0090)");
    // The kernel's mouse events carry motion, not a position.
    assert_eq!(window::pointer_position(pointer_event(0, 5, -3, 0)), None);
    assert_eq!(window::pointer_position(abi::POINTER_ABSOLUTE), None, "not a pointer event");
}

#[test]
fn a_surface_drawn_as_a_frame() {
    // Pixels as they are, cut at the frame's edge; the frame beyond the content black.
    let mut memory = region(bytes(Kind::Pixels, 8, 4));
    let p = surface(&mut memory);
    let mut frame = vec![7u32; 6 * 6];
    assert!(!p.draw(&mut frame, 6, 6), "no header yet");
    p.init(Kind::Pixels, 8, 4, "clock");
    for i in 0..32 { unsafe { p.content().cast::<u32>().add(i).write(i as u32 + 1); } }
    assert!(p.draw(&mut frame, 6, 6));
    assert_eq!(&frame[..6], &[1, 2, 3, 4, 5, 6]);
    assert_eq!(&frame[3 * 6..4 * 6], &[25, 26, 27, 28, 29, 30]);
    assert!(frame[4 * 6..].iter().all(|&px| px == 0), "below the content");
    // Text: each cell in the 8×16 font in its colours, as a window manager draws it.
    let mut memory = region(bytes(Kind::Text, 3, 2));
    let t = surface(&mut memory);
    t.init(Kind::Text, 3, 2, "top");
    t.set_cell(0, 0, 'T', 0xFFFFFF, 0x0000AA);
    t.set_cell(1, 1, 'ж', 0x00FF00, 0x000000);
    let (w, h) = (3 * 8, 2 * 16);
    let mut frame = vec![0u32; w * h];
    assert!(t.draw(&mut frame, w, h));
    for (cx, cy, ch, fg, bg) in [(0, 0, 'T', 0xFFFFFF, 0x0000AA), (1, 1, 'ж', 0x00FF00, 0)] {
        for (row, &bits) in font16::glyph(ch).iter().enumerate() {
            for col in 0..8 {
                let expected = if bits & (0x80 >> col) != 0 { fg } else { bg };
                assert_eq!(frame[(cy * 16 + row) * w + cx * 8 + col], expected, "{} at row {} column {}", ch, row, col);
            }
        }
    }
    assert!(frame.iter().any(|&px| px == 0xFFFFFF) && frame.iter().any(|&px| px == 0x00FF00));
    // A frame smaller than the cells: the cells cut at its edge.
    let mut small = vec![0u32; 12 * 20];
    assert!(t.draw(&mut small, 12, 20));
    assert_eq!(&small[..8], &frame[..8]);
    assert_eq!(small[19 * 12 + 11], frame[19 * w + 11]);
}

#[test]
fn a_pixel_surface_is_bounded_by_its_area() {
    use window::{fit_pixels, pixels_fit, MAX_AREA, MAX_BYTES};
    // The POCO's portrait raster and other phones' fit; 1920 × 1200's memory is the most (100005-KRN-0413).
    for (w, h) in [(720, 1650), (1650, 720), (1200, 1920), (1080, 1920), (1920, 1200), (4096, 1), (1, 4096), (1279, 799)] {
        assert!(pixels_fit(w, h), "{w}x{h}");
        assert!(bytes(Kind::Pixels, w, h) <= MAX_BYTES, "{w}x{h} in the memory of 1920x1200");
    }
    for (w, h) in [(4097, 1), (1, 4097), (1921, 1201), (2560, 1440), (0, 10), (10, 0)] { assert!(!pixels_fit(w, h), "{w}x{h}"); }
    assert_eq!(MAX_AREA, 1920 * 1200);
    // A size within the bound kept; a larger one shrunk alike on both sides, to the largest that fits.
    assert_eq!(fit_pixels(720, 1650), (720, 1650));
    assert_eq!(fit_pixels(0, 0), (1, 1));
    for (w, h) in [(2560, 1440), (3840, 2160), (5000, 300), (4096, 4096), (9000, 9000)] {
        let (a, b) = fit_pixels(w, h);
        let (cw, ch) = (w.min(window::MAX_SIDE), h.min(window::MAX_SIDE));
        assert!(pixels_fit(a, b), "{w}x{h} -> {a}x{b}");
        assert!(a * b > MAX_AREA * 99 / 100 || (a, b) == (cw, ch), "{w}x{h} -> {a}x{b}: near the most");
        assert!((a * ch).abs_diff(b * cw) <= cw + ch, "{w}x{h} -> {a}x{b}: the shape kept");
    }
    assert_eq!(fit_pixels(2560, 1440), (2024, 1138));
}

#[test]
fn the_headers_fields_are_inside_it_and_clear_of_each_other() {
    let fields = window::FIELDS;
    for &(name, at, len) in &fields {
        assert!(len > 0 && at + len <= window::HEADER, "{name} inside the header");
        assert_eq!(at % 4, 0, "{name} aligned");
    }
    for (i, &(a, at, len)) in fields.iter().enumerate() {
        for &(b, bt, blen) in &fields[i + 1..] { assert!(at + len <= bt || bt + blen <= at, "{a} and {b} overlap"); }
    }
    let at = |name: &str| fields.iter().find(|f| f.0 == name).map(|f| f.1).unwrap();
    // window.wit 2.1's places (100005-KRN-0412, 100005-KRN-0413): after the cursor, before the state, the screens after the events.
    assert_eq!([at("wants-text"), at("whole-ask"), at("whole-asks"), at("grant"), at("grant-raster"), at("grant-generation"), at("handed")], [100, 104, 108, 112, 116, 120, 124]);
    assert_eq!((at("state"), at("screens")), (128, 1024));
    assert_eq!(at("events") + window::EVENTS * 8, at("screens"));
}

#[test]
fn a_programs_text_mark_its_ask_and_the_managers_grant() {
    use window::{Grant, Screen, SCREENS};
    let mut memory = region(bytes(Kind::Pixels, 720, 1650));
    let s = surface(&mut memory);
    s.init(Kind::Pixels, 720, 1650, "panelgrid");
    // A fresh header is 2.0's behaviour: no mark, no ask, no grant, no screens.
    assert!(!s.wants_text());
    assert_eq!((s.whole_ask(), s.grant(), s.handed()), ((None, 0), None, 0));
    let mut screens = [Screen::default(); SCREENS];
    assert_eq!(s.screens(&mut screens), (0, 0));
    // The program's mark for the keys (100005-KRN-0412): exactly 1 is yes.
    s.set_wants_text(true);
    assert!(s.wants_text());
    s.set_wants_text(false);
    assert!(!s.wants_text());
    raw(&mut memory)[100..104].copy_from_slice(&7u32.to_le_bytes());
    let s = surface(&mut memory);
    assert!(!s.wants_text(), "another value is no");
    // The ask and its count (100005-KRN-0413).
    s.ask_whole(Some(1));
    assert_eq!(s.whole_ask(), (Some(1), 1));
    s.ask_whole(None);
    assert_eq!(s.whole_ask(), (None, 2));
    raw(&mut memory)[104..108].copy_from_slice(&9u32.to_le_bytes());
    let s = surface(&mut memory);
    assert_eq!(s.whole_ask().0, None, "a screen past the list is none");
    // The manager's screens: names cut where a character ends within 20 bytes, at most four.
    let list = [Screen::new("POCO-DSI", 720, 1650, 0), Screen::new("HDMI-A-1", 1920, 1080, 1), Screen::new("экран-длинное-имя", 1280, 800, 6)];
    s.set_screens(&list, 7);
    assert_eq!(s.screens(&mut screens), (3, 7));
    assert_eq!((screens[0].name(), screens[0].width, screens[0].height, screens[0].turns), ("POCO-DSI", 720, 1650, 0));
    assert_eq!((screens[1].name(), screens[1].turns), ("HDMI-A-1", 1));
    assert_eq!((screens[2].name(), screens[2].turns), ("экран-длин", 2), "cut at 20 bytes where a character ends; turns of a quarter, modulo 4");
    s.set_screens(&[list[0]; 6], 8);
    assert_eq!(s.screens(&mut screens), (4, 8), "four at most");
    raw(&mut memory)[1024..1028].copy_from_slice(&99u32.to_le_bytes());
    let s = surface(&mut memory);
    assert_eq!(s.screens(&mut screens).0, 4, "a count a program wrote is bounded");
    // The grant's copy and the frames handed on.
    let grant = Grant { screen: 0, width: 720, height: 1650, generation: 8 };
    s.set_grant(Some(grant));
    assert_eq!(s.grant(), Some(grant));
    s.changed(None); s.changed(None);
    s.hand_on(s.changes());
    assert_eq!(s.handed(), 2, "the frame of the second change");
    // A program's frame of count c went on once handed - c, wrapping and read as an i32, is at least 0.
    let went_on = |handed: u32, c: u32| handed.wrapping_sub(c) as i32 >= 0;
    assert!(went_on(s.handed(), 1) && went_on(s.handed(), 2) && !went_on(s.handed(), 3), "the second went on, the third not yet");
    assert!(went_on(1, u32::MAX) && !went_on(u32::MAX, 1), "across the count's wrap");
    s.set_grant(None);
    assert_eq!(s.grant(), None);
    assert_eq!(&raw(&mut memory)[112..124], &[0u8; 12], "cleared whole");
    // None of it touches the program's size, cursor, state or events.
    let s = surface(&mut memory);
    assert_eq!((s.check(), s.cursor(), s.state(), s.queued()), (Some((Kind::Pixels, 720, 1650)), None, 0, 0));
}
