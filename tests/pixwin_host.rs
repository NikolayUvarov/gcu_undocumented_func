// pixwin's parts that need no system (205-APP-0194): its options, the synthetic source, where a frame goes in a view,
// the marker and the refresh's pace.
extern crate alloc;
#[path = "../pixwin/src/view.rs"]
mod view;

use view::*;

#[test]
fn the_options_and_their_bounds() {
    let o = options("").unwrap();
    assert_eq!(o, Options { rate: 10, size: (320, 240), frames: None, source: Source::Auto, reopen: None });
    let o = options("-r 5 -z 640x480 -f 30 -s -o 8").unwrap();
    assert_eq!(o, Options { rate: 5, size: (640, 480), frames: Some(30), source: Source::Synthetic, reopen: Some(8) });
    assert_eq!(options("-c 1").unwrap().source, Source::Camera(1));
    for wrong in ["-r 0", "-r 61", "-r", "-f 0", "-o 0", "-z 10x10", "-z 4000x100", "-z 320", "-x", "-c 256"] {
        assert!(options(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn the_synthetic_source_moves_its_bars_and_counts_its_frames() {
    let (w, h) = (320, 240);
    let (mut a, mut b) = (vec![0u32; w * h], vec![0u32; w * h]);
    synthetic(0, w, h, &mut a);
    assert_eq!((a[0], a[80], a[160], a[240]), (BARS[0], BARS[1], BARS[2], BARS[3]));
    synthetic(5, w, h, &mut b);
    let counter = h / 8;
    for y in 0..h - counter {
        for x in 0..w { assert_eq!(b[y * w + x], a[y * w + (x + w - 5 * SHIFT) % w], "{x},{y}"); }
    }
    // The bottom rows: the frame's number in 32 cells, the high bit first.
    let read = |p: &[u32]| (0..32).fold(0u32, |n, c| n << 1 | (p[(h - 1) * w + c * w / 32 + 2] == 0xFF_FF_FF) as u32);
    assert_eq!((read(&a), read(&b)), (0, 5));
    synthetic(0xA5A5, w, h, &mut b);
    assert_eq!(read(&b), 0xA5A5);
    let ticks = Ticks::new(1_000, 25);
    assert_eq!((ticks.number(1_000), ticks.number(1_000 + 39_999_999), ticks.number(1_000 + 40_000_000)), (0, 0, 1));
    assert_eq!(ticks.next_at(1_000 + 50_000_000), 1_000 + 80_000_000);
}

#[test]
fn a_frame_fits_the_view_whole_and_the_marker_shows_over_it() {
    let same = fit((320, 240), (320, 240));
    assert_eq!((same.x, same.y), (0, 0));
    assert!(same.columns.iter().copied().eq(0..320) && same.rows.iter().copied().eq(0..240));
    let wide = fit((800, 240), (320, 240)); // the left and right of the view are its own
    assert_eq!((wide.x, wide.y, wide.columns.len(), wide.rows.len()), (240, 0, 320, 240));
    let tall = fit((624, 736), (320, 240)); // the left half of the wm suite's screen
    assert_eq!((tall.x, tall.columns.len(), tall.rows.len(), tall.y), (0, 624, 468, (736 - 468) / 2));
    assert!(tall.columns.iter().all(|&c| c < 320) && tall.rows.iter().all(|&r| r < 240));

    let (w, h) = (320, 240);
    let mut frame = vec![0u32; w * h];
    synthetic(3, w, h, &mut frame);
    let mut out = vec![0u32; w * h];
    let m = Marker::centre((w, h));
    draw(&mut out, (w, h), &same, &frame, w, (m.x, m.y));
    let at = |x: usize, y: usize| out[y * w + x];
    assert_eq!((at(m.x, m.y), at(m.x + 8, m.y), at(m.x, m.y - 8), at(m.x + 9, m.y), at(m.x + 1, m.y - 1)), (MARKER.0, MARKER.0, MARKER.0, MARKER.1, MARKER.1));
    let crossed = |x: usize, y: usize| (x.abs_diff(m.x) <= 9 && y.abs_diff(m.y) <= 1) || (y.abs_diff(m.y) <= 9 && x.abs_diff(m.x) <= 1);
    assert!((0..h).all(|y| (0..w).all(|x| crossed(x, y) || out[y * w + x] == frame[y * w + x])), "at its own size the frame is copied");
    // Around the picture, the background; a marker at the corners is clipped, not out of bounds.
    let mut out = vec![0u32; 800 * 240];
    draw(&mut out, (800, 240), &wide, &frame, w, (0, 0));
    draw(&mut out, (800, 240), &wide, &frame, w, (799, 239));
    assert_eq!((out[100 * 800 + 100], out[100 * 800 + 700], out[100 * 800 + 240]), (BACKGROUND, BACKGROUND, frame[100 * w]));
}

#[test]
fn the_marker_moves_by_arrows_and_clicks_and_stays_inside() {
    let view = (320, 240);
    let mut m = Marker::centre(view);
    assert!(m.step(1, 0, view) && (m.x, m.y) == (168, 120));
    for _ in 0..40 { m.step(-1, -1, view); }
    assert_eq!((m.x, m.y), (0, 0));
    assert!(!m.step(-1, 0, view), "at the edge it does not move");
    // A click names a pixel of the content (205-KRN-0394): the marker goes there, inside the view.
    assert!(m.at_pixel((44, 56), view) && (m.x, m.y) == (44, 56));
    assert!(m.at_pixel((800, 600), view) && (m.x, m.y) == (319, 239));
    assert!(!m.at_pixel((800, 600), view));
    m.resized(view, (640, 480));
    assert_eq!((m.x, m.y), (638, 478));
}

#[test]
fn the_view_is_drawn_after_a_change_and_at_most_its_rate() {
    let ms = 1_000_000u64;
    let mut pace = Pace::new(5);
    assert_eq!(pace.due_in(0), None, "nothing changed: no refresh");
    // A change every millisecond for a second: at most 5 refreshes a second, the first at once.
    for t in 0..1000 {
        pace.change();
        if pace.due_in(t * ms) == Some(0) { pace.drawn(t * ms); }
    }
    assert_eq!(pace.refreshes, 5);
    assert_eq!(pace.due_in(1000 * ms), Some(0));
    pace.drawn(1000 * ms);
    // Ten idle seconds: no refresh, and nothing to wait for.
    for t in 1001..11_000 {
        if pace.due_in(t * ms) == Some(0) { pace.drawn(t * ms); }
    }
    assert_eq!((pace.refreshes, pace.due_in(11_000 * ms)), (6, None));
    pace.change();
    assert_eq!(pace.due_in(11_000 * ms), Some(0));
    pace.drawn(11_000 * ms);
    pace.change();
    assert_eq!(pace.due_in(11_050 * ms), Some(150 * ms));
    // Paused with a frame waiting for its turn: it is not drawn, while a change of the view's own still is.
    pace.drawn(11_200 * ms);
    pace.fresh();
    assert_eq!(pace.due_in(11_250 * ms), Some(150 * ms));
    pace.pause();
    assert_eq!(pace.due_in(11_400 * ms), None, "paused: the waiting frame is dropped");
    pace.fresh();
    pace.change();
    pace.pause();
    assert_eq!(pace.due_in(11_400 * ms), Some(0), "the marker moved before Enter is still drawn");
}
