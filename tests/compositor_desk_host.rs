//! Host tests of the desk (compositor/src/desk.rs, display.wit 1.7, 177-KRN-0274): the screens laid side by side by
//! their places, and each screen's part of a lent desk copied 1:1, never scaled.
#[path = "../compositor/src/desk.rs"]
mod desk;
use desk::{part, show, Align, Desk, Laid, Name, Offered, Side, SCREENS};

fn name(text: &str) -> Name { Name::new(text).unwrap() }
// The Ryzen's three screens (213): DP-2 the firmware's, then the two HDMI sockets.
fn ryzen() -> Vec<Offered> {
    vec![Offered { id: 0, name: name("boot"), width: 2560, height: 1600 }, Offered { id: 1, name: name("HDMI-A-1"), width: 3440, height: 1440 },
         Offered { id: 2, name: name("HDMI-A-2"), width: 1366, height: 768 }]
}
fn laid(desk: &Desk, offered: &[Offered]) -> (Vec<(String, usize, usize)>, usize, usize) {
    let mut out = [Laid::default(); SCREENS];
    let (n, w, h) = desk.lay(offered, &mut out);
    (out[..n].iter().map(|l| (l.name.as_str().to_string(), l.x, l.y)).collect(), w, h)
}
fn at(list: &[(&str, usize, usize)]) -> Vec<(String, usize, usize)> { list.iter().map(|&(n, x, y)| (n.to_string(), x, y)).collect() }

#[test]
fn with_no_place_the_screens_stand_left_to_right_in_the_order_offered_tops_aligned() {
    let desk = Desk::default();
    let screens = ryzen();
    assert_eq!(laid(&desk, &screens[..1]), (at(&[("boot", 0, 0)]), 2560, 1600));
    assert_eq!(laid(&desk, &screens[..2]), (at(&[("boot", 0, 0), ("HDMI-A-1", 2560, 0)]), 6000, 1600));
    assert_eq!(laid(&desk, &screens), (at(&[("boot", 0, 0), ("HDMI-A-1", 2560, 0), ("HDMI-A-2", 6000, 0)]), 7366, 1600));
}

#[test]
fn a_place_is_relative_so_it_holds_when_a_neighbours_mode_changes() {
    let mut desk = Desk::default();
    assert!(desk.place(name("HDMI-A-2"), Side::LeftOf, name("boot"), Align::End));
    assert!(desk.place(name("HDMI-A-1"), Side::Above, name("boot"), Align::Start));
    let mut screens = ryzen();
    // HDMI-A-2 left of boot, bottoms aligned; HDMI-A-1 above boot, lefts aligned; then all moved to start at 0, 0.
    assert_eq!(laid(&desk, &screens), (at(&[("boot", 1366, 1440), ("HDMI-A-1", 1366, 0), ("HDMI-A-2", 0, 2272)]), 4806, 3040));
    // The monitor above takes another mode: the places still hold, with no gap and no overlap.
    screens[1].width = 1920; screens[1].height = 1080;
    assert_eq!(laid(&desk, &screens), (at(&[("boot", 1366, 1080), ("HDMI-A-1", 1366, 0), ("HDMI-A-2", 0, 1912)]), 3926, 2680));
    // Below and right of, by the other edge.
    let mut desk = Desk::default();
    desk.place(name("HDMI-A-1"), Side::Below, name("boot"), Align::End);
    desk.place(name("HDMI-A-2"), Side::RightOf, name("boot"), Align::End);
    assert_eq!(laid(&desk, &ryzen()), (at(&[("boot", 880, 0), ("HDMI-A-1", 0, 1600), ("HDMI-A-2", 3440, 832)]), 4806, 3040));
}

#[test]
fn a_place_that_names_no_screen_loops_or_overlaps_falls_back_and_never_overlaps() {
    // A place against a screen not on the desk: right of the one before.
    let mut desk = Desk::default();
    desk.place(name("HDMI-A-1"), Side::Below, name("DP-9"), Align::Start);
    assert_eq!(laid(&desk, &ryzen()[..2]).0, at(&[("boot", 0, 0), ("HDMI-A-1", 2560, 0)]));
    // A loop: each waits on the other, so both stand right of the desk, in order.
    let mut desk = Desk::default();
    desk.place(name("HDMI-A-1"), Side::RightOf, name("HDMI-A-2"), Align::Start);
    desk.place(name("HDMI-A-2"), Side::LeftOf, name("HDMI-A-1"), Align::Start);
    assert_eq!(laid(&desk, &ryzen()).0, at(&[("boot", 0, 0), ("HDMI-A-1", 2560, 0), ("HDMI-A-2", 6000, 0)]));
    // Two right of the first: the later would overlap the earlier, so it stands right of the desk.
    let mut desk = Desk::default();
    desk.place(name("HDMI-A-1"), Side::RightOf, name("boot"), Align::Start);
    desk.place(name("HDMI-A-2"), Side::RightOf, name("boot"), Align::End);
    assert_eq!(laid(&desk, &ryzen()).0, at(&[("boot", 0, 0), ("HDMI-A-1", 2560, 0), ("HDMI-A-2", 6000, 0)]));
    // Whatever the places, no two screens overlap.
    let sides = [Side::RightOf, Side::LeftOf, Side::Below, Side::Above];
    let names = ["boot", "HDMI-A-1", "HDMI-A-2"];
    for code in 0..(4 * 2 * 3usize).pow(2) {
        let mut desk = Desk::default();
        for (k, screen) in ["HDMI-A-1", "HDMI-A-2"].iter().enumerate() {
            let c = code / (24usize.pow(k as u32)) % 24;
            desk.place(name(screen), sides[c % 4], name(names[c / 8]), if c / 4 % 2 == 0 { Align::Start } else { Align::End });
        }
        let mut out = [Laid::default(); SCREENS];
        let (n, w, h) = desk.lay(&ryzen(), &mut out);
        for i in 0..n {
            assert!(out[i].x + out[i].width <= w && out[i].y + out[i].height <= h, "{code}: inside the desk");
            for j in 0..i {
                let (a, b) = (out[i], out[j]);
                assert!(a.x >= b.x + b.width || b.x >= a.x + a.width || a.y >= b.y + b.height || b.y >= a.y + a.height, "{code}: {a:?} overlaps {b:?}");
            }
        }
    }
}

#[test]
fn places_are_kept_by_name_up_to_eight_and_a_change_moves_the_generation() {
    let mut desk = Desk::default();
    let g = desk.generation;
    assert!(desk.place(name("a"), Side::RightOf, name("boot"), Align::Start));
    assert_ne!(desk.generation, g, "a new place");
    let g = desk.generation;
    assert!(desk.place(name("a"), Side::RightOf, name("boot"), Align::Start));
    assert_eq!(desk.generation, g, "the same place again changes nothing");
    assert!(desk.place(name("a"), Side::Below, name("boot"), Align::Start));
    assert_ne!(desk.generation, g, "a's place replaced");
    for k in 1..8 { assert!(desk.place(name(&format!("s{k}")), Side::RightOf, name("boot"), Align::Start)); }
    assert!(!desk.place(name("ninth"), Side::RightOf, name("boot"), Align::Start), "eight names at most");
    assert!(desk.place(name("s3"), Side::LeftOf, name("boot"), Align::Start), "a name kept may still move");
    for bad in ["", "seventeen-chars-x", "HDMI A", "DP_2", "экран"] { assert!(Name::new(bad).is_none(), "{bad:?}"); }
    assert_eq!(Name::new("eDP-1").unwrap().as_str(), "eDP-1");
}

#[test]
fn each_screen_shows_its_own_part_of_the_desk_pixel_for_pixel_never_scaled() {
    let mut desk = Desk::default();
    desk.place(name("HDMI-A-2"), Side::Below, name("boot"), Align::End);
    // Small screens of the same shapes' kind, so every pixel is checked: 1, 2 and 3 screens of different sizes.
    let offered = [Offered { id: 0, name: name("boot"), width: 64, height: 40 }, Offered { id: 1, name: name("HDMI-A-1"), width: 86, height: 36 },
                   Offered { id: 2, name: name("HDMI-A-2"), width: 34, height: 19 }];
    for count in 1..=3 {
        let mut out = [Laid::default(); SCREENS];
        let (n, w, h) = desk.lay(&offered[..count], &mut out);
        assert_eq!(n, count);
        let pixels: Vec<u32> = (0..w * h).map(|i| (i as u32).wrapping_mul(2654435761)).collect(); // no two alike nearby
        for screen in &out[..n] {
            let mut seen = vec![None; screen.width * screen.height];
            show(&pixels, w, screen, (0, 0, w, h), |c, r, p| { assert!(seen[r * screen.width + c].replace(p).is_none(), "each pixel once"); });
            for r in 0..screen.height {
                for c in 0..screen.width {
                    assert_eq!(seen[r * screen.width + c], Some(pixels[(screen.y + r) * w + screen.x + c]), "{count} screens: {} at {c},{r} is the desk's own pixel", screen.name.as_str());
                }
            }
        }
    }
}

#[test]
fn a_drawn_rectangle_reaches_only_the_screens_it_covers_within_their_bounds_and_the_desks() {
    let desk = Desk::default();
    let offered = [Offered { id: 0, name: name("boot"), width: 10, height: 8 }, Offered { id: 1, name: name("second"), width: 6, height: 4 }];
    let mut out = [Laid::default(); SCREENS];
    let (_, w, h) = desk.lay(&offered, &mut out);
    assert_eq!((w, h), (16, 8));
    // Across the edge: columns 8..12 of rows 2..5.
    assert_eq!(part(&out[0], 8, 2, 4, 3), Some((8, 2, 10, 5)));
    assert_eq!(part(&out[1], 8, 2, 4, 3), Some((0, 2, 2, 4)), "the second's rows end at 4");
    assert_eq!(part(&out[1], 0, 0, 10, 8), None, "all on the first");
    assert_eq!(part(&out[1], 10, 4, 6, 4), None, "below the second, in the desk's empty corner");
    let pixels: Vec<u32> = (0..(w * h) as u32).collect();
    let mut puts = Vec::new();
    show(&pixels, w, &out[1], (8, 2, 4, 3), |c, r, p| puts.push((c, r, p)));
    assert_eq!(puts, vec![(0, 2, 42), (1, 2, 43), (0, 3, 58), (1, 3, 59)]);
    // A desk lent too small for the second's rows shows nothing of it, rather than read past its end.
    let mut puts = 0;
    show(&pixels[..w * 3], w, &out[1], (0, 0, w, h), |_, _, _| puts += 1);
    assert_eq!(puts, 0);
}

#[test]
fn capture_follows_the_first_screen_of_the_desk_then_the_task_again() {
    let mut layout = Desk::default();
    layout.place(name("second"), Side::LeftOf, name("boot"), Align::End);
    let offered = [Offered { id: 0, name: name("boot"), width: 2, height: 2 }, Offered { id: 1, name: name("second"), width: 2, height: 3 }];
    let mut out = [Laid::default(); SCREENS];
    let (_, w, h) = layout.lay(&offered, &mut out);
    assert_eq!((out[0].x, out[0].y, w, h), (2, 1, 4, 3));
    let mut pixels: Vec<u32> = (1..=12).collect();
    let (stride, bytes) = (3, 24);
    let mut shadow = [0u8; 24];
    let task = [0u8; 32];
    let draw = |shadow: &mut [u8], pixels: &[u32], rect| show(pixels, w, &out[0], rect, |x, y, p| {
        let start = (y * stride + x) * 4;
        shadow[start..start + 4].copy_from_slice(&p.to_ne_bytes());
    });
    draw(&mut shadow, &pixels, (0, 0, w, h));
    pixels[6] = 77; // still drawing, no damage sent for this pixel
    pixels[11] = 99;
    draw(&mut shadow, &pixels, (3, 2, 1, 1));
    let capture = desk::capture(true, Some(&shadow), || Some(&task), bytes).unwrap();
    let shown: Vec<u32> = capture.chunks_exact(4).map(|p| u32::from_ne_bytes(p.try_into().unwrap())).collect();
    assert_eq!(shown, [7, 8, 0, 11, 99, 0]);
    assert_eq!(desk::capture(false, Some(&shadow), || Some(&task), bytes), Some(&task[..bytes]));
    assert_eq!(desk::capture(true, None, || Some(&task), bytes), None);
    assert_eq!(desk::capture(true, Some(&shadow[..20]), || Some(&task), bytes), None);
    assert_eq!(desk::capture(false, Some(&shadow), || None, bytes), None);
    assert_eq!(desk::capture(false, Some(&shadow), || Some(&task[..20]), bytes), None);
}
