//! Host tests of wm's aquarium (000-APP-0171, docs/wm-aquarium-background.md): the fixed-point maths, the camera of
//! `travel` (continuous through every stop and leg), the same scene from the same seed and steps whatever the frames'
//! timing, 10 000 segments crossed and eight hours simulated within every cap, the static fallback when memory is
//! refused, and what a frame shows: three designs of fish, the anemone, open water and no stale cells.
#![allow(dead_code)]
extern crate alloc;

#[path = "../wm/src/aquarium/mod.rs"]
mod aquarium;

use aquarium::fish::Design;
use aquarium::math::{self, atan2, cos, exp_neg, mul, q, sin, sqrt, F, ONE};
use aquarium::world::{schedule, World, DWELL_MS, EASE_MS, LEG, SEG, TRAVEL_MS};
use aquarium::{Aquarium, Cell, Motion, Settings, CATCH_UP, STEP_MS};

fn close(a: F, b: F, tolerance: F) -> bool { (a - b).abs() <= tolerance }

#[test]
fn fixed_point_maths() {
    for k in 0..64 {
        let turns = k * ONE / 64;
        let a = turns as f64 * core::f64::consts::TAU / 65536.0;
        assert!(close(sin(turns), math::fixed(a.sin()), 8), "sin {} turns: {} against {}", k, sin(turns), a.sin());
        assert!(close(cos(turns), math::fixed(a.cos()), 8), "cos {} turns", k);
        let (y, x) = (math::fixed(a.sin() * 3.0), math::fixed(a.cos() * 3.0));
        let back = math::turn_to(turns, atan2(y, x));
        assert!(back.abs() <= 16, "atan2 of {} turns gives {} away", k, back);
    }
    assert_eq!(sqrt(q!(4.0)), q!(2.0));
    assert!(close(sqrt(q!(2.0)), q!(1.41421356), 2));
    assert!(close(exp_neg(q!(1.0)), q!(0.36787944), 4));
    assert_eq!(exp_neg(q!(9.0)), 0);
    assert_eq!(mul(q!(1.5), q!(-2.0)), q!(-3.0));
}

#[test]
fn the_camera_is_continuous_through_every_stop_and_leg() {
    // The reference's cases: it starts halfway through the first approach, cruising; at each anemone it stops for
    // DWELL_MS; each leg covers LEG; position and speed never jump, also across a segment's boundary.
    let (z0, v0) = schedule(-TRAVEL_MS / 2);
    assert_eq!(z0, aquarium::world::dwell_z(-1) + LEG / 2, "halfway through the first approach");
    let cruise = (LEG * 1000 / (TRAVEL_MS - EASE_MS)) as F;
    assert!(close(v0, cruise, 2), "cruising at the start: {} against {}", v0, cruise);
    let (mut last, mut last_v) = schedule(-TRAVEL_MS / 2);
    let mut stops = 0;
    let mut clock = -TRAVEL_MS / 2;
    while clock < 10 * (DWELL_MS + TRAVEL_MS) {
        clock += 50;
        let (z, v) = schedule(clock);
        // At most the cruise speed for 50 ms (and a rounding), never backwards.
        assert!(z >= last && z - last <= (cruise as i64 * 50 / 1000) + 2, "a jump of {} at {} ms", z - last, clock);
        // The speed changes by at most what 50 ms of easing allows.
        let most = (cruise as i64 * 3 / 2 * 50 / EASE_MS) as F + 2;
        assert!((v - last_v).abs() <= most, "the speed jumped from {} to {} at {} ms", last_v, v, clock);
        assert!((0..=cruise).contains(&v));
        if v == 0 && last_v != 0 { stops += 1; assert_eq!(z % LEG, aquarium::world::dwell_z(0) % LEG, "it stops in front of an anemone"); }
        (last, last_v) = (z, v);
    }
    assert_eq!(stops, 11, "at anemones 0 to 10");
    // A whole period moves it by one leg exactly.
    for clock in [0, 7_000, 24_000, 29_999, 47_500] { assert_eq!(schedule(clock + DWELL_MS + TRAVEL_MS).0 - schedule(clock).0, LEG); }
}

fn settings(motion: Motion) -> Settings { Settings { motion, ..Settings::default() } }

#[test]
fn the_same_seed_and_steps_give_the_same_scene_whatever_the_frames() {
    for motion in [Motion::Aquarium, Motion::Travel] {
        let mut a = Aquarium::new(settings(motion), 42, 120, 40).unwrap();
        let mut b = Aquarium::new(settings(motion), 42, 120, 40).unwrap();
        // a: a frame every 50 ms; b: uneven frames that add up to the same steps, none beyond the catch-up.
        let uneven = [120u64, 30, 0, 250, 10, 40, 100, 50, 400 - 50];
        let (mut sa, mut sb) = (0, 0);
        for round in 0..40 {
            for _ in 0..(uneven.iter().sum::<u64>() / STEP_MS) { sa += a.advance(STEP_MS); }
            for ms in uneven { sb += b.advance(ms); }
            assert_eq!(sa, sb, "round {}", round);
            if round % 10 == 0 { a.render(); }
        }
        assert_eq!(a.digest(), b.digest(), "{:?}", motion);
        assert_eq!(a.render().cells, b.render().cells, "the same frame");
        let mut c = Aquarium::new(settings(motion), 43, 120, 40).unwrap();
        for _ in 0..sa { c.advance(STEP_MS); }
        assert_ne!(a.digest(), c.digest(), "another seed, another reef");
    }
}

#[test]
fn a_long_wait_is_caught_up_in_bounded_steps() {
    let mut a = Aquarium::new(settings(Motion::Travel), 7, 80, 30).unwrap();
    assert_eq!(a.advance(3_600_000), CATCH_UP, "an hour away: a few steps, no burst");
    assert_eq!(a.dropped_ms, 3_600_000 - CATCH_UP * STEP_MS);
    assert_eq!(a.advance(49), 0);
    assert_eq!(a.advance(1), 1, "the 49 ms carried");
    let mut paused = Aquarium::new(Settings { paused: true, ..settings(Motion::Travel) }, 7, 80, 30).unwrap();
    let before = paused.digest();
    assert_eq!(paused.advance(10_000), 0);
    assert_eq!(paused.digest(), before, "paused, the whole scene holds");
}

#[test]
fn speed_zero_holds_the_camera_while_fish_swim() {
    let mut a = Aquarium::new(Settings { speed: 0, ..settings(Motion::Travel) }, 9, 80, 30).unwrap();
    let cam = a.world().cam.abs;
    let fish: Vec<_> = a.world().fish.iter().map(|f| f.pos).collect();
    for _ in 0..100 { a.advance(STEP_MS); }
    assert_eq!(a.world().cam.abs, cam);
    assert_eq!(a.world().cam.speed, 0);
    assert!(a.world().fish.iter().zip(fish).any(|(f, p)| f.pos != p), "the fish swim on");
}

#[test]
fn ten_thousand_segments_within_every_cap() {
    let mut w = World::new(0xF15, Motion::Travel, 5, 10).unwrap();
    let first = w.origin;
    let (mut most_fish, mut designs) = (0, [false; 3]);
    let bytes = w.bytes();
    let mut ids = std::collections::HashSet::new();
    while w.origin - first < 10_000 {
        w.step();
        if w.steps % 20 == 0 { w.check().unwrap_or_else(|e| panic!("step {}: {}", w.steps, e)); }
        most_fish = most_fish.max(w.fish.len());
        for f in &w.fish {
            designs[match f.design { Design::Clown => 0, Design::Chromis => 1, Design::Tang => 2 }] = true;
            ids.insert(f.id);
        }
        assert_eq!(w.bytes(), bytes, "memory stays where it began");
    }
    w.check().unwrap();
    assert!(w.rebased >= 10_000, "rebased {} times", w.rebased);
    assert!(most_fish <= 32 && most_fish >= 12, "{} fish at most", most_fish);
    assert_eq!(designs, [true; 3], "every design met");
    assert!(ids.len() > 2_000, "{} fish met on the way", ids.len());
    assert!(w.retired > 1_000);
}

#[test]
fn eight_hours_with_pauses_and_long_gaps() {
    let mut a = Aquarium::new(Settings { density: 5, ..settings(Motion::Travel) }, 0xE16, 64, 20).unwrap();
    let bytes = a.workspace();
    let (mut ms, mut steps) = (0u64, 0u64);
    let mut k = 0u64;
    while ms < 8 * 3_600_000 {
        // Frames at 10 a second, with a 10-minute gap (covered, or wm not in front) every hour and a pause.
        let gap = if k % 36_000 == 35_999 { 600_000 } else { 100 };
        if k % 50_000 == 20_000 { a.settings.paused = true; }
        if k % 50_000 == 20_100 { a.settings.paused = false; }
        steps += a.advance(gap);
        ms += gap;
        k += 1;
        if k % 6_000 == 0 { a.check().unwrap_or_else(|e| panic!("at {} s: {}", ms / 1000, e)); a.render(); assert_eq!(a.workspace(), bytes); }
    }
    a.check().unwrap();
    assert!(steps > 500_000, "{} steps", steps);
    assert!(a.world().rebased > 100);
}

#[test]
fn refused_memory_gives_no_scene() {
    assert!(Aquarium::within(settings(Motion::Travel), 1, 240, 67, 64 << 10).is_none(), "64 KiB is too little");
    let a = Aquarium::within(settings(Motion::Travel), 1, 240, 67, 16 << 20).unwrap();
    assert!(a.workspace() < 2 << 20, "{} bytes at 240 × 67", a.workspace());
    let big = Aquarium::new(settings(Motion::Aquarium), 1, 4000, 4000).unwrap();
    assert_eq!((big.grid().cols, big.grid().rows), (512, 256), "the grid is bounded");
}

// The glyphs of a frame as text, for the eye and for the checks.
fn text(a: &Aquarium) -> String {
    let g = a.grid();
    let glyph = |c: Option<&Cell>| c.map_or('?', |c| c.ch as char);
    (0..g.rows).map(|r| (0..g.cols).map(|c| glyph(g.cell(c, r))).collect::<String>()).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_frame_shows_the_anemone_fish_and_water() {
    let mut a = Aquarium::new(settings(Motion::Aquarium), 3, 160, 48).unwrap();
    for _ in 0..40 { a.advance(STEP_MS); }
    a.render();
    let g = a.grid();
    let owners = |o: u8| g.owner.iter().filter(|&&x| x == o).count();
    let (fish, reef, water) = (owners(aquarium::draw::FISH) + owners(aquarium::draw::FIN), owners(aquarium::draw::REEF), owners(aquarium::draw::WATER));
    let n = g.cols * g.rows;
    assert!(fish > n / 200, "fish cover {} of {} cells:\n{}", fish, n, text(&a));
    assert!(reef > n / 20, "the anemone and its rock cover {} cells:\n{}", reef, text(&a));
    assert!(water > n / 5, "open water {} cells", water);
    assert!(g.cells.iter().all(|c| c.ch.is_ascii_graphic() || c.ch == b' '), "ASCII only");
    // A smaller grid after a resize: every cell drawn again, none left from the larger one.
    assert!(a.resize(100, 30));
    a.render();
    assert_eq!(a.grid().cells.len(), 3000);
    let again = a.grid().cells.clone();
    a.render();
    assert_eq!(a.grid().cells, again, "the same step draws the same frame");
    if std::env::var("AQUARIUM_SHOW").is_ok() { println!("{}", text(&a)); }
}

#[test]
fn travel_meets_every_design_and_passes_fish() {
    let mut a = Aquarium::new(settings(Motion::Travel), 11, 160, 48).unwrap();
    let mut seen = [false; 3];
    let mut passed = 0;
    let mut near: std::collections::HashMap<u64, F> = Default::default();
    for step in 0..(5 * 60 * 20) {
        a.advance(STEP_MS);
        let w = a.world();
        let cam = w.camera();
        for f in &w.fish {
            let dz = f.pos.z - cam.z;
            if dz > 0 && dz < q!(12.0) { seen[match f.design { Design::Clown => 0, Design::Chromis => 1, Design::Tang => 2 }] = true; }
            if let Some(&before) = near.get(&f.id) { if before > 0 && dz <= 0 { passed += 1; } }
            near.insert(f.id, dz);
        }
        if step % 600 == 0 { a.render(); }
    }
    assert_eq!(seen, [true; 3], "three designs within 12 units in five minutes");
    assert!(passed >= 5, "{} fish passed the camera", passed);
    let _ = SEG;
}
