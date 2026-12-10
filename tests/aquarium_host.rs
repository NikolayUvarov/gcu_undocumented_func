//! Host tests of wm's aquarium (000-APP-0171, docs/wm-aquarium-background.md): the fixed-point maths, the camera of
//! `travel` (continuous through every stop and leg), the same scene from the same seed and steps whatever the frames'
//! timing, 10 000 segments crossed and eight hours simulated within every cap, the static fallback when memory is
//! refused, and what a frame shows: three designs of fish, the anemone, open water and no stale cells. 000-APP-0172:
//! the view that turns, first person through one fish's turns and the window's moves both ways, and Showcase's cycles,
//! every handoff continuous with no fish made or lost there.
#![allow(dead_code)]
extern crate alloc;

#[path = "../wm/src/aquarium/mod.rs"]
mod aquarium;

use aquarium::fish::Design;
use aquarium::draw::{ahead, View};
use aquarium::math::{self, atan2, cos, exp_neg, mul, q, sin, sqrt, turn_to, Rng, F, ONE, V3};
use aquarium::world::{schedule, Eye, World, DWELL_MS, EASE_MS, FLOOR, LEG, SEG, TRAVEL_MS};
use aquarium::{Aquarium, Cell, Follow, Motion, Phase, Settings, Showtimes, CATCH_UP, STEP_MS};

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
    for motion in [Motion::Aquarium, Motion::Travel, Motion::FishEye, Motion::Showcase] {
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

// 000-APP-0172 ---------------------------------------------------------------------------------------------------

// The cells drawn by owner: fish, reef and open water.
fn owned(a: &Aquarium) -> (usize, usize, usize) {
    let g = a.grid();
    let n = |o: u8| g.owner.iter().filter(|&&x| x == o).count();
    (n(aquarium::draw::FISH) + n(aquarium::draw::FIN), n(aquarium::draw::REEF), n(aquarium::draw::WATER))
}

#[test]
fn a_view_turned_a_whole_turn_or_almost_none_is_the_view_along_z() {
    let cam = V3::new(q!(0.5), q!(0.2), q!(3.0));
    let level = View::new(cam, 160, 48, FLOOR);
    let whole = View::turned(cam, ONE / 4 + ONE, 0, 160, 48, FLOOR);
    let almost = View::turned(cam, ONE / 4 + 2, 0, 160, 48, FLOOR);
    assert!(level.level && whole.level && !almost.level);
    let mut rng = Rng::new(0x172);
    for _ in 0..2000 {
        let p = cam.add(V3::new(rng.range(-q!(8.0), q!(8.0)), rng.range(-q!(2.0), q!(2.0)), rng.range(q!(0.5), q!(30.0))));
        let (a, b, c) = (level.project(p), whole.project(p), almost.project(p));
        assert_eq!(a.map(|a| (a.x, a.y)), b.map(|b| (b.x, b.y)), "a whole turn more is the same view");
        let on_screen = |a: &aquarium::draw::P2| (0..160).contains(&a.col()) && (0..48).contains(&a.row());
        if let (Some(a), Some(c)) = (a.filter(on_screen), c) {
            // the general path through the camera's axes lands within a tenth of a cell of the level one
            assert!((a.x - c.x).abs() < 6554 && (a.y - c.y).abs() < 6554, "{:?} {:?} at {:?}", a, c, p);
        }
    }
    for row in 0..48 {
        let (a, c) = (level.background(row), almost.background(row));
        let channel = |v: u32, k: u32| ((v >> k) & 0xFF) as i32;
        assert!([0, 8, 16].iter().all(|&k| (channel(a, k) - channel(c, k)).abs() <= 3), "row {}: {:06x} against {:06x}", row, a, c);
    }
}

#[test]
fn a_half_turn_sees_what_was_behind_and_a_pitch_moves_the_horizon() {
    let cam = V3::new(0, 0, q!(20.0));
    let forward = View::new(cam, 160, 48, FLOOR);
    let back = View::turned(cam, ONE * 3 / 4, 0, 160, 48, FLOOR);
    let behind = V3::new(q!(1.0), 0, q!(15.0));
    assert!(forward.project(behind).is_none(), "behind the view along +z");
    let seen = back.project(behind).expect("seen when turned back");
    assert!(seen.x < back.cx as i64, "+x on the left looking along -z");
    assert!(back.project(V3::new(0, 0, q!(25.0))).is_none(), "what was ahead is behind now");
    let quarter = View::turned(cam, 0, 0, 160, 48, FLOOR);
    let side = quarter.project(V3::new(q!(5.0), 0, q!(20.0))).expect("along +x");
    assert!((side.x - quarter.cx as i64).abs() < ONE as i64 && (side.y - quarter.cy as i64).abs() < ONE as i64, "on the axis, in the middle");
    // Looking up, a far point at the camera's height sinks on the screen; looking down, it rises.
    let far = V3::new(0, 0, q!(60.0));
    let (up, down) = (View::turned(cam, ONE / 4, ONE / 20, 160, 48, FLOOR), View::turned(cam, ONE / 4, -ONE / 20, 160, 48, FLOOR));
    let at = |v: &View| v.project(far).unwrap().y;
    assert!(at(&up) > at(&forward) + (4 << 16) && at(&down) < at(&forward) - (4 << 16), "{} {} {}", at(&up) >> 16, at(&forward) >> 16, at(&down) >> 16);
}

// The camera's place along the reef, which rebasing does not move.
fn absolute(w: &World, at: V3) -> (F, i64) { (at.x, w.origin * SEG as i64 + at.z as i64) }

// How far the camera moved between two steps (its place counted absolutely) and how far it turned.
fn moved(w: &World, before: (Eye, i64), now: Eye) -> (i64, F) {
    let (x0, z0) = (before.0.at.x, before.1);
    let (x1, z1) = absolute(w, now.at);
    let (dx, dy, dz) = ((x1 - x0) as i64, (now.at.y - before.0.at.y) as i64, z1 - z0);
    let far = ((dx * dx + dy * dy + dz * dz) as f64).sqrt() as i64;
    (far, turn_to(before.0.yaw, now.yaw).abs().max(turn_to(before.0.pitch, now.pitch).abs()))
}

#[test]
fn first_person_follows_one_fish_through_turns_and_shows_what_was_behind() {
    let mut a = Aquarium::new(settings(Motion::FishEye), 7, 160, 48).unwrap();
    let first = a.world().follow.expect("a fish followed from the start");
    let (mut last, mut unwrapped) = ((a.world().eye, absolute(a.world(), a.world().eye.at).1), 0i64);
    let (mut turns, mut back, mut forth, mut worst, mut fastest, mut others) = (0, None, 0u64, 0, 0, 0);
    let rebased = a.world().rebased;
    for step in 0..24_000u64 {
        a.advance(STEP_MS);
        let w = a.world();
        if step % 20 == 0 { w.check().unwrap_or_else(|e| panic!("step {}: {}", step, e)); }
        assert_eq!(w.follow, Some(first), "the fish followed is kept");
        let f = w.fish.iter().find(|f| f.id == first).unwrap();
        assert_eq!((w.eye.yaw, w.eye.pitch), (f.yaw, f.pitch), "the eye looks along the fish's heading");
        let (far, turn) = moved(w, last, w.eye);
        (worst, fastest) = (worst.max(turn), fastest.max(far));
        let before = unwrapped.div_euclid(ONE as i64);
        unwrapped += turn_to(last.0.yaw, w.eye.yaw) as i64;
        if unwrapped.div_euclid(ONE as i64) != before { turns += 1; }
        let along = ahead(w.eye.yaw).z;
        // Only the fish followed is hidden: another a few units in front is drawn.
        let view = w.view(160, 48);
        let in_front = if others < 20 && step % 10 == 0 {
            w.fish.iter().filter(|f| f.id != first).filter_map(|f| view.project(f.pos).filter(|p| p.z > q!(1.5) && p.z < q!(12.0)))
                .find(|p| (2..158).contains(&p.col()) && (2..46).contains(&p.row()))
        } else { None };
        last = (w.eye, absolute(w, w.eye.at).1);
        if along < -q!(0.7) && back.is_none() {
            // Turned back: the reef behind the old view is drawn.
            a.render();
            let (_, reef, water) = owned(&a);
            let drawn = text(&a).chars().filter(|c| !c.is_whitespace()).count();
            assert!(reef > 20 && water > 160 * 48 / 10 && drawn > 160 * 48 / 5, "{} reef, {} water and {} drawn cells looking back:\n{}", reef, water, drawn, text(&a));
            back = Some(step);
        }
        if along > q!(0.7) && back.is_some() { forth += 1; }
        if let Some(p) = in_front {
            // drawn there, unless something nearer covers it
            a.render();
            let g = a.grid();
            let near = |c: i64, r: i64| { let i = r as usize * g.cols + c as usize; g.owner[i] == aquarium::draw::FISH || g.owner[i] == aquarium::draw::FIN || g.depth[i] < p.z };
            assert!((-1..=1).any(|dr| (-1..=1).any(|dc| near(p.col() + dc, p.row() + dr))), "a fish at {:?} not drawn:\n{}", p, text(&a));
            others += 1;
        }
    }
    assert!(worst < q!(0.03), "the heading turned {} turns in a step", worst as f64 / 65536.0);
    assert!(fastest < q!(0.25) as i64, "the eye moved {} in a step", fastest as f64 / 65536.0);
    assert!(turns >= 1, "the yaw wrapped {} times", turns);
    assert!(back.is_some() && forth > 0, "turned back at {:?} and along +z again for {} steps", back, forth);
    assert!(a.world().rebased > rebased, "the window moved");
    assert!(others >= 5, "another fish seen in front {} times", others);
}

#[test]
fn the_window_moves_ten_thousand_segments_both_ways_in_first_person() {
    let mut w = World::new(0x172, Motion::FishEye, 5, 5).unwrap();
    let bytes = w.bytes();
    let first = w.origin;
    // a clownfish of the first anemone, which wanders on once its anemone is left behind
    assert!(matches!(w.fish.iter().find(|f| Some(f.id) == w.follow).unwrap().role, aquarium::fish::Role::Resident { .. }));
    let id = w.follow.unwrap();
    let mut way = -q!(4.0);
    let mut ids = std::collections::HashSet::new();
    let (mut least, mut most) = (first, first);
    for step in 0.. {
        // The fish followed carried half a segment a step: backwards first, then forwards.
        let f = w.fish.iter_mut().find(|f| f.id == id).unwrap();
        (f.pos.z, f.target.z) = (f.pos.z + way, f.target.z + way);
        w.step();
        if step % 20 == 0 { w.check().unwrap_or_else(|e| panic!("step {}: {}", step, e)); }
        assert_eq!(w.bytes(), bytes);
        assert_eq!(w.follow, Some(id));
        for f in &w.fish { ids.insert(f.id); }
        (least, most) = (least.min(w.origin), most.max(w.origin));
        if way < 0 && w.origin <= first - 10_000 { way = q!(4.0); }
        if way > 0 && w.origin >= first { break; }
    }
    w.check().unwrap();
    assert!(least <= first - 10_000 && most >= first, "from {} to {} and back", least, most);
    assert!(w.rebased >= 20_000, "rebased {} times", w.rebased);
    assert!(ids.len() > 100, "{} fish met", ids.len());
}

// A showcase of short phases: 10 s at the anemone, 10 travelling, 10 as a fish, 2 s blends.
fn quick() -> Settings { Settings { show: Showtimes { anemone: 10, travel: 10, fish: 10, blend: 2 }, ..settings(Motion::Showcase) } }

#[test]
fn showcase_cycles_with_every_handoff_continuous() {
    let mut w = World::new(7, Motion::Showcase, 3, 5).unwrap();
    w.times = Showtimes { anemone: 10, travel: 10, fish: 10, blend: 2 };
    w.phase_left = 200;
    assert_eq!(w.phase, Phase::Anemone, "it starts at the first anemone");
    let mut phases = vec![w.phase];
    let (mut last, mut worst, mut fastest) = ((w.eye, absolute(&w, w.eye.at).1), 0, 0);
    let (mut fish_followed, mut compared) = (std::collections::HashSet::new(), 0);
    let ids = |w: &World| { let mut v: Vec<u64> = w.fish.iter().map(|f| f.id).collect(); v.sort_unstable(); v };
    for step in 0..(8 * 60 * 20) {
        let (before, follow) = (w.phase, w.follow);
        // The same step with the phase a step longer: what the handoff alone changes.
        let mut held = w.clone();
        held.phase_left += 1;
        w.step();
        if step % 20 == 0 { w.check().unwrap_or_else(|e| panic!("step {}: {}", step, e)); }
        let (far, turn) = moved(&w, last, w.eye);
        (worst, fastest) = (worst.max(turn), fastest.max(far));
        if w.phase != before {
            phases.push(w.phase);
            held.step();
            // a handoff on the phase's clock: the step held makes and retires the same fish (an arrival is no such)
            if held.phase == before {
                assert_eq!((ids(&w), w.made, w.retired), (ids(&held), held.made, held.retired), "{:?} to {:?} at step {} made or retired fish", before, w.phase, step);
                compared += 1;
            }
            if w.phase == Phase::Fish { assert_eq!(w.follow, follow, "the fish blended to is the one shown"); }
        }
        if w.phase == Phase::Fish {
            let id = w.follow.unwrap();
            fish_followed.insert(id);
            let f = w.fish.iter().find(|f| f.id == id).unwrap();
            assert_eq!((w.eye.yaw, w.eye.pitch), (f.yaw, f.pitch), "as the fish, along its heading");
        }
        last = (w.eye, absolute(&w, w.eye.at).1);
    }
    let order = [Phase::Anemone, Phase::Travel, Phase::ToFish, Phase::Fish, Phase::FromFish, Phase::Return];
    for pair in phases.windows(2) {
        let at = order.iter().position(|&p| p == pair[0]).unwrap();
        assert_eq!(pair[1], order[(at + 1) % order.len()], "{:?}", phases);
    }
    let cycles = phases.iter().filter(|&&p| p == Phase::Fish).count();
    assert!(cycles >= 4 && compared >= 4 * 4, "{} cycles, {} handoffs held: {:?}", cycles, compared, phases);
    assert!(fish_followed.len() >= 2, "{} fish shown", fish_followed.len());
    assert!(worst < q!(0.03), "turned {} turns in a step", worst as f64 / 65536.0);
    assert!(fastest < q!(0.25) as i64, "moved {} in a step", fastest as f64 / 65536.0);
}

#[test]
fn showcase_holds_when_paused_and_catches_up_a_few_steps_when_covered() {
    let mut a = Aquarium::new(quick(), 3, 120, 40).unwrap();
    for _ in 0..100 { a.advance(STEP_MS); }
    let (digest, left) = (a.digest(), a.world().phase_left);
    a.settings.paused = true;
    assert_eq!(a.advance(600_000), 0);
    assert_eq!((a.digest(), a.world().phase_left), (digest, left), "paused, the phase's clock holds");
    a.settings.paused = false;
    let phase = a.world().phase;
    assert_eq!(a.advance(600_000), CATCH_UP, "ten minutes covered: a few steps");
    assert_eq!((a.world().phase, a.world().phase_left), (phase, left - CATCH_UP as u32), "no phase run through");
}

#[test]
fn motions_change_within_one_reef_and_a_missing_fish_is_refused() {
    let mut a = Aquarium::new(settings(Motion::Travel), 5, 120, 40).unwrap();
    for _ in 0..200 { a.advance(STEP_MS); }
    let seed = a.seed;
    let ids = |a: &Aquarium| { let mut v: Vec<u64> = a.world().fish.iter().map(|f| f.id).collect(); v.sort_unstable(); v };
    let (fish, eye) = (ids(&a), a.world().eye);
    assert!(a.configure(Settings { seed: Some(seed), ..settings(Motion::FishEye) }));
    assert_eq!((a.seed, ids(&a)), (seed, fish), "fish-eye keeps the reef and its fish");
    assert_eq!(a.world().eye, eye, "the camera blends from where it was");
    let tag = a.world().followed().unwrap().0;
    let (n, _) = a.news();
    assert_eq!(n, Some(a.world().followed()), "the fish followed told once");
    assert_eq!(a.news().0, None);
    // A number no fish has: refused by name, the fish followed kept, the scene going on.
    assert!(a.configure(Settings { seed: Some(seed), follow: Follow::Number(9999), ..settings(Motion::FishEye) }));
    assert_eq!((a.refused, a.world().followed().unwrap().0), (Some(9999), tag));
    for _ in 0..40 { assert_eq!(a.advance(STEP_MS), 1); }
    // Another live fish by its number.
    let other = a.world().fish.iter().map(|f| f.tag).find(|&t| t != tag).unwrap();
    assert!(a.configure(Settings { seed: Some(seed), follow: Follow::Number(other), ..settings(Motion::FishEye) }));
    a.advance(STEP_MS);
    assert_eq!((a.refused, a.world().followed().unwrap().0), (None, other));
    let fish = ids(&a);
    assert!(a.configure(Settings { seed: Some(seed), ..settings(Motion::Showcase) }));
    assert_eq!((ids(&a), a.world().phase), (fish, Phase::Fish), "showcase goes on as the fish followed");
    // aquarium and travel start the reef again, as before
    assert!(a.configure(Settings { seed: Some(seed), ..settings(Motion::Aquarium) }));
    assert_eq!(a.digest(), Aquarium::new(Settings { seed: Some(seed), ..settings(Motion::Aquarium) }, seed, 120, 40).unwrap().digest());
}
