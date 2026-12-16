//! The logical desk and absolute touch coordinates share the panel transform (100005-KRN-0385).
#[path = "../common/panel_turn.rs"] mod panel;
#[allow(dead_code)]
#[path = "../compositor/src/desk.rs"] mod desk;

#[test]
fn every_turned_pixel_has_one_destination_and_round_trips() {
    for (w, h) in [(1, 1), (5, 7), (4, 3), (720, 1650)] {
        for turn in 0..4 {
            let (cols, rows) = panel::size(turn, w, h);
            let mut seen = vec![false; w * h];
            for y in 0..rows {
                for x in 0..cols {
                    let (a, b) = panel::scan(turn, w, h, x, y);
                    assert!(a < w && b < h);
                    assert!(!std::mem::replace(&mut seen[b*w+a], true));
                    assert_eq!(panel::touch(turn, w, h, a, b), (x, y));
                }
            }
            assert!(seen.into_iter().all(|p| p));
        }
    }
    assert_eq!(panel::scan(1, 720, 1650, 0, 0), (719, 0));
    assert_eq!(panel::scan(3, 720, 1650, 0, 0), (0, 1649));
}

#[test]
fn clipped_damage_only_changes_pixels_inside_the_turned_box() {
    for turn in 0..4 {
        let (w, h) = (5, 7);
        let (width, height) = panel::size(turn, w, h);
        let screen = desk::Laid { width, height, x: 2, y: 3, ..Default::default() };
        let pitch = width + 3;
        let pixels = (0..(height + 4)*pitch).map(|n| n as u32 + 1).collect::<Vec<_>>();
        for rect in [(0,0,3,4), (1,1,3,4), (width+1,height+2,4,4), (2,3,width,height), (0,1,1,1)] {
            let mut out = [0u32; 35];
            desk::show(&pixels, pitch, &screen, rect, |x,y,p| {
                let (a,b) = panel::scan(turn,w,h,x,y);
                out[b*w+a] = p;
            });
            for b in 0..h {
                for a in 0..w {
                    let (x,y) = panel::touch(turn,w,h,a,b);
                    let (x,y) = (x+2,y+3);
                    let inside = (rect.0..rect.0+rect.2).contains(&x) && (rect.1..rect.1+rect.3).contains(&y);
                    assert_eq!(out[b*w+a], if inside { pixels[y*pitch+x] } else { 0 });
                }
            }
        }
    }
}

#[test]
fn sensor_refresh_never_changes_a_locked_or_unchanged_desk() {
    let mut s = panel::State::default();
    assert!(!s.set(0, None));
    assert!(s.set(1, None));
    assert!(!s.set(1, Some(true)));
    assert!(!s.set(3, None));
    assert_eq!(s.turn, 1);
    assert!(s.set(2, Some(false)));
    assert!(s.set(3, None));
    assert!(!s.set(3, None));
}

#[test]
fn only_the_configured_poco_has_a_notch_and_its_inset_follows_the_physical_top() {
    use panel::Insets;
    let board = "panel=poco-c40";
    let profile = Insets::board(board, (720, 1650));
    for turn in 0..4 {
        let margins = profile.turned(turn);
        assert_eq!(margins[4], 40);
        let (w, h) = panel::size(turn, 720, 1650);
        let [t, r, b, l, _] = margins.map(usize::from);
        for (x, y) in [(l,t), (w-1-r,t), (l,h-1-b), (w-1-r,h-1-b)] {
            assert!(panel::scan(turn, 720, 1650, x, y).1 >= 80);
        }
        assert_eq!(margins[..4].iter().sum::<u16>(), 80);
        assert_eq!(Insets::board("", (720,1650)).turned(turn), [0; 5]);
        assert_eq!(Insets::board(board, (1650,720)).turned(turn), [0; 5]);
    }
}

#[test]
fn gravity_ages_in_panel_coordinates_even_during_a_turn_and_lock() {
    let mut g = panel::Gravity::default();
    let axes = [(-700i16) as u16, 700, 10];
    assert_eq!(g.read(5), None);
    assert_eq!(g.publish(axes, 8, 10), Some(true));
    let mut s = panel::State::default();
    for i in 0..4 {
        s.set(i, Some(true));
        assert!(!s.set((i + 1) % 4, None));
        assert_eq!(g.read(20), Some((axes, 12)));
    }
    assert!(g.publish(axes, 8, 22).is_none());
    assert!(g.publish([0, 4001, 0], 19, 22).is_none());
    assert!(g.publish(axes, 23, 22).is_none());
    assert!(g.publish(axes, 9, 1010).is_none());
    assert_eq!(g.publish(axes, 1020, 1020), Some(false));
    assert_eq!(g.read(2220), Some((axes, 1200)));
    assert_eq!(g.read(u64::MAX), Some((axes, u32::MAX)));
    g.clear();
    assert_eq!(g.publish(axes, 2500, 2501), Some(false));
    g.clear();
    assert!(g.read(2510).is_none());
}
