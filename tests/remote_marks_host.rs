//! The compositor's remote marks (800-KRN-0156) and microphone mark (205-KRN-0429): which badge lights which mark, and
//! where and what each mark is.
#[path = "../libmind/src/display.rs"] mod display;
use display::*;

#[test]
fn only_the_two_badges_light_a_mark() {
    assert_eq!(remote_of(BADGE_REMOTE_LINK), Some(Remote::Link));
    assert_eq!(remote_of(BADGE_REMOTE_EFFECTOR), Some(Remote::Effector));
    // The shell's and the video gateway's clients are unbadged: they capture and light the camera mark, never these.
    for badge in [0, 3, 6, 7, u16::MAX] {
        assert_eq!(remote_of(badge), None, "badge {badge}");
    }
}

#[test]
fn the_marks_keep_fixed_places_left_of_the_camera_mark() {
    let (width, r) = (1280, 6);
    let camera = width - 8 * r;
    let (link, effector) = (remote_center(Remote::Link, width, r), remote_center(Remote::Effector, width, r));
    assert_eq!((link, effector), ((1280 - 72, 18), (1280 - 96, 18)));
    // Neither overlaps the camera mark (16 wide) or the other.
    assert!(link.0 + r < camera - 8 && effector.0 + r < link.0 - r);
    // A screen narrower than the corner keeps them on it, at its left edge at worst.
    assert_eq!(remote_center(Remote::Effector, 50, r).0, 0);
}

// 205-KRN-0429: the audio gateway's client lights the microphone mark and link's its remote mark, neither anything else, such
// as the screen's copy; no other client lights the microphone.
#[test]
fn a_marks_client_lights_its_mark_alone_and_no_other_client_the_microphone() {
    for badge in (0..8).chain([u16::MAX]) {
        assert_eq!(allowed(badge, Asks::Microphone), badge == BADGE_MICROPHONE, "microphone from badge {badge}");
        assert_eq!(allowed(badge, Asks::Remote), badge != BADGE_MICROPHONE, "remote from badge {badge}, which its mark then decides");
        assert_eq!(allowed(badge, Asks::Other), badge != BADGE_MICROPHONE && badge != BADGE_REMOTE_LINK, "another call from badge {badge}");
    }
    for other in [BADGE_REMOTE_LINK, BADGE_REMOTE_EFFECTOR, BADGE_SCREEN, BADGE_THIRD_SCREEN, BADGE_FLIP] { assert_ne!(BADGE_MICROPHONE, other); }
}

#[test]
fn the_microphone_lies_left_of_the_remote_marks_and_inside_its_box() {
    let (width, r) = (1280usize, 6usize);
    let (microphone, effector) = (microphone_center(width, r), remote_center(Remote::Effector, width, r));
    assert_eq!(microphone, (1280 - 120, 18));
    assert!(microphone.0 + r < effector.0 - r);
    assert_eq!(microphone_center(50, r).0, 0);
    // Every pixel within the box of a mark, the rows of the shape as drawn: a capsule, its cradle, the stand and the foot.
    let box_ = 2 * r as isize;
    let rows = (-box_..=box_).map(|y| (-box_..=box_).map(|x| if microphone_pixel(x, y) { '#' } else { '.' }).collect::<String>()).collect::<Vec<_>>();
    let (inside, r) = (rows.iter().enumerate().all(|(y, row)| row.chars().enumerate().all(|(x, c)| c == '.' || (6..=18).contains(&x) && (6..=18).contains(&y))), r as isize);
    assert!(inside && microphone_pixel(0, -r) && microphone_pixel(0, r) && !microphone_pixel(0, r + 1));
    let shape = rows[6..=18].iter().map(|row| row[8..=16].trim_end_matches('.')).collect::<Vec<_>>();
    assert_eq!(shape, ["...###", "..#####", "..#####", "..#####", "#.#####.#", "#.#####.#", "#.#####.#", "#..###..#", ".#.....#", ".#######", "....#", "....#", ".#######"]);
}

#[test]
fn the_link_is_a_ring_with_a_dot_and_the_effector_a_disc() {
    let r = 6;
    let pixels = |mark| (-r..=r).flat_map(|y| (-r..=r).map(move |x| (x, y))).filter(|&(x, y)| remote_pixel(mark, x, y, r)).collect::<Vec<_>>();
    let (link, effector) = (pixels(Remote::Link), pixels(Remote::Effector));
    // The disc is every pixel within the radius; the ring leaves a gap between its dot and its edge.
    assert!(effector.contains(&(0, 0)) && effector.contains(&(3, 0)) && effector.contains(&(6, 0)) && !effector.contains(&(6, 6)));
    assert!(link.contains(&(0, 0)) && link.contains(&(2, 0)) && !link.contains(&(3, 0)) && link.contains(&(5, 0)) && link.contains(&(6, 0)));
    assert!(link.len() < effector.len() && link.iter().all(|p| effector.contains(p)));
}
