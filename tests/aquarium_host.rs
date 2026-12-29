//! Host tests of wm's aquarium (000-APP-0171, docs/wm-aquarium-background.md): the fixed-point maths, the camera of
//! `travel` (continuous through every stop and leg), the same scene from the same seed and steps whatever the frames'
//! timing, 10 000 segments crossed and eight hours simulated within every cap, the static fallback when memory is
//! refused, and what a frame shows: three designs of fish, the anemone, open water and no stale cells. 000-APP-0172:
//! the view that turns, first person through one fish's turns and the window's moves both ways, and Showcase's cycles,
//! every handoff continuous with no fish made or lost there. 000-APP-0173: a morsel eaten once by one fish and back
//! where the seed puts it, food eaten and drawn in every camera mode within its pool, the unicornfish's and the moray's
//! shapes and swimming apart from the others, and beams that stand in the world as the camera moves and turns.
//! 000-APP-0174: the intelligence off by default, no decision asked while off, `on` refused by name on an absent backend
//! or without the model's memory, decisions bounded a step and put off within the pool, the fish and the camera kept
//! across a switch, steering-v1 in Q16.16 within 1e-3 of the float network, and the fish it steers eating and in the water.
#![allow(dead_code)]
extern crate alloc;

use std::cell::RefCell;
use std::rc::Rc;

#[path = "../wm/src/aquarium/mod.rs"]
mod aquarium;

use aquarium::fish::{Design, Fish, Role, Spine, DESIGNS, HUNGRY, JOINTS};
use aquarium::food::{Shrimp, PER_SEGMENT, RESPAWN};
use aquarium::draw::{ahead, beam_at, pool, shafts, stands, Beam, Grid, Palette, Tint, View, FIN, FISH, FOG_FAR, FOG_NEAR, FOOD, MOTE, REEF, SAND, WATER};
use aquarium::math::{self, atan2, cos, exp_neg, mul, q, sin, sqrt, turn_to, Rng, F, ONE, V3};
use aquarium::world::{schedule, Eye, World, DWELL_MS, EASE_MS, FLOOR, LEG, SEG, TRAVEL_MS};
use aquarium::brain::{Brain, Steer, BUDGETS_US, BUDGET_US, PER_STEP, RATE, RATES, STEPS_A_SECOND};
use aquarium::steering;
use aquarium::world::MAX_FISH;
use aquarium::{Aquarium, Backend, Cell, Detail, Follow, Motion, Phase, Refusal, Settings, Showtimes, CATCH_UP, STEP_MS};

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
    let (mut most_fish, mut designs) = (0, [false; 5]);
    let bytes = w.bytes();
    let mut ids = std::collections::HashSet::new();
    while w.origin - first < 10_000 {
        w.step();
        if w.steps % 20 == 0 { w.check().unwrap_or_else(|e| panic!("step {}: {}", w.steps, e)); }
        most_fish = most_fish.max(w.fish.len());
        for f in &w.fish {
            designs[DESIGNS.iter().position(|&d| d == f.design).unwrap()] = true;
            ids.insert(f.id);
        }
        assert_eq!(w.bytes(), bytes, "memory stays where it began");
    }
    w.check().unwrap();
    assert!(w.rebased >= 10_000, "rebased {} times", w.rebased);
    assert!(most_fish <= 32 && most_fish >= 12, "{} fish at most", most_fish);
    assert_eq!(designs, [true; 5], "every design met");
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
    let mut seen = [false; 5];
    let mut passed = 0;
    let mut near: std::collections::HashMap<u64, F> = Default::default();
    for step in 0..(5 * 60 * 20) {
        a.advance(STEP_MS);
        let w = a.world();
        let cam = w.camera();
        for f in &w.fish {
            let dz = f.pos.z - cam.z;
            if dz > 0 && dz < q!(12.0) { seen[DESIGNS.iter().position(|&d| d == f.design).unwrap()] = true; }
            if let Some(&before) = near.get(&f.id) { if before > 0 && dz <= 0 { passed += 1; } }
            near.insert(f.id, dz);
        }
        if step % 600 == 0 { a.render(); }
    }
    eprintln!("designs seen in five minutes: {:?}", seen);
    assert_eq!(seen, [true; 5], "every design within 12 units in five minutes");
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

// 000-APP-0173 ---------------------------------------------------------------------------------------------------

fn shrimp_at(p: V3) -> Shrimp {
    let mut m = Shrimp::default();
    m.home = p.sub(m.at(0));
    m
}

#[test]
fn fins_reef_and_food_share_one_close_plane_in_both_lenses() {
    use aquarium::{draw::NEAR, Lens};
    assert_eq!(NEAR, q!(0.015));
    for lens in [Lens::Normal, Lens::Fisheye] {
        let view = View::new(V3::default(), 512, 256, FLOOR).through(lens, ONE);
        let front = V3::new(0, 0, q!(0.12));
        let back = V3::new(0, 0, -q!(0.06));
        assert!(view.project(V3::new(0, 0, NEAR - 1)).is_none());
        assert!(view.project(V3::new(0, 0, NEAR)).is_some());
        assert!(view.segment(back, back).is_none());
        for (a, b) in [(front, back), (back, front)] {
            let (p, q) = view.segment(a, b).unwrap();
            assert_eq!((p.z.min(q.z), p.z.max(q.z)), (NEAR, front.z));
        }
        let mut grid = Grid::new(512, 256).unwrap();
        for design in DESIGNS {
            for z in [NEAR, q!(0.12), q!(0.249)] {
                let mut fish = Fish::new(7, design, q!(1.7), Role::Wander, V3::new(0, 0, z), 0, Rng::new(1));
                fish.phase = q!(0.25);
                grid.clear(&view);
                assert!(fish.draw(&mut grid, &view, 0, Detail::High) > 0);
            }
            let fish = Fish::new(7, design, q!(0.3), Role::Wander, front, 0, Rng::new(7));
            grid.clear(&view);
            fish.draw(&mut grid, &view, 0, Detail::Normal);
            assert!(grid.owner.contains(&FISH), "{design:?} {lens:?}");
        }
        let fish = Fish::new(8, Design::Clown, ONE, Role::Wander, back, ONE / 4, Rng::new(7));
        grid.clear(&view);
        fish.draw(&mut grid, &view, 0, Detail::Normal);
        assert!(grid.owner.contains(&FISH), "a visible snout with its centre behind the eye");
    }
}

#[test]
fn close_shrimp_stays_in_view_until_the_bite_then_leaves_crumbs() {
    use aquarium::Lens;
    for (cols, rows) in [(160, 48), (430, 90), (512, 256), (45, 90)] {
        let mut grid = Grid::new(cols, rows).unwrap();
        for (lens, eye) in [(Lens::Normal, ONE), (Lens::Fisheye, ONE / 2), (Lens::Fisheye, ONE)] {
            let v = View::new(V3::default(), cols, rows, FLOOR).through(lens, eye);
            for step in (6..=33).rev() {
                let mut m = shrimp_at(V3::new(0, 0, step * ONE / 100));
                grid.clear(&v);
                m.draw(&mut grid, &v, 0);
                assert!(grid.cells.iter().enumerate().any(|(i, c)| {
                    grid.owner[i] == FOOD && (cols / 4..3 * cols / 4).contains(&(i % cols)) && matches!(c.ch, b'(' | b')' | b'@')
                }), "{cols}x{rows} {lens:?} {eye} depth {step}/100");
                if step == 14 {
                    assert!(v.project(m.at(0)).is_some(), "the reef and shrimp use the same near plane");
                    assert!(m.eat(m.at(0)));
                    for age in [0, 3, 14] {
                        m.gone = RESPAWN - age;
                        grid.clear(&v);
                        m.draw(&mut grid, &v, 0);
                        assert_eq!(grid.owner.contains(&FOOD), age < 14);
                        assert!(grid.cells.iter().all(|c| c.ch == b' ' || c.ch == b'.'));
                    }
                }
            }
        }
    }
}

#[test]
fn close_shrimp_in_the_live_reef_is_visible_for_the_last_eight_steps_before_contact() {
    use aquarium::Lens;
    // Seed 2026 reaches the reef plane at 54 s and the fourth bite at 54.4 s.
    for lens in [Lens::Normal, Lens::Fisheye] {
        let mut a = Aquarium::new(Settings { lens, ..settings(Motion::FishEye) }, 2026, 430, 90).unwrap();
        for _ in 0..1079 { a.advance(STEP_MS); }
        let eaten = a.world().eaten;
        for step in 0..=8 {
            a.advance(STEP_MS);
            let bite = step == 8;
            assert_eq!(a.world().eaten, eaten + u64::from(bite));
            let g = a.render();
            let near = |i: usize| g.owner[i] == FOOD && g.depth[i] < q!(0.25);
            assert!(g.cells.iter().enumerate().any(|(i, c)| near(i) && if bite {
                c.ch == b'.'
            } else {
                matches!(c.ch, b'(' | b')' | b'@')
            }), "{lens:?}, step {step}, bite {bite}");
        }
    }
}

#[test]
fn a_missed_close_shrimp_reaches_the_edge_before_leaving_the_frame() {
    use aquarium::Lens;
    let mut grid = Grid::new(430, 90).unwrap();
    let m = shrimp_at(V3::new(0, 0, q!(0.18)));
    for lens in [Lens::Normal, Lens::Fisheye] {
        let mut last = None;
        let mut gone = false;
        for step in 0..=140 {
            let v = View::new(V3::new(step * ONE / 100, 0, 0), 430, 90, FLOOR).through(lens, ONE);
            grid.clear(&v);
            m.draw(&mut grid, &v, 0);
            let right = grid.owner.iter().enumerate().filter(|(_, o)| **o == FOOD).map(|(i, _)| i % grid.cols).max();
            if let Some(col) = right {
                assert!(!gone, "reappeared at step {step} with {lens:?}");
                last = Some(col);
            } else { gone = true; }
        }
        assert!(gone && last.is_some_and(|col| col < 24), "last visible column {last:?} with {lens:?}");
        assert!(m.here());
    }
}

#[test]
fn a_close_shrimp_can_straddle_the_eye_but_never_draws_from_behind() {
    let mut grid = Grid::new(160, 48).unwrap();
    let v = View::turned(V3::default(), 0, 0, 160, 48, FLOOR);
    for (depth, visible) in [(0, true), (-q!(0.02), true), (-q!(0.3), false)] {
        let m = shrimp_at(V3::new(depth, 0, 0));
        grid.clear(&v);
        m.draw(&mut grid, &v, 0);
        assert_eq!(grid.owner.contains(&FOOD), visible);
        assert!(grid.depth.iter().all(|&z| z > 0));
        if visible {
            grid.depth.fill(q!(0.001));
            grid.owner.fill(REEF);
            m.draw(&mut grid, &v, 0);
            assert!(!grid.owner.contains(&FOOD), "nearer objects still occlude it");
        }
    }
}

// The morsels of the window: (segment id, number, the morsel).
fn morsels(w: &World) -> Vec<(i64, u8, Shrimp)> {
    w.segs.iter().flat_map(|s| s.food[..s.nfood].iter().enumerate().map(move |(k, m)| (s.id, k as u8, *m))).collect()
}

#[test]
fn a_morsel_is_eaten_once_by_one_fish_and_comes_back_where_the_seed_puts_it() {
    let setup = || {
        let mut w = World::new(0xF00D, Motion::Aquarium, 3, 5).unwrap();
        for _ in 0..20 { w.step(); }
        let (id, k, m) = morsels(&w).into_iter().find(|m| m.2.here()).expect("a morsel in the window");
        // every other morsel gone a while, every fish full but two, whose mouths are at the morsel and after it
        for s in w.segs.iter_mut() { for (j, o) in s.food.iter_mut().enumerate() { if (s.id, j as u8) != (id, k) { o.gone = RESPAWN; } } }
        for f in w.fish.iter_mut() { f.hunger = 0; }
        let t = w.time() + q!(0.05);
        let p = m.at(t);
        for (n, f) in w.fish.iter_mut().take(2).enumerate() {
            f.yaw = if n == 0 { 0 } else { ONE / 2 };
            f.pitch = 0;
            f.pos = p.sub(f.heading().scale(mul(f.length, q!(0.45))));
            (f.hunger, f.prey, f.timer, f.target) = (ONE, Some((id, k)), q!(5.0), p);
        }
        (w, id, k, m)
    };
    let (mut w, id, k, m) = setup();
    let ids: Vec<u64> = w.fish.iter().take(2).map(|f| f.id).collect();
    w.step();
    w.check().unwrap();
    assert_eq!(w.eaten, 1, "one bite");
    let fed: Vec<&Fish> = w.fish.iter().filter(|f| ids.contains(&f.id) && f.hunger < HUNGRY).collect();
    assert_eq!(fed.len(), 1, "one fish ate: hungers {:?}", w.fish.iter().take(2).map(|f| f.hunger).collect::<Vec<_>>());
    assert!(w.fish.iter().filter(|f| ids.contains(&f.id)).all(|f| f.prey.is_none()), "neither goes on after it");
    let gone = morsels(&w).into_iter().find(|o| (o.0, o.1) == (id, k)).unwrap().2;
    assert_eq!((gone.gone, gone.gen), (RESPAWN, 1), "gone for its time, eaten once");
    // Nobody can eat it while it is gone, and it is back after 30 s, where (seed, segment, number, meals) put it.
    let mut steps = 0;
    while morsels(&w).into_iter().find(|o| (o.0, o.1) == (id, k)).unwrap().2.gone > 0 {
        w.step();
        steps += 1;
        assert_eq!(w.eaten, 1, "eaten once");
    }
    assert_eq!(steps, RESPAWN as u32);
    let back = morsels(&w).into_iter().find(|o| (o.0, o.1) == (id, k)).unwrap().2;
    assert_eq!(back.gen, 1);
    assert_ne!(back.home, m.home, "somewhere else in its segment");
    let start = (id - w.origin) * SEG as i64;
    assert!((back.home.z as i64) >= start && (back.home.z as i64) < start + SEG as i64, "within its segment");
    assert!(back.home.y > FLOOR && back.home.y < FLOOR + q!(1.0), "near the floor");
    let (mut again, ..) = setup();
    for _ in 0..=RESPAWN { again.step(); }
    let twin = morsels(&again).into_iter().find(|o| (o.0, o.1) == (id, k)).unwrap().2;
    assert_eq!(twin.home, back.home, "the same morsel from the same seed and meals");
}

#[test]
fn food_is_eaten_and_drawn_in_every_motion_within_its_pool() {
    for motion in [Motion::Aquarium, Motion::Travel, Motion::FishEye, Motion::Showcase] {
        let mut a = Aquarium::new(Settings { density: 4, ..settings(motion) }, 0x5A, 160, 48).unwrap();
        let bytes = a.workspace();
        let (mut drawn, mut most, mut hungry) = (0, 0, 0);
        for step in 0..(5 * 60 * 20) {
            a.advance(STEP_MS);
            let w = a.world();
            if step % 20 == 0 { w.check().unwrap_or_else(|e| panic!("{:?} step {}: {}", motion, step, e)); }
            most = most.max(morsels(w).len());
            hungry += w.fish.iter().filter(|f| f.prey.is_some()).count();
            if step % 50 == 0 {
                a.render();
                if a.grid().owner.contains(&FOOD) { drawn += 1; }
                assert_eq!(a.workspace(), bytes);
            }
        }
        let w = a.world();
        eprintln!("{:?}: {} eaten, {} frames of 120 with food, {} morsels at most, {} fish-steps hunting", motion, w.eaten, drawn, most, hungry);
        assert!(most <= PER_SEGMENT * 12, "the pool is bounded");
        assert!(w.eaten >= 1, "{:?}: fish eat", motion);
        assert!(drawn >= 6, "{:?}: food drawn in {} frames", motion, drawn);
    }
}

// One fish of `design`, `length` long, alone in a grid of 200 × 60, swimming to the right three units ahead of the
// camera, its tail beating at `phase`: the cells it covers, (left, right, top, bottom), and the cell of its snout.
fn alone(design: Design, length: F, phase: F) -> (Grid, (i64, i64, i64, i64), (i64, i64)) {
    let view = View::new(V3::new(0, 0, 0), 200, 60, FLOOR);
    let mut grid = Grid::new(200, 60).unwrap();
    grid.clear(&view);
    let mut f = Fish::new(7, design, length, Role::Wander, V3::new(0, 0, q!(3.0)), 0, Rng::new(1));
    f.phase = phase;
    f.draw(&mut grid, &view, 0, Detail::Normal);
    let mut b = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
    for r in 0..60 { for c in 0..200 {
        if [FISH, FIN].contains(&grid.owner[r * 200 + c]) { b = (b.0.min(c as i64), b.1.max(c as i64), b.2.min(r as i64), b.3.max(r as i64)); }
    } }
    let snout = view.project(f.mouth()).unwrap();
    (grid, b, (snout.col(), snout.row()))
}

// How many times the body's bend changes sign from the snout to the tail.
fn crossings(design: Design, phase: F) -> usize {
    let mut f = Fish::new(7, design, ONE, Role::Wander, V3::default(), 0, Rng::new(1));
    f.phase = phase;
    let bends: Vec<F> = (0..=64).map(|i| f.sway(i * ONE / 64)).collect();
    bends.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count()
}

#[test]
fn the_unicornfish_and_the_moray_differ_from_the_others_in_shape_and_swimming() {
    let aspect = |d: Design| { let (_, b, _) = alone(d, ONE, 0); ((b.1 - b.0 + 1) as F * ONE) / (2 * (b.3 - b.2 + 1)) as F };
    let shapes: Vec<(Design, F)> = DESIGNS.iter().map(|&d| (d, aspect(d))).collect();
    eprintln!("length over height, in units: {:?}", shapes.iter().map(|(d, a)| (d, *a as f64 / 65536.0)).collect::<Vec<_>>());
    let moray = aspect(Design::Moray);
    assert!(moray > 5 * ONE, "a moray is long and thin: {}", moray as f64 / 65536.0);
    assert!(shapes.iter().filter(|s| s.0 != Design::Moray).all(|s| s.1 * 2 < moray), "and twice as long for its height as any other");
    // The horn: cells ahead of the unicornfish's snout and above it, none ahead of the tang's.
    let (grid, b, snout) = alone(Design::Unicorn, ONE, 0);
    let ahead: Vec<(i64, i64)> = (0..60).flat_map(|r| (0..200).map(move |c| (c as i64, r as i64)))
        .filter(|&(c, r)| c > snout.0 + 1 && grid.owner[(r * 200 + c) as usize] == FIN).collect();
    assert!(ahead.len() >= 3 && ahead.iter().all(|&(_, r)| r <= snout.1), "the horn ahead of the snout and above it: {:?} from {:?}", ahead, snout);
    assert!(b.1 > snout.0 + 2);
    let (_, tang, snout) = alone(Design::Tang, ONE, 0);
    assert!(tang.1 <= snout.0 + 1, "no horn on a tang: {} from {}", tang.1, snout.0);
    // Swimming: more than a whole wave along a moray's body at every beat, at most one sign change along any other's.
    let over = |d: Design| (0..32).map(|k| crossings(d, k * ONE / 32)).collect::<Vec<_>>();
    let m = over(Design::Moray);
    assert!(m.iter().all(|&n| n >= 2), "a moray's waves: {:?}", m);
    for d in [Design::Clown, Design::Chromis, Design::Tang, Design::Unicorn] {
        let n = over(d);
        assert!(n.iter().filter(|&&c| c <= 1).count() >= 24, "{:?}'s waves: {:?}", d, n);
    }
    // The moray swims slower for its length: the same effort carries it fewer body lengths.
    let run = |d: Design| { let mut f = Fish::new(7, d, ONE, Role::Wander, V3::default(), 0, Rng::new(1)); f.target = V3::new(q!(100.0), 0, 0); f.cruise = ONE; for _ in 0..200 { f.step(); } f.pos.x };
    assert!(run(Design::Moray) * 2 < run(Design::Clown), "moray {} clown {}", run(Design::Moray), run(Design::Clown));
}

// The cells a view's beams light, alone: (col, row) of each whose water they brighten by a twentieth or more.
fn beams(view: &View, t: F, seed: u64, base: i64) -> Vec<(usize, usize)> {
    let mut g = Grid::new(view.cols, view.rows).unwrap();
    g.clear(view);
    let clear = g.cells.clone();
    shafts(&mut g, view, t, seed, base, 100);
    let sum = |c: u32| (c >> 16 & 255) + (c >> 8 & 255) + (c & 255);
    (0..g.cells.len()).filter(|&i| sum(g.cells[i].bg) * 20 >= sum(clear[i].bg) * 21 + 20).map(|i| (i % view.cols, i / view.cols)).collect()
}

// The shift in columns that lays the most of `a`'s lit cells on `b`'s.
fn shift(a: &[(usize, usize)], b: &[(usize, usize)]) -> i64 {
    let b: std::collections::HashSet<(i64, i64)> = b.iter().map(|&(c, r)| (c as i64, r as i64)).collect();
    (-60..=60).max_by_key(|dx| (a.iter().filter(|&&(c, r)| b.contains(&(c as i64 + dx, r as i64))).count(), -(*dx as i64).abs())).unwrap()
}

#[test]
fn beams_stand_in_the_world_as_the_camera_moves_and_turns() {
    let (seed, base) = (0xBEA, 400 * ONE as i64);
    let cam = V3::new(0, q!(-0.25), q!(20.0));
    let a = beams(&View::new(cam, 160, 48, FLOOR), 0, seed, base);
    assert!(a.len() > 100, "{} cells lit", a.len());
    // The camera a unit to the right: the beams go left on the screen, and further for the near ones.
    let b = beams(&View::new(cam.add(V3::new(ONE, 0, 0)), 160, 48, FLOOR), 0, seed, base);
    assert_ne!(a, b);
    assert!(shift(&a, &b) < 0, "they move left: {}", shift(&a, &b));
    // Turned a little to the left: the beams go right; a half turn shows others.
    let c = beams(&View::turned(cam, ONE / 4 + q!(0.03), 0, 160, 48, FLOOR), 0, seed, base);
    // 0.03 of a turn is 120 × tan(10.8°), 23 columns
    assert!((18..=28).contains(&shift(&a, &c)), "they move right: {}", shift(&a, &c));
    let d = beams(&View::turned(cam, ONE * 3 / 4, 0, 160, 48, FLOOR), 0, seed, base);
    assert!(!d.is_empty() && d != a);
    // Whatever is nearer than a beam keeps its colour.
    let view = View::new(cam, 160, 48, FLOOR);
    let mut g = Grid::new(160, 48).unwrap();
    g.clear(&view);
    for z in g.depth.iter_mut() { *z = q!(1.0); }
    let before = g.cells.clone();
    shafts(&mut g, &view, 0, seed, base, 100);
    assert_eq!(g.cells, before, "nothing in front of a beam is lit");
    // Walking and turning through the beams, past their feet and under them: never a streak, a row lit across most of
    // the screen while the rows two above and below it are lit across less than half as much.
    for k in 0..400 {
        let at = cam.add(V3::new(mul(q!(3.0), sin(k * ONE / 400)), 0, k * q!(0.05)));
        let view = View::turned(at, (k * ONE / 160) & 0xFFFF, mul(q!(0.04), sin(k * ONE / 50)), 160, 48, FLOOR);
        let lit = beams(&view, k * q!(0.05), seed, base);
        let n: Vec<usize> = (0..48).map(|r| lit.iter().filter(|c| c.1 == r).count()).collect();
        for r in 0..48usize {
            let near = [r.checked_sub(2), Some(r + 2).filter(|&x| x < 48)].into_iter().flatten().map(|x| n[x]).max().unwrap();
            assert!(n[r] < 120 || near * 2 >= n[r], "step {}: row {} lit across {} cells, its neighbours {}", k, r, n[r], near);
        }
    }
}

#[test]
fn beams_follow_the_camera_through_first_person_and_showcase() {
    for motion in [Motion::FishEye, Motion::Showcase] {
        let mut a = Aquarium::new(Settings { show: Showtimes { anemone: 10, travel: 10, fish: 10, blend: 2 }, ..settings(motion) }, 9, 120, 40).unwrap();
        let (mut turned, mut moved) = (0, 0);
        let mut last: Option<(Eye, Vec<(usize, usize)>)> = None;
        for step in 0..3600 {
            a.advance(STEP_MS);
            if step % 40 != 0 { continue; }
            let w = a.world();
            let lit = beams(&w.view(120, 40), w.time(), w.seed, w.origin * SEG as i64);
            if let Some((eye, before)) = &last {
                let turn = turn_to(eye.yaw, w.eye.yaw).abs();
                if (turn > q!(0.01) || w.eye.at.sub(eye.at).len() > q!(0.3)) && !before.is_empty() {
                    if turn > q!(0.01) { turned += 1; } else { moved += 1; }
                    assert_ne!(&lit, before, "{:?} step {}: the camera moved, the beams did not", motion, step);
                }
            }
            last = Some((w.eye, lit));
        }
        eprintln!("{:?}: {} turns and {} moves seen", motion, turned, moved);
        assert!(turned >= 5 && turned + moved >= 20, "{:?}: {} turns, {} moves", motion, turned, moved);
    }
}

// 000-APP-0177 ---------------------------------------------------------------------------------------------------

#[test]
fn a_moray_turns_along_its_body_from_head_to_tail() {
    // A moray swimming straight on: its spine stays straight.
    let mut f = Fish::new(7, Design::Moray, q!(1.4), Role::Wander, V3::default(), 0, Rng::new(1));
    (f.target, f.cruise) = (V3::new(q!(500.0), 0, 0), ONE);
    for _ in 0..200 { f.step(); }
    assert_eq!(f.spine, Spine::default(), "straight on, straight");
    // Its aim swung to one side: the head turns first, the joints after it one by one as it swims, the tail last.
    f.target = f.pos.add(V3::new(0, 0, q!(40.0)));
    let (mut most, mut when) = ([0; JOINTS], [0usize; JOINTS]);
    let mut bent_most = 0;
    for step in 0..400 {
        f.step();
        for k in 0..JOINTS {
            if f.spine.yaw[k].abs() > most[k] { (most[k], when[k]) = (f.spine.yaw[k].abs(), step); }
            // each joint within its bounds of the one before it and of the head
            let before = if k == 0 { 0 } else { f.spine.yaw[k - 1] };
            assert!((f.spine.yaw[k] - before).abs() <= q!(0.04) + 1 && f.spine.yaw[k].abs() <= q!(0.2), "step {} joint {}: {:?}", step, k, f.spine.yaw);
        }
        bent_most = bent_most.max(f.bent(ONE, f.length).2.abs());
    }
    eprintln!("the joints' most: {:?} at steps {:?}", most.iter().map(|&m| m as f64 / 65536.0).collect::<Vec<_>>(), when);
    assert!(when.windows(2).all(|w| w[0] <= w[1]) && when[JOINTS - 1] > when[0] + 10, "the turn travels to the tail: {:?}", when);
    assert!(most[JOINTS - 1] > q!(0.05) && most[JOINTS - 1] >= most[0], "the tail lags the head: {:?}", most);
    // the body is bent meanwhile, its tail a fifth of its length and more off the line of its head
    assert!(bent_most > f.length / 5, "the tail off the line by {}", bent_most as f64 / 65536.0);
    // and straight again once the fish swims on along its new way
    (f.target, f.cruise) = (f.pos.add(f.heading().scale(q!(500.0))), ONE);
    for _ in 0..400 { f.step(); }
    assert!(f.spine.yaw.iter().chain(&f.spine.pitch).all(|o| o.abs() < q!(0.01)), "straight again: {:?}", f.spine);
    // The others keep no spine; the same steps give the same spine.
    let mut g = Fish::new(8, Design::Tang, ONE, Role::Wander, V3::default(), 0, Rng::new(1));
    g.target = V3::new(0, 0, q!(40.0));
    for _ in 0..200 { g.step(); }
    assert_eq!((g.spine, g.bent(ONE, ONE).0), (Spine::default(), 0));
    let twin = |n: usize| { let mut m = Fish::new(9, Design::Moray, q!(1.4), Role::Wander, V3::default(), 0, Rng::new(3)); m.target = V3::new(q!(3.0), q!(1.0), q!(9.0)); for _ in 0..n { m.step(); } m.spine };
    assert_eq!(twin(300), twin(300));
    // A moray's spine within its bounds through half an hour of a reef's life, whatever it swims after.
    let mut a = Aquarium::new(settings(Motion::Travel), 11, 120, 40).unwrap();
    let mut seen = 0;
    for _ in 0..36_000 / 4 {
        a.advance(4 * STEP_MS);
        for m in a.world().fish.iter().filter(|m| m.design == Design::Moray) {
            seen += 1;
            assert!(m.spine.yaw.iter().chain(&m.spine.pitch).all(|o| o.abs() <= q!(0.2)), "{:?}", m.spine);
        }
    }
    assert!(seen > 0, "no moray met");
}

// 000-APP-0175 ---------------------------------------------------------------------------------------------------

#[test]
fn the_water_and_the_sand_colours_are_each_on_or_off() {
    let rgb = |c: u32| [c >> 16 & 255, c >> 8 & 255, c & 255];
    let cam = V3::new(0, q!(-0.25), q!(20.0));
    for (yaw, pitch) in [(ONE / 4, 0), (q!(0.3), q!(-0.03))] {
        let view = |water, sand| View::turned(cam, yaw, pitch, 160, 48, FLOOR).tinted(Tint { water, sand, ..Tint::default() });
        let (plain, both, sea, floor, none) = (View::turned(cam, yaw, pitch, 160, 48, FLOOR), view(true, true), view(true, false), view(false, true), view(false, false));
        // the floor's first row: where the sand takes over from the water
        let horizon = (0..48).find(|&r| both.background(r) != sea.background(r)).expect("sand below the horizon");
        assert!((5..40).contains(&horizon), "the horizon on row {}", horizon);
        for r in 0..48 {
            let (b, s, f, n) = (both.background(r), sea.background(r), floor.background(r), none.background(r));
            // both on: as before the settings; both off: black
            assert_eq!((b, n), (plain.background(r), 0), "row {}", r);
            // sand off: the water's colour all the way down, shallow to deep
            if r > 0 { assert!((0..3).all(|k| rgb(s)[k] <= rgb(sea.background(r - 1))[k]), "row {}: {:06x} under {:06x}", r, s, sea.background(r - 1)); }
            if r < horizon {
                assert_eq!((s, f), (b, 0), "above the floor: the water's colour, or black");
            } else {
                // water off: the sand fogged into black, no brighter than into the water
                assert!(f != 0 && (0..3).all(|k| rgb(f)[k] <= rgb(b)[k]), "row {}: {:06x} against {:06x}", r, f, b);
            }
        }
        let near = rgb(floor.background(47));
        assert!(near[0] > near[2], "the near sand is sand-coloured: {:?}", near);
        // what is far fades into the row's colour, black where it is off
        assert_eq!((floor.fade(0xFFFFFF, FOG_FAR, 2), floor.fade(0xFFFFFF, FOG_NEAR, 2), sea.fade(0xFFFFFF, FOG_FAR, 47)), (0, 0xFFFFFF, sea.background(47)));
        // the light shows on black water, in both palettes (000-APP-0181)
        for palette in Palette::ALL {
            let none = none.clone().tinted(Tint { water: false, sand: false, palette });
            let mut g = Grid::new(160, 48).unwrap();
            g.clear(&none);
            shafts(&mut g, &none, 0, 0xBEA, 400 * ONE as i64, 100);
            let lit = g.cells.iter().filter(|c| c.bg != 0).count();
            assert!(lit > 200, "{} cells lit on black water in {}", lit, palette.name());
        }
    }
    // The scene: the colours change at the next frame, the reef, its fish and the camera kept.
    let mut a = Aquarium::new(settings(Motion::Travel), 9, 160, 48).unwrap();
    for _ in 0..200 { a.advance(STEP_MS); }
    let before = (a.digest(), a.world().steps, a.world().eye);
    let coloured: Vec<u32> = a.render().cells.iter().map(|c| c.bg).collect();
    assert!(a.configure(Settings { water: false, sand: false, ..settings(Motion::Travel) }));
    assert_eq!((a.digest(), a.world().steps, a.world().eye), before);
    let g = a.render();
    let water: Vec<usize> = (0..g.cells.len()).filter(|&i| g.owner[i] == WATER).collect();
    let black = water.iter().filter(|&&i| g.cells[i].bg == 0).count();
    let sum = |bg: &dyn Fn(usize) -> u32| water.iter().map(|&i| rgb(bg(i)).iter().sum::<u32>() as u64).sum::<u64>();
    let (dark, light) = (sum(&|i| g.cells[i].bg), sum(&|i| coloured[i]));
    // what is not black is the light alone
    assert!(black * 3 > water.len() && dark * 3 < light, "{} of {} cells of open water black, {} of {} brightness", black, water.len(), dark, light);
    assert!(water.iter().all(|&i| (0..3).all(|k| rgb(g.cells[i].bg)[k] <= rgb(coloured[i])[k])), "the light alone, where the water was");
    assert_eq!(Settings::default().water && Settings::default().sand, true, "both on by default");
}

// 000-APP-0176 ---------------------------------------------------------------------------------------------------

// The light alone on a grey screen: how much it raises each cell's water (levels of 255), and what it draws there.
fn light(view: &View, t: F, seed: u64, base: i64) -> (Vec<i32>, Vec<u8>) {
    let mut g = Grid::new(view.cols, view.rows).unwrap();
    for c in g.cells.iter_mut() { *c = Cell { ch: b' ', fg: 0x969696, bg: 0x969696 }; }
    shafts(&mut g, view, t, seed, base, 100);
    (g.cells.iter().map(|c| (c.bg >> 16 & 255) as i32 - 150).collect(), g.cells.iter().map(|c| c.ch).collect())
}

// The most any cell's light changes from one picture to the next, and how many cells go from dark to lit or back at once.
fn jumps(a: &[i32], b: &[i32]) -> (i32, usize) {
    (a.iter().zip(b).map(|(x, y)| (x - y).abs()).max().unwrap(), a.iter().zip(b).filter(|&(&x, &y)| x.min(y) < 2 && x.max(y) >= 10).count())
}

#[test]
fn the_light_changes_by_degrees_as_the_camera_travels_and_the_window_moves() {
    // A camera gliding along z at a step's pace, the light held still: before 000-APP-0176 a beam at the fog's far end
    // came in at two fifths of its strength at once, and a beam's end rows lit whole as its end crossed a row's middle,
    // a step changing a cell by a third of the brightest light.
    let (seed, base) = (0xBEA, 400 * ONE as i64);
    let mut last: Option<Vec<i32>> = None;
    let (mut worst, mut top, mut lit) = (0, 0, 0);
    for k in 0..600 {
        let (l, _) = light(&View::new(V3::new(0, q!(-0.25), q!(20.0) + k * q!(0.02)), 160, 48, FLOOR), 0, seed, base);
        if let Some(p) = &last {
            let (most, pops) = jumps(p, &l);
            assert!(pops == 0, "step {}: {} cells lit or put out at once", k, pops);
            worst = worst.max(most);
        }
        (top, lit) = (top.max(*l.iter().max().unwrap()), lit.max(l.iter().filter(|&&x| x >= 10).count()));
        last = Some(l);
    }
    eprintln!("gliding: {} levels a step at most, the brightest {}", worst, top);
    assert!(worst * 10 <= top && lit > 100, "a step changes the light by {} levels at most, the brightest {}, {} cells lit", worst, top, lit);
    // The real travel, its light moving too, across the window's moves: what a cell's light does in a step is the
    // camera's parallax and the light's own drift, never a jump.
    let mut a = Aquarium::new(settings(Motion::Travel), 9, 160, 48).unwrap();
    let (mut last, mut worst, mut top, mut origins): (Option<Vec<i32>>, i32, i32, _) = (None, 0, 0, std::collections::HashSet::new());
    for _ in 0..2400 {
        a.advance(STEP_MS);
        let w = a.world();
        origins.insert(w.origin);
        let (l, _) = light(&w.view(160, 48), w.time(), w.seed, w.origin * SEG as i64);
        if let Some(p) = &last {
            let (most, pops) = jumps(p, &l);
            assert!(pops == 0, "{} cells lit or put out at once", pops);
            worst = worst.max(most);
        }
        top = top.max(*l.iter().max().unwrap());
        last = Some(l);
    }
    eprintln!("travel: {} levels a step at most, the brightest {}", worst, top);
    assert!(worst * 6 <= top && origins.len() >= 5, "travel: {} levels at most, the brightest {}, {} windows", worst, top, origins.len());
}

#[test]
fn the_light_moves_by_itself_slowly_and_out_of_step_whatever_the_window() {
    let (seed, base) = (0xBEA, 400 * ONE as i64);
    let found: Vec<(F, i64)> = (-6..6).flat_map(|i| (90..110).map(move |j| (i, j))).filter(|&(i, j)| beam_at(seed, i, j, 0, base, FLOOR).is_some()).collect();
    assert!(found.len() > 100, "{} beams", found.len());
    let mut peaks = std::collections::BTreeSet::new();
    for &(i, j) in found.iter().take(12) {
        let at = |t: F| beam_at(seed, i, j, t, base, FLOOR).unwrap();
        let (mut lean, mut wide, mut power) = ((F::MAX, F::MIN, F::MAX, F::MIN), (F::MAX, F::MIN), (F::MAX, F::MIN));
        let mut brightest = (F::MIN, 0);
        let mut last = at(0);
        // two minutes in steps of 50 ms
        for k in 1..2400 {
            let b = at(k * q!(0.05));
            let tilt = b.top.sub(b.foot);
            (lean.0, lean.1, lean.2, lean.3) = (lean.0.min(tilt.x), lean.1.max(tilt.x), lean.2.min(tilt.z), lean.3.max(tilt.z));
            (wide.0, wide.1, power.0, power.1) = (wide.0.min(b.wide), wide.1.max(b.wide), power.0.min(b.power), power.1.max(b.power));
            if b.power > brightest.0 { brightest = (b.power, k); }
            // no strobing: a step moves the top a few hundredths of a unit at most (a third of a column ten units off),
            // the foot less, the width and strength by about a hundredth
            assert!(b.top.sub(last.top).len() < q!(0.04) && b.foot.sub(last.foot).len() < q!(0.012), "({}, {}) step {}: the beam jumps", i, j, k);
            assert!((b.wide - last.wide).abs() < q!(0.012) && (b.power - last.power).abs() < q!(0.012), "({}, {}) step {}: it flickers", i, j, k);
            last = b;
        }
        // its source drifts on the surface's waves, so it leans this way and that, widens and brightens, gently
        assert!(lean.1 - lean.0 > q!(0.8) && lean.3 - lean.2 > q!(0.4), "({}, {}): it leans {:?}", i, j, lean);
        assert!(wide.1 - wide.0 > q!(0.1) && wide.0 > q!(0.3) && wide.1 < q!(0.6), "({}, {}): width {:?}", i, j, wide);
        assert!(power.1 - power.0 > q!(0.15) && power.0 > q!(0.55) && power.1 < q!(1.0), "({}, {}): strength {:?}", i, j, power);
        peaks.insert(brightest.1 / 20);
        // its place in the world, its lean and its phase are the same whatever the window's origin is
        for moved in [-3 * SEG as i64, 17 * SEG as i64] {
            let (b, c) = (at(q!(31.4)), beam_at(seed, i, j, q!(31.4), base + moved, FLOOR).unwrap());
            assert_eq!((b.foot.x, b.foot.z as i64 + base, b.top.sub(b.foot), b.wide, b.power), (c.foot.x, c.foot.z as i64 + base + moved, c.top.sub(c.foot), c.wide, c.power));
        }
    }
    // out of step: the beams are brightest at different times
    assert!(peaks.len() >= 8, "the brightest seconds of twelve beams: {:?}", peaks);
    // A camera that stands still sees the light move: by a few levels a step, by a lot over half a minute.
    let view = View::new(V3::new(0, q!(-0.25), q!(20.0)), 160, 48, FLOOR);
    let start = light(&view, 0, seed, base).0;
    let (mut last, mut worst, mut changed) = (start.clone(), 0, 0);
    for k in 1..600 {
        let l = light(&view, k * q!(0.05), seed, base).0;
        let (most, pops) = jumps(&last, &l);
        assert!(pops == 0, "step {}: {} cells lit or put out at once", k, pops);
        worst = worst.max(most);
        changed = changed.max(l.iter().zip(&start).filter(|&(&x, &y)| (x - y).abs() >= 10).count());
        last = l;
    }
    assert!(worst <= 6 && changed > 100, "a still camera: {} levels a step at most, {} cells changed by ten levels or more", worst, changed);
}

#[test]
fn the_light_and_its_dust_move_with_the_picture_not_the_screen_and_are_brighter() {
    // The same view drawn five rows lower (its centre moved): every cell the light draws, its dust too, moves the five
    // rows with it. Before 000-APP-0176 the dust stood on fixed rows of the screen, the beams sliding through it.
    let (seed, base) = (0xBEA, 400 * ONE as i64);
    for (cam, yaw, pitch) in [(V3::new(0, q!(-0.25), q!(20.0)), ONE / 4, 0), (V3::new(q!(2.0), q!(-0.6), q!(31.0)), q!(0.27), q!(0.02))] {
        let view = View::turned(cam, yaw, pitch, 160, 48, FLOOR);
        let mut lower = view.clone();
        lower.cy += 5 << 16;
        let ((la, da), (lb, db)) = (light(&view, q!(7.0), seed, base), light(&lower, q!(7.0), seed, base));
        let dust = da.iter().filter(|&&c| c != b' ').count();
        assert!(dust >= 5, "{} motes", dust);
        for r in 1..42 {
            for c in 0..160 {
                let (a, b) = (r * 160 + c, (r + 5) * 160 + c);
                assert_eq!((la[a], da[a]), (lb[b], db[b]), "cell ({}, {}) of {:?}", c, r, cam);
            }
        }
    }
    // Brighter than before: the brightest of the beams lifts the water by more than a third.
    let (l, _) = light(&View::new(V3::new(0, q!(-0.25), q!(20.0)), 160, 48, FLOOR), 0, seed, base);
    assert!(*l.iter().max().unwrap() * 3 > 150, "at most {} levels", l.iter().max().unwrap());
}

// 000-APP-0174 ---------------------------------------------------------------------------------------------------

// A steering model for the tests: every fish it is asked about swims one way, and it counts the calls.
struct Towards { way: V3, calls: u64, asked: Vec<u64> }
impl Steer for Towards {
    fn decide(&mut self, world: &World, i: usize) -> Option<V3> {
        self.calls += 1;
        self.asked.push(world.fish[i].id);
        Some(self.way)
    }
}

// A model that shares its count with the test once it is in the scene.
struct Shared(Rc<RefCell<u64>>);
impl Steer for Shared {
    fn decide(&mut self, _: &World, _: usize) -> Option<V3> { *self.0.borrow_mut() += 1; None }
}

fn ids(a: &Aquarium) -> Vec<u64> { let mut v: Vec<u64> = a.world().fish.iter().map(|f| f.id).collect(); v.sort_unstable(); v }

#[test]
fn off_by_default_no_decision_is_asked_and_the_rules_steer_alone() {
    let d = Settings::default();
    assert_eq!((d.intelligence, d.brain), (false, Backend::Cpu));
    let calls = Rc::new(RefCell::new(0));
    let mut a = Aquarium::new(settings(Motion::Travel), 11, 120, 40).unwrap();
    let mut rules = Aquarium::new(settings(Motion::Travel), 11, 120, 40).unwrap();
    assert_eq!(a.workspace(), rules.workspace(), "off, no model is held");
    a.load(Box::new(Shared(calls.clone())));
    assert_eq!(a.mind(), None);
    for _ in 0..2_000 { a.advance(STEP_MS); rules.advance(STEP_MS); }
    assert_eq!((*calls.borrow(), a.brain.made, a.brain.steps, a.brain.waiting()), (0, 0, 0, 0), "off: no model called, no line kept");
    assert_eq!(a.digest(), rules.digest(), "off, a model in changes nothing");
    assert!(a.world().fish.iter().all(|f| f.steer.is_none()));
    // On, it is asked: each fish at most RATE times a second.
    assert!(a.configure(Settings { intelligence: true, ..settings(Motion::Travel) }));
    assert_eq!(a.mind(), Some(Ok(Backend::Cpu)));
    for _ in 0..100 { a.advance(STEP_MS); }
    let fish = a.world().fish.len() as u64;
    assert!(*calls.borrow() > 0 && *calls.borrow() <= 100 * fish * RATE as u64 / STEPS_A_SECOND + fish, "{} calls for {} fish", calls.borrow(), fish);
    assert_eq!(*calls.borrow(), a.brain.made);
    // Off again: no more calls, the line forgotten.
    assert!(a.configure(settings(Motion::Travel)));
    let before = *calls.borrow();
    for _ in 0..200 { a.advance(STEP_MS); }
    assert_eq!((*calls.borrow(), a.brain.waiting()), (before, 0));
}

#[test]
fn on_is_refused_by_name_on_an_absent_backend_or_without_the_models_memory() {
    let on = Settings { intelligence: true, ..settings(Motion::Aquarium) };
    let bare = Aquarium::new(settings(Motion::Aquarium), 3, 120, 40).unwrap().workspace();
    // On, steering-v1 is in, within the scene's memory.
    let mut a = Aquarium::new(on, 3, 120, 40).unwrap();
    assert_eq!(a.mind(), Some(Ok(Backend::Cpu)));
    assert_eq!(a.workspace(), bare + steering::WEIGHTS * 4, "the model's weights counted");
    assert_eq!(a.mind_news(), Some(Some(Ok(Backend::Cpu))), "told at the start");
    assert_eq!(a.mind_news(), None, "and once");
    // A budget without room for it: refused by name, the rules steering, nothing faked.
    let mut tight = Aquarium::within(on, 3, 120, 40, bare + 1024).unwrap();
    let mut rules = Aquarium::new(settings(Motion::Aquarium), 3, 120, 40).unwrap();
    assert_eq!(tight.mind(), Some(Err(Refusal::Memory)));
    for _ in 0..1_000 { tight.advance(STEP_MS); rules.advance(STEP_MS); }
    assert_eq!((tight.digest(), tight.brain.steps), (rules.digest(), 0));
    // The NPU is named and refused, never replaced by the CPU in silence.
    let calls = Rc::new(RefCell::new(0));
    a.load(Box::new(Shared(calls.clone())));
    assert!(a.configure(Settings { brain: Backend::Npu, ..on }));
    assert_eq!(a.mind(), Some(Err(Refusal::Backend(Backend::Npu))));
    assert_eq!(a.mind_news(), Some(Some(Err(Refusal::Backend(Backend::Npu)))));
    for _ in 0..200 { a.advance(STEP_MS); }
    assert_eq!(*calls.borrow(), 0);
    assert!(a.world().fish.iter().all(|f| f.steer.is_none()), "the rules steer again");
    assert!(a.configure(on));
    assert_eq!(a.mind_news(), Some(Some(Ok(Backend::Cpu))));
    a.advance(STEP_MS * 5);
    assert!(*calls.borrow() > 0);
    assert!(a.configure(settings(Motion::Aquarium)));
    assert_eq!(a.mind_news(), Some(None), "off told too");
    assert_eq!((Backend::Cpu.name(), Backend::Npu.name(), Backend::Cpu.available(), Backend::Npu.available()), ("cpu", "npu", true, false));
}

#[test]
fn decisions_are_bounded_a_step_and_put_off_within_the_pool() {
    let mut w = World::new(0x174, Motion::Travel, 5, 5).unwrap();
    let mut model = Towards { way: V3::new(0, 0, ONE), calls: 0, asked: Vec::new() };
    // A clock with time to spare at the highest rate: PER_STEP decisions a step at most, the rest put off to the next,
    // and the line drains.
    let (mut brain, mut most, mut left) = (Brain::default(), 0, 0);
    brain.bound(RATES.1, BUDGET_US);
    for _ in 0..1_200 {
        brain.due(&w);
        let due = brain.waiting();
        let done = brain.think(&mut w, &mut model, &mut || 0);
        assert_eq!((done, brain.waiting()), (due.min(PER_STEP), due.saturating_sub(PER_STEP)));
        assert!(brain.waiting() <= MAX_FISH && brain.waiting() <= w.fish.len());
        (most, left) = (most.max(due), left.max(brain.waiting()));
        w.step();
    }
    eprintln!("{} fish: {} due in a step at most, {} left; {} made, {} put off", w.fish.len(), most, left, brain.made, brain.put_off);
    assert!(brain.made > 0 && brain.made == model.calls, "{} made", brain.made);
    assert!(most > PER_STEP && left < PER_STEP && brain.put_off > 0 && brain.put_off * 4 < brain.made, "{} left at most, {} put off", left, brain.put_off);
    // A decision just made holds: the fish swims the model's way.
    brain.due(&w);
    let first = brain.line()[0];
    brain.think(&mut w, &mut model, &mut || 0);
    assert_eq!(w.fish.iter().find(|f| f.id == first).unwrap().steer, Some(model.way));
    // A slow clock: 700 µs a reading, so the budget takes two a step; the rest are put off, each fish once in the line,
    // and the line never longer than the pool or the reef's fish.
    let (mut slow, mut tick) = (Brain::default(), 0u64);
    let mut asked = Vec::new();
    for _ in 0..1_200 {
        slow.due(&w);
        let before = model.asked.len();
        let done = slow.think(&mut w, &mut model, &mut || { tick += 700; tick });
        assert!(done <= 2, "{} decisions within {} µs", done, BUDGET_US);
        let mut line = slow.line().to_vec();
        line.sort_unstable();
        line.dedup();
        assert_eq!(line.len(), slow.waiting(), "a fish in the line once");
        assert!(slow.waiting() <= w.fish.len() && slow.waiting() <= MAX_FISH);
        asked.extend_from_slice(&model.asked[before..]);
        w.step();
    }
    let budget = BUDGET_US as u64;
    assert!(slow.put_off > 0 && slow.worst_us >= budget && slow.worst_us < budget + 3 * 700, "{} put off, {} µs at most", slow.put_off, slow.worst_us);
    let fish: Vec<u64> = w.fish.iter().map(|f| f.id).collect();
    assert!(fish.iter().filter(|id| asked.contains(id)).count() * 4 >= fish.len() * 3, "the line moves: most fish decided");
}

#[test]
fn the_rate_and_the_time_are_the_users_within_their_bounds() {
    // Each fish decided `rate` times a second, no more, spread over the second; the ceiling a step apart from it.
    assert_eq!((RATE, BUDGET_US, RATES, BUDGETS_US, PER_STEP, STEPS_A_SECOND), (4, 2_000, (1, 10), (250, 5_000), 16, 20));
    for rate in RATES.0..=RATES.1 {
        let mut w = World::new(0x175, Motion::Aquarium, 5, 5).unwrap();
        let mut model = Towards { way: V3::new(0, 0, ONE), calls: 0, asked: Vec::new() };
        let mut brain = Brain::default();
        brain.bound(rate, BUDGETS_US.1);
        let first: Vec<u64> = w.fish.iter().map(|f| f.id).collect();
        let (mut most, mut done_most) = (0, 0);
        for _ in 0..STEPS_A_SECOND * 30 {
            brain.due(&w);
            most = most.max(brain.waiting());
            done_most = done_most.max(brain.think(&mut w, &mut model, &mut || 0));
            assert!(brain.waiting() <= MAX_FISH);
            w.step();
        }
        let stayed: Vec<u64> = first.into_iter().filter(|id| w.fish.iter().any(|f| f.id == *id)).collect();
        assert!(stayed.len() > 10, "{} fish stayed", stayed.len());
        for id in &stayed {
            let n = model.asked.iter().filter(|a| *a == id).count() as u64;
            assert!(n <= rate as u64 * 30 + 1, "rate {}: fish {} decided {} times in 30 s", rate, id, n);
            if brain.put_off == 0 { assert!(n + 1 >= rate as u64 * 30, "rate {}: fish {} decided {} times in 30 s", rate, id, n); }
        }
        assert!(done_most <= PER_STEP);
        eprintln!("rate {}: {} fish, {} due a step at most, {} made, {} put off", rate, w.fish.len(), most, brain.made, brain.put_off);
    }
    // Asked beyond the bounds, the brain holds them; the scene's settings pass them on and wm is told again.
    let mut b = Brain::default();
    b.bound(0, 10);
    assert_eq!((b.rate(), b.budget_us()), (RATES.0, BUDGETS_US.0));
    b.bound(200, 60_000);
    assert_eq!((b.rate(), b.budget_us()), (RATES.1, BUDGETS_US.1));
    let on = Settings { intelligence: true, ..settings(Motion::Aquarium) };
    let mut a = Aquarium::new(on, 3, 120, 40).unwrap();
    assert_eq!((a.brain.rate(), a.brain.budget_us()), (RATE, BUDGET_US));
    assert_eq!(a.mind_news(), Some(Some(Ok(Backend::Cpu))));
    let fish = a.world().fish.len() as u64;
    assert!(a.configure(Settings { brain_rate: 1, brain_budget: 500, ..on }));
    assert_eq!((a.brain.rate(), a.brain.budget_us()), (1, 500));
    assert_eq!(a.mind_news(), Some(Some(Ok(Backend::Cpu))), "told again with the new rate and time");
    assert_eq!(a.mind_news(), None);
    let before = a.brain.made;
    for _ in 0..STEPS_A_SECOND * 10 { a.advance(STEP_MS); }
    assert!(a.brain.made - before <= fish * 10 + fish, "{} decisions in 10 s for {} fish at one a second", a.brain.made - before, fish);
    // Off, another rate is nothing to tell.
    assert!(a.configure(Settings { brain_rate: 1, brain_budget: 500, ..settings(Motion::Aquarium) }));
    assert_eq!(a.mind_news(), Some(None));
    assert!(a.configure(Settings { brain_rate: 9, ..settings(Motion::Aquarium) }));
    assert_eq!(a.mind_news(), None);
}

#[test]
fn switching_the_intelligence_keeps_the_fish_and_the_camera() {
    for motion in [Motion::Travel, Motion::FishEye] {
        let mut a = Aquarium::new(settings(motion), 21, 120, 40).unwrap();
        let mut worst = 0;
        for step in 0..1_200 {
            if step % 300 == 150 {
                let on = !a.settings.intelligence;
                let (fish, eye, seed) = (ids(&a), a.world().eye, a.seed);
                assert!(a.configure(Settings { intelligence: on, ..settings(motion) }));
                assert_eq!((ids(&a), a.world().eye, a.seed), (fish, eye, seed), "{:?}: the switch keeps the fish and the camera", motion);
                assert_eq!(a.mind(), if on { Some(Ok(Backend::Cpu)) } else { None });
            }
            let before = (a.world().eye, absolute(a.world(), a.world().eye.at).1);
            a.advance(STEP_MS);
            worst = worst.max(moved(a.world(), before, a.world().eye).0);
            assert!(a.check().is_ok());
        }
        assert!(worst < q!(0.5) as i64, "{:?}: the camera moved {} in one step", motion, worst);
        assert!(a.brain.made > 0);
    }
}

// steering-v1 in float64, from the same float32 arrays: the reference's own sums.
fn float_run(x: &[f64; 16]) -> [f64; 3] {
    let arrays: Vec<Vec<f64>> = steering::ARRAYS.iter().map(|b| b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64).collect()).collect();
    let dense = |input: &[f64], w: &[f64], b: &[f64], relu: bool| -> Vec<f64> {
        (0..b.len()).map(|j| { let v = b[j] + input.iter().enumerate().map(|(i, x)| x * w[i * b.len() + j]).sum::<f64>(); if relu { v.max(0.0) } else { v } }).collect()
    };
    let h0 = dense(x, &arrays[0], &arrays[1], true);
    let h1 = dense(&h0, &arrays[2], &arrays[3], true);
    let y = dense(&h1, &arrays[4], &arrays[5], false);
    [y[0], y[1], y[2]]
}

#[test]
fn steering_v1_in_fixed_point_keeps_to_the_float_network() {
    // The weights: each float32 the nearest Q16.16.
    for bytes in steering::ARRAYS {
        for c in bytes.chunks_exact(4) {
            let w = f32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64;
            let fixed = steering::fixed(u32::from_le_bytes([c[0], c[1], c[2], c[3]])).unwrap();
            assert!((fixed as f64 - w * 65536.0).abs() <= 0.5 + 1e-9, "{} as {}", w, fixed);
        }
    }
    assert_eq!((steering::fixed(0x7F80_0000), steering::fixed(0x7FC0_0000), steering::fixed(0x4780_0000)), (None, None, None), "infinity, NaN, 65536");
    assert_eq!((steering::fixed(0x3F80_0000), steering::fixed(0xBF00_0000), steering::fixed(0)), (Some(ONE), Some(-ONE / 2), Some(0)));
    // The outputs within 1e-3 of float64's, declared before the run, on the training's ranges and on the reef's own.
    let mlp = steering::Mlp::v1().unwrap();
    let mut rng = Rng::new(0x5EED);
    let mut inputs: Vec<[F; 16]> = (0..4_000).map(|_| {
        let mut x = [0; 16];
        for (k, v) in x.iter_mut().enumerate() { *v = if k == 12 || k == 13 { rng.unit() } else { rng.range(-ONE, ONE) }; }
        x
    }).collect();
    let mut a = Aquarium::new(Settings { intelligence: true, density: 5, ..settings(Motion::Travel) }, 9, 120, 40).unwrap();
    for _ in 0..200 {
        for _ in 0..20 { a.advance(STEP_MS); }
        inputs.extend((0..a.world().fish.len()).map(|i| steering::features(a.world(), i)));
    }
    let mut worst: f64 = 0.0;
    for x in &inputs {
        let float = float_run(&x.map(|v| v as f64 / 65536.0));
        let fixed = mlp.run(x);
        for k in 0..3 { worst = worst.max((fixed[k] as f64 / 65536.0 - float[k]).abs()); }
    }
    eprintln!("steering-v1 in Q16.16: {} inputs, {:.2e} at most from float64", inputs.len(), worst);
    assert!(worst < 1e-3, "{}", worst);
}

#[test]
fn the_model_steers_the_fish_to_their_aims_and_keeps_them_in_the_water() {
    let on = Settings { intelligence: true, density: 4, ..settings(Motion::Travel) };
    // The same seed and steps, the clock still: the same scene; apart from the rules' own.
    let run = |s: Settings| { let mut a = Aquarium::new(s, 0x5A, 160, 48).unwrap(); for _ in 0..1_200 { a.advance(STEP_MS); } a.digest() };
    assert_eq!(run(on), run(on));
    assert_ne!(run(on), run(settings(Motion::Travel)));
    // Five minutes with steering-v1 in every camera motion: the scene sane, fish still eat and none leaves the water.
    for motion in [Motion::Aquarium, Motion::Travel, Motion::FishEye, Motion::Showcase] {
        let mut a = Aquarium::new(Settings { motion, ..on }, 0x5A, 160, 48).unwrap();
        let (mut steered, mut low, mut high) = (0, ONE, -ONE);
        for _ in 0..6_000 {
            a.advance(STEP_MS);
            assert!(a.check().is_ok());
            for f in &a.world().fish { (low, high) = (low.min(f.pos.y), high.max(f.pos.y)); steered += f.steer.is_some() as u64; }
        }
        let w = a.world();
        eprintln!("{:?}: {} decisions, {} put off, {} eaten, y from {:.2} to {:.2}", motion, a.brain.made, a.brain.put_off, w.eaten, low as f64 / 65536.0, high as f64 / 65536.0);
        assert!(a.brain.made > 1_000 && steered > 0 && w.eaten > 0, "{:?}: {} decisions, {} eaten", motion, a.brain.made, w.eaten);
        assert!(low > FLOOR && high < q!(1.2), "{:?}: y from {} to {}", motion, low, high);
    }
    // At the water's top, level with its aim, a fish is sent down; over the sand, up.
    let mut a = Aquarium::new(Settings { motion: Motion::Aquarium, ..on }, 0x5A, 160, 48).unwrap();
    let mlp = steering::Mlp::v1().unwrap();
    let w = a.world().clone();
    for (y, down) in [(q!(0.85), true), (FLOOR + q!(0.25), false)] {
        let mut w = w.clone();
        let f = &mut w.fish[0];
        (f.pos.y, f.target) = (y, f.pos.with_y(y).add(V3::new(q!(2.0), 0, 0)));
        let way = mlp.run(&steering::features(&w, 0));
        assert!(if down { way[1] < 0 } else { way[1] > 0 }, "at {}: {:?}", y, way);
    }
    a.advance(STEP_MS);
}

// 000-APP-0181 ---------------------------------------------------------------------------------------------------

// MOB's measure of the upper water's light (docs/boards/orangepi4pro-a733-bringup.md, "Aquarium palette references —
// 2026-12-12"): Showcase, seed 2026, density 3, speed 5, brightness 90; frames at steps 0, 10, …, 590; on each, the
// background colours of row rows / 5 sorted by 21R + 72G + 7B, the one at 95 % of the columns; their mean, rounded.
fn upper_water(palette: Palette, cols: usize, rows: usize) -> u32 {
    let s = Settings { motion: Motion::Showcase, seed: Some(2026), density: 3, speed: 5, brightness: 90, palette, ..Settings::default() };
    let mut a = Aquarium::new(s, 2026, cols, rows).unwrap();
    let mut sum = [0u64; 3];
    for frame in 0..60 {
        if frame > 0 { for _ in 0..10 { a.advance(STEP_MS); } }
        let g = a.render();
        let mut row: Vec<u32> = (0..cols).map(|c| g.cells[rows / 5 * cols + c].bg).collect();
        row.sort_by_key(|&c| 21 * (c >> 16 & 255) + 72 * (c >> 8 & 255) + 7 * (c & 255));
        let c = row[95 * cols / 100];
        for (k, shift) in [16, 8, 0].into_iter().enumerate() { sum[k] += (c >> shift & 255) as u64; }
    }
    sum.iter().fold(0, |rgb, &v| rgb << 8 | ((v * 2 + 60) / 120) as u32)
}

#[test]
fn the_bright_and_soft_palettes_give_mobs_references() {
    // bright, the default: the MacBook Pro's 71de696925e6; soft: the Orange Pi's efc9e9103398 (000-APP-0176's light)
    assert_eq!(Settings::default().palette, Palette::Bright);
    for (palette, small, large) in [(Palette::Bright, 0x0C263F, 0x0C253E), (Palette::Soft, 0x173B5B, 0x153857)] {
        assert_eq!((upper_water(palette, 180, 56), upper_water(palette, 430, 90)), (small, large), "{}", palette.name());
    }
    assert_eq!((Palette::parse("bright"), Palette::parse("soft"), Palette::parse("macbook")), (Some(Palette::Bright), Some(Palette::Soft), None));
}

#[test]
fn a_palette_switched_in_a_paused_scene_changes_its_colours_alone() {
    let showcase = Settings { motion: Motion::Showcase, seed: Some(2026), ..settings(Motion::Showcase) };
    let mut a = Aquarium::new(showcase, 2026, 180, 56).unwrap();
    for _ in 0..300 { a.advance(STEP_MS); }
    assert!(a.configure(Settings { paused: true, ..showcase }));
    let state = |a: &Aquarium| (a.digest(), a.world().steps, a.world().eye, a.seed);
    let before = state(&a);
    let bright: Vec<_> = a.render().cells.clone();
    for (i, palette) in [Palette::Soft, Palette::Bright, Palette::Soft, Palette::Bright].into_iter().enumerate() {
        assert!(a.configure(Settings { paused: true, palette, ..showcase }));
        assert_eq!(a.advance(500), 0, "paused");
        let g = a.render().cells.clone();
        assert_eq!(state(&a), before, "the scene kept at switch {}", i);
        // the same glyphs wherever the light is; only colours differ, and none where no beam reaches
        assert!(g.iter().zip(&bright).all(|(x, y)| x.ch == y.ch), "the glyphs kept");
        let changed = g.iter().zip(&bright).filter(|(x, y)| x.bg != y.bg || x.fg != y.fg).count();
        if palette == Palette::Bright { assert_eq!(changed, 0, "back to bright: the same frame"); }
        else {
            assert!(changed > 50 && changed < g.len() / 2, "{} cells of {} changed by the soft light", changed, g.len());
            // soft is brighter wherever it differs
            let light = |c: u32| (c >> 16 & 255) + (c >> 8 & 255) + (c & 255);
            assert!(g.iter().zip(&bright).all(|(x, y)| light(x.bg) >= light(y.bg)), "soft never darker");
        }
    }
}

// 000-APP-0179 ---------------------------------------------------------------------------------------------------

// The first beam of the lattice from (0, 100) on, at `t`.
fn a_beam(t: F) -> Beam { (100..200).find_map(|j| beam_at(0xBEA, 0, j, t, 400 * ONE as i64, FLOOR)).unwrap() }

// One beam's pool alone on a grey grid, after `set` lays what is there: how much it raises each cell's water (levels
// of 255), and whether each cell's glyph colour changed.
fn pool_alone(view: &View, b: &Beam, set: &dyn Fn(&mut Grid)) -> (Vec<i32>, Vec<bool>) {
    let mut g = Grid::new(view.cols, view.rows).unwrap();
    for c in g.cells.iter_mut() { *c = Cell { ch: b'.', fg: 0x969696, bg: 0x969696 }; }
    set(&mut g);
    let before = g.cells.clone();
    pool(&mut g, view, b.foot, b.wide, b.power);
    (g.cells.iter().zip(&before).map(|(c, o)| (c.bg >> 16 & 255) as i32 - (o.bg >> 16 & 255) as i32).collect(),
     g.cells.iter().zip(&before).map(|(c, o)| c.fg != o.fg).collect())
}

// A camera `up` units over the floor and `back` units behind the beam's foot, looking along +z and down by `pitch`.
fn over(b: &Beam, up: F, back: F, pitch: F) -> View { View::turned(b.foot.add(V3::new(0, up, -back)), ONE / 4, pitch, 160, 48, FLOOR) }

#[test]
fn a_pool_of_light_lies_about_its_beams_foot_brightest_there() {
    let b = a_beam(0);
    let view = over(&b, q!(3.0), q!(5.0), q!(-0.08));
    let at = view.project(b.foot).unwrap();
    let (fc, fr) = ((at.x >> 16) as usize, (at.y >> 16) as usize);
    let (lit, _) = pool_alone(&view, &b, &|_| {});
    let top = *lit.iter().max().unwrap();
    // the middle of the brightest cells, a few abreast on its flat top (000-APP-0189)
    let brightest: Vec<usize> = (0..lit.len()).filter(|&i| lit[i] == top).collect();
    let middle = |f: fn(usize) -> usize| (brightest.iter().map(|&i| f(i)).min().unwrap() + brightest.iter().map(|&i| f(i)).max().unwrap()) / 2;
    let (pc, pr) = (middle(|i| i % 160), middle(|i| i / 160));
    assert!(pc.abs_diff(fc) <= 1 && pr.abs_diff(fr) <= 1, "brightest about ({}, {}), the foot at ({}, {})", pc, pr, fc, fr);
    assert!(top >= 40, "the brightest cell is {} levels brighter", top);
    // falling off from the foot every way, gradually: by a few levels a cell, not at once
    let row = |r: usize| (0..160).map(|c| lit[r * 160 + c]).collect::<Vec<_>>();
    let col = |c: usize| (0..48).map(|r| lit[r * 160 + c]).collect::<Vec<_>>();
    for (line, from) in [(row(pr), pc), (col(pc), pr)] {
        for side in [-1i64, 1] {
            let mut k = from as i64;
            while (0..line.len() as i64).contains(&(k + side)) {
                let (here, next) = (line[k as usize], line[(k + side) as usize]);
                assert!(next <= here + 1 && here - next <= top / 3, "from {} towards {}: {} then {} ({:?})", from, side, here, next, line);
                k += side;
            }
            assert!(line[k as usize] < top / 8, "it fades out: {:?}", line);
        }
    }
    // a disc on the floor, so wider than tall seen from above at a slant, and a soft one
    let lit_rows = (0..48).filter(|&r| lit[r * 160 + pc] >= 10).count();
    let lit_cols = (0..160).filter(|&c| lit[pr * 160 + c] >= 10).count();
    assert!(lit_cols > lit_rows && lit_rows >= 3, "{} columns by {} rows", lit_cols, lit_rows);
    assert!(lit.iter().filter(|&&x| x > 0 && x < top / 2).count() > lit.iter().filter(|&&x| x >= top / 2).count());
    // it breathes with its beam: brighter as its beam is
    let strong = Beam { power: b.power + q!(0.1), ..b };
    let wide = Beam { wide: b.wide + q!(0.1), ..b };
    let (s, _) = pool_alone(&view, &strong, &|_| {});
    let (w, _) = pool_alone(&view, &wide, &|_| {});
    assert!(*s.iter().max().unwrap() > top, "stronger");
    assert!(w.iter().filter(|&&x| x >= 10).count() > lit.iter().filter(|&&x| x >= 10).count(), "wider");
}

#[test]
fn a_pool_is_softer_than_at_first_in_both_palettes() {
    // 000-APP-0189: about two thirds of 0179's light at the foot, and its edge more gradual, in both palettes; on the
    // grey, 0179's pool added 77 levels at the most (bright) and 105 (soft), with 24 and 34 between neighbouring cells.
    let b = a_beam(0);
    for (palette, most, step) in [(Palette::Bright, 77, 24), (Palette::Soft, 105, 34)] {
        let view = over(&b, q!(3.0), q!(5.0), q!(-0.08)).tinted(Tint { palette, ..Tint::default() });
        let (lit, _) = pool_alone(&view, &b, &|_| {});
        let top = *lit.iter().max().unwrap();
        let steepest = (0..lit.len()).flat_map(|i| [(i % 160 + 1 < 160).then(|| (lit[i] - lit[i + 1]).abs()), (i + 160 < lit.len()).then(|| (lit[i] - lit[i + 160]).abs())])
                                     .flatten().max().unwrap();
        eprintln!("{}: the brightest {} levels, {} between neighbours", palette.name(), top, steepest);
        assert!(top * 10 <= most * 7 && top * 10 >= most * 6, "{}: {} levels at the foot, against {}", palette.name(), top, most);
        assert!(steepest * 10 <= step * 7, "{}: {} levels between neighbours, against {}", palette.name(), steepest, step);
    }
}

#[test]
fn a_pool_stays_behind_what_is_nearer_and_shows_on_black_water() {
    let b = a_beam(0);
    let view = over(&b, q!(3.0), q!(5.0), q!(-0.08));
    let at = view.project(b.foot).unwrap();
    let (fc, fr) = ((at.x >> 16) as usize, (at.y >> 16) as usize);
    // a fish's and the reef's columns nearer than the floor keep their colours; the sand's glyphs and the motes are the
    // floor's, lit whatever depth they were put at
    let lay = |g: &mut Grid| for r in 0..48 {
        for (dc, owner) in [(0, FISH), (1, REEF), (2, FIN), (3, FOOD), (-1, SAND), (-2, MOTE)] {
            let i = r * 160 + (fc as i64 + dc) as usize;
            (g.depth[i], g.owner[i]) = (ONE, owner);
        }
    };
    let (lit, glyph) = pool_alone(&view, &b, &lay);
    for dc in [0i64, 1, 2, 3] {
        assert!((0..48).all(|r| { let i = r * 160 + (fc as i64 + dc) as usize; lit[i] == 0 && !glyph[i] }), "column {} kept", dc);
    }
    for dc in [-1i64, -2] {
        assert!(lit[fr * 160 + (fc as i64 + dc) as usize] >= 20, "column {} lit: {}", dc, lit[fr * 160 + (fc as i64 + dc) as usize]);
    }
    assert!(glyph[fr * 160 + fc - 1], "a glyph of the sand lit");
    assert!(lit[fr * 160 + fc + 4] >= 20, "and the floor beside the fish");
    // the water and the sand off: the pool still shows on the black, in both palettes, and alone there
    for palette in Palette::ALL {
        let black = view.clone().tinted(Tint { water: false, sand: false, palette });
        let mut g = Grid::new(160, 48).unwrap();
        g.clear(&black);
        pool(&mut g, &black, b.foot, b.wide, b.power);
        let shown: Vec<usize> = (0..g.cells.len()).filter(|&i| g.cells[i].bg != 0).collect();
        assert!(shown.len() > 30 && shown.contains(&(fr * 160 + fc)), "{}: {} cells", palette.name(), shown.len());
    }
}

#[test]
fn a_pool_changes_by_degrees_as_the_camera_passes_it_and_whatever_the_window() {
    // Gliding low over the floor towards a beam's foot from beyond the fog, over it and past it: the pool comes out of
    // the fog, grows and goes under the camera by degrees, its beam's light held still.
    let b = a_beam(0);
    let mut last: Option<Vec<i32>> = None;
    let (mut worst, mut top, mut seen) = (0, 0, 0);
    for k in 0..1700 {
        let view = over(&b, q!(1.2), q!(32.0) - k * q!(0.02), q!(-0.02));
        let (l, _) = pool_alone(&view, &b, &|_| {});
        if let Some(p) = &last {
            let (most, pops) = jumps(p, &l);
            assert!(pops == 0, "step {}: {} cells lit or put out at once", k, pops);
            worst = worst.max(most);
        }
        let brightest = *l.iter().max().unwrap();
        if brightest >= 10 { seen += 1; } // ten levels or more over eight units of the way at least
        top = top.max(brightest);
        last = Some(l);
    }
    assert!(last.unwrap().iter().all(|&x| x == 0), "under the camera, gone");
    eprintln!("a pool passed: {} levels a step at most, the brightest {}", worst, top);
    assert!(worst * 8 <= top && top >= 30 && seen > 400, "{} levels a step at most, the brightest {}, seen {} steps", worst, top, seen);
    // Beyond the fog and behind the camera: nothing.
    for back in [q!(40.0), q!(-3.0)] {
        assert!(pool_alone(&over(&b, q!(1.2), back, 0), &b, &|_| {}).0.iter().all(|&x| x == 0), "{} units back", back >> 16);
    }
    // The window's origin moved by whole segments, the camera with it: the same pools, cell for cell.
    let (seed, base) = (0xBEA, 400 * ONE as i64);
    let looking = |z: F, base: i64, t: F| {
        let view = View::turned(V3::new(q!(0.5), q!(1.5), z), ONE / 4 + q!(0.02), q!(-0.06), 160, 48, FLOOR);
        let mut g = Grid::new(160, 48).unwrap();
        g.clear(&view);
        shafts(&mut g, &view, t, seed, base, 100);
        g.cells.iter().map(|c| c.bg).collect::<Vec<u32>>()
    };
    for t in [0, q!(17.3)] {
        let here = looking(q!(20.0), base, t);
        for moved in [-3 * SEG as i64, 17 * SEG as i64] {
            assert!(here == looking(q!(20.0) - moved as F, base + moved, t), "moved by {} at {}", moved >> 16, t >> 16);
        }
    }
}

// 000-APP-0180 ---------------------------------------------------------------------------------------------------

#[test]
fn the_fish_cap_holds_the_reef_to_it_and_the_camera_falls_back_without_fish() {
    // Each cap from none to all: never more fish, through travel's segments and fish-eye's turns, within every bound.
    for motion in [Motion::Travel, Motion::FishEye] {
        let auto = {
            let mut a = Aquarium::new(settings(motion), 9, 120, 40).unwrap();
            (0..1200).map(|_| { a.advance(STEP_MS); a.world().fish.len() }).max().unwrap()
        };
        assert!(auto > 12, "{:?}: {} fish at most on auto", motion, auto);
        for cap in [0u8, 1, 4, 12] {
            let mut a = Aquarium::new(Settings { fish_cap: Some(cap), ..settings(motion) }, 9, 120, 40).unwrap();
            let mut most = 0;
            for _ in 0..1200 {
                a.advance(STEP_MS);
                most = most.max(a.world().fish.len());
                assert!(a.world().fish.len() <= cap as usize, "{:?} cap {}: {} fish", motion, cap, a.world().fish.len());
                a.check().unwrap();
            }
            assert!(most == cap as usize || cap == 12 && most >= 8, "{:?} cap {}: {} at most", motion, cap, most);
            if cap == 0 {
                // no fish: fish-eye follows none and the camera travels on
                assert!(a.world().followed().is_none());
                if motion == Motion::FishEye { assert!(a.world().cam.speed > 0, "with no fish the camera travels"); }
            }
        }
    }
    // Lowered on a running reef: those beyond it leave at once, paused too, the one followed last; raised again, the
    // reef fills as before, the seed, the camera and the steps kept.
    let mut a = Aquarium::new(Settings { follow: Follow::Auto, ..settings(Motion::FishEye) }, 9, 120, 40).unwrap();
    for _ in 0..600 { a.advance(STEP_MS); }
    let followed = a.world().followed().expect("a fish followed").0;
    let before = (a.seed, a.world().steps, a.world().eye);
    assert!(a.world().fish.len() > 3);
    assert!(a.configure(Settings { fish_cap: Some(1), paused: true, ..a.settings }));
    assert_eq!((a.world().fish.len(), a.world().followed().map(|f| f.0)), (1, Some(followed)), "the one followed stays");
    assert_eq!((a.seed, a.world().steps, a.world().eye), before);
    assert!(a.configure(Settings { fish_cap: Some(0), paused: false, ..a.settings }));
    assert!(a.world().fish.is_empty());
    for _ in 0..40 { a.advance(STEP_MS); a.check().unwrap(); }
    assert!(a.world().followed().is_none() && a.world().cam.speed > 0, "with no fish the camera travels");
    assert!(a.configure(Settings { fish_cap: None, ..a.settings }));
    let mut back = 0;
    for _ in 0..1200 { a.advance(STEP_MS); back = back.max(a.world().fish.len()); }
    assert!(back > 6 && a.world().followed().is_some(), "{} fish again", back);
}

#[test]
fn a_share_of_the_beams_stands_always_the_same_ones() {
    let (seed, base) = (0xBEA, 400 * ONE as i64);
    let places: Vec<(F, i64)> = (-20..20).flat_map(|i| (80..120).map(move |j| (i, j))).filter(|&(i, j)| beam_at(seed, i, j, 0, base, FLOOR).is_some()).collect();
    let count = |beams: u8| places.iter().filter(|&&(i, j)| stands(seed, i, j, beams)).count();
    assert_eq!((count(0), count(100)), (0, places.len()));
    for beams in [10u8, 25, 50, 75, 90] {
        let n = count(beams);
        assert!((n * 100).abs_diff(places.len() * beams as usize) <= places.len() * 6, "{} of 100: {} of {}", beams, n, places.len());
        // fewer keep some of the same: every one that stands at a share stands at any larger one
        assert!(places.iter().all(|&(i, j)| !stands(seed, i, j, beams) || stands(seed, i, j, beams + 10)));
    }
    // None of the light at 0, less of it at 50, all of it at 100; the scene itself the same at each.
    let view = View::turned(V3::new(0, q!(1.0), q!(20.0)), ONE / 4, q!(-0.04), 160, 48, FLOOR);
    let lit = |beams: u8| {
        let mut g = Grid::new(160, 48).unwrap();
        g.clear(&view);
        let clear = g.cells.clone();
        shafts(&mut g, &view, 0, seed, base, beams);
        g.cells.iter().zip(&clear).filter(|(a, b)| a.bg != b.bg).count()
    };
    let (none, half, all) = (lit(0), lit(50), lit(100));
    assert!(none == 0 && half > 0 && half < all, "{} {} {} cells lit", none, half, all);
    let mut a = Aquarium::new(settings(Motion::Travel), 9, 160, 48).unwrap();
    let mut b = Aquarium::new(Settings { beams: 0, ..settings(Motion::Travel) }, 9, 160, 48).unwrap();
    for _ in 0..300 { a.advance(STEP_MS); b.advance(STEP_MS); a.render(); b.render(); }
    assert_eq!(a.digest(), b.digest(), "the beams change the picture alone");
    assert_ne!(a.render().cells.iter().map(|c| c.bg).collect::<Vec<_>>(), b.render().cells.iter().map(|c| c.bg).collect::<Vec<_>>());
}

#[test]
fn lower_detail_draws_fewer_points_and_the_fish_swim_the_same() {
    for motion in [Motion::Aquarium, Motion::Travel, Motion::FishEye] {
        let mut scenes: Vec<Aquarium> = Detail::ALL.iter().map(|&detail| Aquarium::new(Settings { detail, seed: Some(9), ..settings(motion) }, 9, 160, 48).unwrap()).collect();
        let mut work = [0usize; 3];
        for step in 0..900 {
            for (k, a) in scenes.iter_mut().enumerate() {
                a.advance(STEP_MS);
                if step % 30 == 0 { a.render(); work[k] += a.drawn; }
            }
        }
        eprintln!("{:?}: low {}, normal {}, high {} points and rays", motion, work[0], work[1], work[2]);
        assert!(work[0] * 10 < work[1] * 6 && work[1] * 10 < work[2] * 8 && work[0] > 0, "{:?}: {:?}", motion, work);
        // the same paths: the scene's state alike at every detail
        let digests: Vec<u64> = scenes.iter().map(|a| a.digest()).collect();
        assert!(digests.iter().all(|&d| d == digests[0]), "{:?}: {:?}", motion, digests);
    }
}

#[test]
fn the_workload_settings_change_alone_and_never_turn_the_intelligence_on() {
    let base = Settings { seed: Some(9), ..settings(Motion::Travel) };
    let mut a = Aquarium::new(base, 9, 120, 40).unwrap();
    for _ in 0..200 { a.advance(STEP_MS); }
    let before = (a.digest(), a.world().steps, a.world().eye);
    for changed in [Settings { beams: 30, ..base }, Settings { detail: Detail::High, ..base }, Settings { detail: Detail::Low, beams: 0, ..base }] {
        assert!(a.configure(changed));
        assert_eq!(a.settings, changed);
        assert_eq!((a.digest(), a.world().steps, a.world().eye), before, "{:?}", changed);
        assert!(a.mind().is_none(), "no inference");
    }
    // Run with every workload setting at its least and its most: no decision asked while the intelligence is off.
    for s in [Settings { fish_cap: Some(0), beams: 0, detail: Detail::Low, ..base }, Settings { fish_cap: Some(32), beams: 100, detail: Detail::High, density: 5, ..base }] {
        let mut a = Aquarium::new(s, 9, 120, 40).unwrap();
        for k in 0..600 { a.advance(STEP_MS); if k % 20 == 0 { a.render(); } a.check().unwrap(); }
        assert_eq!((a.brain.made, a.brain.steps), (0, 0), "{:?}", s);
        assert!(a.mind().is_none());
    }
}

#[test]
fn the_first_person_lens_inverts_cell_centres_and_keeps_the_world() {
    use aquarium::Lens;
    for (cols, rows) in [(430, 90), (320, 100), (240, 67), (160, 50), (120, 40), (45, 90), (512, 256)] {
        for step in 0..=100 {
            let weight = step * ONE / 100;
            let v = View::turned(V3::default(), q!(0.43), q!(0.04), cols, rows, FLOOR).through(Lens::Fisheye, weight);
            for c in (0..=30).map(|i| (cols - 1) * i / 30) {
                for r in (0..=18).map(|j| (rows - 1) * j / 18) {
                    let ray = v.ray(c as i64, r as i64);
                    let p = v.project(ray.scale(q!(2.0))).unwrap();
                    assert_eq!((p.col(), p.row()), (c as i64, r as i64), "{cols}x{rows} weight {weight}");
                }
            }
        }
    }
    let v = View::new(V3::default(), 430, 90, FLOOR).through(Lens::Fisheye, ONE);
    let edge = v.ray(429, 41);
    assert!((atan2(edge.x, edge.z) - q!(75.0/360.0)).abs() < q!(0.001));
    let base = Settings { seed: Some(733), ..settings(Motion::FishEye) };
    let mut a = Aquarium::new(base, 733, 160, 48).unwrap();
    for _ in 0..40 { a.advance(STEP_MS); }
    let before = (a.digest(), a.world().steps, a.world().follow);
    let wide = a.render().cells.clone();
    assert!(a.configure(Settings { lens: Lens::Normal, ..base }));
    assert_ne!(a.render().cells, wide);
    assert_eq!((a.digest(), a.world().steps, a.world().follow), before);
    assert!(a.configure(base));
    assert_eq!(a.render().cells, wide);
    for motion in [Motion::Travel, Motion::Aquarium] {
        let mut other = Aquarium::new(Settings { motion, ..base }, 733, 160, 48).unwrap();
        let frame = other.render().cells.clone();
        assert!(other.configure(Settings { motion, lens: Lens::Normal, ..base }));
        assert_eq!(other.render().cells, frame);
    }
}

// Arm `arm` of an anemone drawn alone, the camera `back` units in front of the arm's middle and looking at it along +z:
// the grid, which cells are the arm's and which of them its rim; None when the arm is not all on the screen.
fn arm_alone(a: &aquarium::reef::Anemone, arm: usize, back: F) -> Option<(Grid, Vec<bool>, Vec<bool>)> {
    let points = a.arm(arm);
    let view = View::turned(points[aquarium::reef::NODES / 2].sub(V3::new(0, 0, back)), ONE / 4, 0, 160, 50, FLOOR);
    for p in points {
        let pr = view.project(p)?;
        if pr.col() < 2 || pr.row() < 2 || pr.col() > 157 || pr.row() > 47 { return None; }
    }
    let mut g = Grid::new(160, 50).unwrap();
    g.clear(&view);
    a.draw_arm(&mut g, &view, arm);
    let mine: Vec<bool> = g.owner.iter().map(|&o| o == REEF).collect();
    let rim = g.cells.iter().zip(&mine).map(|(c, &m)| m && b"|-/\\".contains(&c.ch)).collect();
    Some((g, mine, rim))
}

#[test]
fn an_anemones_arm_up_close_is_one_tube_with_its_rim_on_its_outline() {
    // 000-APP-0207: up close each arm was a string of beads, every bead with its rim. Now its rim is a band along its
    // outline, and its cells are one piece.
    let a = aquarium::reef::Anemone::new(V3::new(0, FLOOR + q!(0.12), q!(4.0)), 0, 7);
    let mut seen = 0;
    for arm in 0..aquarium::reef::ARMS {
        for back in [q!(0.6), q!(0.9), q!(1.2), q!(1.6), q!(2.0)] {
            let Some((_, mine, rim)) = arm_alone(&a, arm, back) else { continue };
            let at = |c: i64, r: i64| c >= 0 && r >= 0 && c < 160 && r < 50 && mine[(r * 160 + c) as usize];
            let cells = mine.iter().filter(|&&m| m).count();
            if cells < 60 { continue; }
            seen += 1;
            // the rim is a band along the outline: no rim cell farther from the nearest cell not the arm's than about a
            // third of the arm's widest half (in columns, a row counting two); a bead's ring crosses the arm's middle
            let outside = |c: i64, r: i64| -> i64 {
                let mut best = i64::MAX;
                for dr in -12i64..=12 { for dc in -24i64..=24 { if !at(c + dc, r + dr) { best = best.min(dc * dc + 4 * dr * dr); } } }
                best
            };
            let cells_at: Vec<(i64, i64)> = (0..mine.len()).filter(|&i| mine[i]).map(|i| ((i % 160) as i64, (i / 160) as i64)).collect();
            let widest = cells_at.iter().map(|&(c, r)| outside(c, r)).max().unwrap();
            let band = |d2: i64| { let d = (d2 as f64).sqrt(); d <= 0.35 * (widest as f64).sqrt() + 1.5 };
            let inner = cells_at.iter().filter(|&&(c, r)| rim[(r * 160 + c) as usize] && !band(outside(c, r))).count();
            assert_eq!(inner, 0, "arm {} from {}: {} rim cells inside the arm of {}", arm, back, inner, cells);
            // one piece: every cell of the arm reached from the first through its neighbours
            let first = mine.iter().position(|&m| m).unwrap();
            let mut reached = vec![false; mine.len()];
            let mut todo = vec![first];
            reached[first] = true;
            while let Some(i) = todo.pop() {
                let (c, r) = ((i % 160) as i64, (i / 160) as i64);
                for (dc, dr) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                    if at(c + dc, r + dr) { let j = ((r + dr) * 160 + c + dc) as usize; if !reached[j] { reached[j] = true; todo.push(j); } }
                }
            }
            assert_eq!(reached.iter().filter(|&&x| x).count(), cells, "arm {} from {}: the arm in pieces", arm, back);
        }
    }
    assert!(seen >= 40, "{} arms seen whole up close", seen);
}

#[test]
fn an_anemones_arm_bends_smoothly_through_its_points() {
    // 000-APP-0207: up close a straight stretch between each two of an arm's points showed a corner at each point. The
    // spine is now a smooth curve through them, as in MOB's prototype: it passes through every point, and its largest
    // turn from one sample to the next is at most two thirds of the largest turn the straight stretches make at a
    // point (a corner kept whole at one sample would be all of it).
    let turn = |a: V3, b: V3, c: V3| {
        let f = |v: V3| [v.x as f64, v.y as f64, v.z as f64];
        let (u, w) = (f(b.sub(a)), f(c.sub(b)));
        let dot = u[0] * w[0] + u[1] * w[1] + u[2] * w[2];
        let n = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt() * (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
        (dot / n).clamp(-1.0, 1.0).acos().to_degrees()
    };
    let mut a = aquarium::reef::Anemone::new(V3::new(0, FLOOR + q!(0.12), q!(4.0)), 0, 7);
    let mut bent = 0;
    for step in 0..400 {
        a.step(step * (ONE / 20), &[]);
        if step % 100 != 99 { continue; }
        for arm in 0..aquarium::reef::ARMS {
            let (points, spine) = (a.arm(arm), a.spine(arm));
            for (n, p) in points.iter().enumerate() { assert_eq!(spine[n * (spine.len() - 1) / (points.len() - 1)], *p, "arm {} point {}", arm, n); }
            let corner = (1..points.len() - 1).map(|n| turn(points[n - 1], points[n], points[n + 1])).fold(0f64, f64::max);
            let curve = (1..spine.len() - 1).map(|k| turn(spine[k - 1], spine[k], spine[k + 1])).fold(0f64, f64::max);
            if corner < 5.0 { continue; }
            bent += 1;
            assert!(curve <= corner * 2.0 / 3.0, "arm {} at step {}: the spine turns {:.1}°, the points' corner {:.1}°", arm, step, curve, corner);
        }
    }
    assert!(bent >= 100, "{} bent arms seen", bent);
}

// 100005-APP-0206: the phone's tilt steering the fish followed and the travel camera, and the shrimp they eat counted.
use aquarium::tilt::{self, Pilot, Reading, Steering, Stick, Turn, DEAD, FULL};
use aquarium::world::{path_x, CAMERA_CORRIDOR, CAMERA_TURN, FISH_CORRIDOR, PILOT_HIGH, PILOT_LOW};
use aquarium::TiltState;

// The reading of a phone whose face is `pitch` degrees towards the sky and turned `wheel` degrees clockwise as a wheel,
// on a desk turned by `turn`: 1 g, in the panel's axes.
fn reading(pitch: f64, wheel: f64, turn: Turn) -> Reading {
    let (p, w) = (pitch.to_radians(), wheel.to_radians());
    let (dx, dy, z) = (-w.sin() * p.cos() * 1000.0, w.cos() * p.cos() * 1000.0, p.sin() * 1000.0);
    // the desk's axes into the panel's: the inverse of the turn
    let (x, y) = match turn { Turn::Up => (dx, dy), Turn::Right => (dy, -dx), Turn::Down => (-dx, -dy), Turn::Left => (-dy, dx) };
    Reading { x: x.round() as i32, y: y.round() as i32, z: z.round() as i32 }
}

fn degrees(d: f64) -> F { (d / 360.0 * 65536.0).round() as F }
fn part(past: f64) -> F { ((past - 4.0) / 26.0 * 65536.0).clamp(0.0, 65536.0).round() as F }

#[test]
fn the_tilt_from_gravity_for_both_bases_and_each_turn_of_the_desk() {
    assert_eq!((DEAD, FULL), (degrees(4.0) - 0, degrees(30.0)));
    let near = |a: F, b: F, what: &str| assert!((a - b).abs() <= q!(0.012), "{}: {} for {}", what, a as f64 / 65536.0, b as f64 / 65536.0);
    for turn in [Turn::Up, Turn::Right, Turn::Down, Turn::Left] {
        for (steering, base) in [(Steering::Forward, 45.0), (Steering::Back, -45.0)] {
            let at = |pitch: f64, wheel: f64| tilt::stick(steering, reading(base + pitch, wheel, turn), turn).unwrap();
            assert_eq!(at(0.0, 0.0), Stick::default(), "{:?} {:?}: at the base, level", steering, turn);
            // within the dead zone nothing; past it in proportion; from 30° fully, and no more beyond
            assert_eq!(at(3.0, -3.0), Stick::default(), "{:?} {:?}: the dead zone", steering, turn);
            for (tilt, what) in [(10.0, "10°"), (17.0, "17°"), (30.0, "30°"), (40.0, "40°")] {
                let s = at(tilt, 0.0);
                near(s.dive, part(tilt), &format!("{:?} {:?}: the top edge {} away dives", steering, turn, what));
                near(s.turn, 0, "no turn");
                near(at(-tilt, 0.0).dive, -part(tilt), &format!("{:?} {:?}: {} towards you climbs", steering, turn, what));
                near(at(0.0, tilt).turn, part(tilt), &format!("{:?} {:?}: turned {} clockwise turns right", steering, turn, what));
                near(at(0.0, -tilt).turn, -part(tilt), &format!("{:?} {:?}: {} anticlockwise turns left", steering, turn, what));
                assert!(s.dive <= ONE && at(0.0, tilt).turn <= ONE);
            }
            // the right edge 20° down, the face as at the base, turns right as well
            let (r, a) = (reading(base, 0.0, Turn::Up), 20f64.to_radians());
            let side = Reading { x: (-1000.0 * a.sin()).round() as i32, y: (r.y as f64 * a.cos()).round() as i32, z: (r.z as f64 * a.cos()).round() as i32 };
            let s = tilt::stick(steering, side, Turn::Up).unwrap();
            assert!(s.turn > part(20.0) / 2 && s.dive.abs() <= q!(0.012), "{:?}: the right edge down turns right: {:?}", steering, s);
        }
    }
    assert_eq!(tilt::stick(Steering::Off, reading(45.0, 0.0, Turn::Up), Turn::Up), None, "off, no stick");
    assert_eq!(tilt::stick(Steering::Forward, Reading { x: 50, y: 100, z: 150 }, Turn::Up), None, "under 0.3 g, no stick");
    for s in Steering::ALL { assert_eq!(Steering::parse(s.name()), Some(s)); }
    assert_eq!(Steering::parse("tilt"), None);
    // eased over 150 ms: a quarter of the way each step of 50 ms
    let mut p = Pilot { want: Stick { dive: ONE, turn: -ONE }, now: Stick::default() };
    p.ease(50);
    assert_eq!((p.now.dive, p.now.turn), (ONE / 4, -ONE / 4));
    for _ in 0..40 { p.ease(50); }
    assert!(p.now.dive > ONE - q!(0.01) && p.now.turn < -ONE + q!(0.01));
}

// A fish-eye reef stepped until a fish is followed.
fn following(seed: u64) -> World {
    let mut w = World::new(seed, Motion::FishEye, 3, 5).unwrap();
    for _ in 0..400 { if w.follow.is_some() { break; } w.step(); }
    assert!(w.follow.is_some(), "seed {}: a fish to follow", seed);
    w
}

fn the_followed(w: &World) -> &Fish { w.fish.iter().find(|f| Some(f.id) == w.follow).unwrap() }

#[test]
fn the_fish_followed_goes_where_the_tilt_steers_it_within_its_bounds() {
    for seed in [3u64, 17, 2026] {
        // a turn to the right is a yaw falling, to the left rising
        for (turn, sign) in [(ONE, -1i64), (-ONE, 1)] {
            let mut w = following(seed);
            w.steer(Some(Stick { dive: 0, turn }));
            let mut swung = 0i64;
            for _ in 0..60 { let before = the_followed(&w).yaw; w.step(); swung += turn_to(before, the_followed(&w).yaw) as i64; }
            assert!(swung * sign > q!(0.15) as i64, "seed {}: turned {} in 3 s", seed, swung as f64 / 65536.0);
            let others = w.fish.iter().filter(|f| Some(f.id) != w.follow && f.steer.is_some()).count();
            assert_eq!(others, 0, "seed {}: the others swim by their rules", seed);
            w.check().unwrap();
        }
        // diving down to the sand and no deeper, climbing to the water's top and no higher
        let mut w = following(seed);
        w.steer(Some(Stick { dive: ONE, turn: 0 }));
        let mut lowest = F::MAX;
        for _ in 0..600 { w.step(); lowest = lowest.min(the_followed(&w).pos.y); }
        assert!(lowest >= PILOT_LOW - q!(0.12) && lowest < PILOT_LOW + q!(0.2), "seed {}: dived to {}", seed, lowest as f64 / 65536.0);
        w.steer(Some(Stick { dive: -ONE, turn: 0 }));
        let mut highest = F::MIN;
        for _ in 0..600 { w.step(); highest = highest.max(the_followed(&w).pos.y); }
        assert!(highest <= PILOT_HIGH + q!(0.12) && highest > PILOT_HIGH - q!(0.2), "seed {}: climbed to {}", seed, highest as f64 / 65536.0);
        // headed straight across the reef, it turns back along the edge of its corridor
        let id = w.follow.unwrap();
        let f = w.fish.iter_mut().find(|f| f.id == id).unwrap();
        (f.yaw, f.pitch) = (0, 0);
        w.steer(Some(Stick::default()));
        let mut widest = 0;
        for _ in 0..1200 {
            w.step();
            let f = the_followed(&w);
            widest = widest.max((f.pos.x - path_x(w.origin * SEG as i64 + f.pos.z as i64)).abs());
        }
        assert!(widest > FISH_CORRIDOR - q!(3.0) && widest <= FISH_CORRIDOR + q!(1.0), "seed {}: {} from the path", seed, widest as f64 / 65536.0);
        // let go, it swims on by its rules
        w.steer(None);
        w.step();
        assert_eq!(the_followed(&w).steer, None, "seed {}: let go", seed);
        w.check().unwrap();
    }
}

#[test]
fn showcase_opens_and_closes_the_lens_with_the_camera() {
    let mut w = World::new(733, Motion::Showcase, 5, 5).unwrap();
    let mut last = 0;
    let mut fish = false;
    for _ in 0..6000 {
        let v = w.view(120, 40);
        assert_eq!(v.eye, v.wide);
        assert!((v.wide - last).abs() < ONE / 10);
        if v.wide == ONE { fish = true; }
        if fish && v.wide == 0 { return; }
        last = v.wide;
        w.step();
    }
    panic!("no complete first-person handoff");
}

#[test]
fn the_travel_camera_turns_rises_and_keeps_to_its_corridor() {
    for seed in [5u64, 99] {
        let mut w = World::new(seed, Motion::Travel, 3, 5).unwrap();
        w.always_swim = false;
        let path = |w: &World| path_x(w.cam.abs + q!(3.2) as i64);
        w.steer(Some(Stick { dive: ONE, turn: ONE }));
        for k in 0..900 {
            w.step();
            assert_eq!(w.cam.abs, schedule(w.cam.clock).0, "seed {}: the camera keeps its schedule", seed);
            let e = w.eye;
            assert!((e.at.x - path(&w)).abs() <= CAMERA_CORRIDOR && e.at.y >= PILOT_LOW && e.at.y <= PILOT_HIGH, "seed {} step {}: {:?}", seed, k, e);
            assert!(turn_to(ONE / 4, e.yaw).abs() <= CAMERA_TURN);
        }
        // turned fully right, it went right across the reef to its corridor's edge, and down to the sand
        let e = w.eye;
        assert_eq!((turn_to(ONE / 4, e.yaw), w.cam.side), (-CAMERA_TURN, CAMERA_CORRIDOR), "seed {}", seed);
        assert_eq!(e.at.y, PILOT_LOW);
        assert!(e.pitch < 0, "diving, it looks down");
        // the other way, and up
        w.steer(Some(Stick { dive: -ONE, turn: -ONE }));
        for _ in 0..1200 { w.step(); }
        assert_eq!((turn_to(ONE / 4, w.eye.yaw), w.cam.side, w.eye.at.y), (CAMERA_TURN, -CAMERA_CORRIDOR, PILOT_HIGH), "seed {}", seed);
        // let go, back on the reef's path in a few seconds, level again
        w.steer(None);
        for _ in 0..200 { w.step(); }
        assert_eq!((w.cam.turn, w.cam.side, w.cam.lift, w.cam.tip, w.eye.yaw, w.eye.pitch), (0, 0, 0, 0, ONE / 4, 0), "seed {}", seed);
        w.check().unwrap();
    }
}

// A morsel here in the window and its place: the first in front of `at` within `within`.
fn a_morsel(w: &World) -> (usize, usize) {
    for (i, s) in w.segs.iter().enumerate() {
        for k in 0..s.nfood { if s.food[k].here() { return (i, k); } }
    }
    panic!("no morsel in the window");
}

// The morsel moved so that at the next step it is at `to`.
fn put_morsel(w: &mut World, (i, k): (usize, usize), to: V3) {
    let t = w.time() + q!(0.05);
    let m = &mut w.segs[i].food[k];
    m.home = m.home.add(to.sub(m.at(t)));
}

#[test]
fn a_shrimp_reached_by_the_steered_fish_or_the_camera_is_eaten_once_and_counted() {
    // the fish followed, its mouth at a morsel
    let mut w = following(41);
    w.steer(Some(Stick::default()));
    w.step();
    let (before, at) = (w.eaten, a_morsel(&w));
    let f = the_followed(&w);
    let mouth = f.mouth().add(f.heading().scale(mul(mul(f.speed, f.length), q!(0.05))));
    put_morsel(&mut w, at, mouth);
    w.step();
    assert_eq!((w.caught, w.eaten), (1, before + 1), "the fish steered ate it");
    assert!(!w.segs[at.0].food[at.1].here(), "and it is gone");
    for _ in 0..20 { w.step(); }
    assert_eq!(w.caught, 1, "eaten once");
    // the travel camera, resting at an anemone, its eye at a morsel
    let mut w = World::new(41, Motion::Travel, 3, 5).unwrap();
    w.always_swim = false;
    w.steer(Some(Stick::default()));
    while w.cam.speed > 0 || w.cam.turn != 0 { w.step(); }
    let at = a_morsel(&w);
    let eye = w.eye.at;
    put_morsel(&mut w, at, eye.add(V3::new(q!(0.1), 0, q!(0.1))));
    w.step();
    assert_eq!(w.caught, 1, "the camera ate it");
    for _ in 0..20 { w.step(); }
    assert_eq!(w.caught, 1, "eaten once");
    // not steered, the camera eats nothing
    let mut w = World::new(41, Motion::Travel, 3, 5).unwrap();
    while w.cam.speed > 0 { w.step(); }
    let (at, eye) = (a_morsel(&w), w.eye.at);
    put_morsel(&mut w, at, eye);
    w.step();
    assert_eq!(w.caught, 0, "a camera not steered eats nothing");
}

fn an_aquarium(motion: Motion, steer: Steering) -> Aquarium {
    Aquarium::new(Settings { motion, seed: Some(77), steer, ..Settings::default() }, 77, 100, 30).unwrap()
}

#[test]
fn the_same_tilts_give_the_same_frames_and_off_nothing_changes() {
    let tilts = |a: &mut Aquarium, wheel: f64| for k in 0..200 {
        if k % 3 == 0 { a.sense(reading(45.0 + (k as f64 / 7.0).sin() * 20.0, wheel, Turn::Up), Turn::Up); }
        a.advance(50);
    };
    for motion in [Motion::FishEye, Motion::Travel] {
        let (mut a, mut b, mut c) = (an_aquarium(motion, Steering::Forward), an_aquarium(motion, Steering::Forward), an_aquarium(motion, Steering::Forward));
        tilts(&mut a, 15.0);
        tilts(&mut b, 15.0);
        tilts(&mut c, -15.0);
        assert_eq!(a.digest(), b.digest(), "{:?}: the same tilts, the same scene", motion);
        assert_ne!(a.digest(), c.digest(), "{:?}: other tilts, another scene", motion);
        assert_eq!(a.tilt_state(), TiltState::Steering);
        // off, the readings change nothing; asked for with no sensor, nothing is steered either
        let (mut off, mut none, mut quiet) = (an_aquarium(motion, Steering::Off), an_aquarium(motion, Steering::Off), an_aquarium(motion, Steering::Forward));
        tilts(&mut off, 15.0);
        for _ in 0..200 { none.advance(50); quiet.advance(50); }
        assert_eq!(off.digest(), none.digest(), "{:?}: off, the tilt changes nothing", motion);
        assert_eq!(quiet.digest(), none.digest(), "{:?}: no sensor, nothing steered", motion);
        assert_eq!((off.tilt_state(), quiet.tilt_state()), (TiltState::Off, TiltState::NoSensor));
        assert!(off.world().pilot.is_none() && quiet.world().pilot.is_none());
    }
    // a second with no reading: level, and said
    let mut a = an_aquarium(Motion::FishEye, Steering::Back);
    a.sense(reading(-45.0 + 25.0, 20.0, Turn::Left), Turn::Left);
    a.advance(50);
    assert!(a.world().pilot.unwrap().want.dive > q!(0.7));
    for _ in 0..21 { a.advance(50); }
    assert_eq!((a.tilt_state(), a.world().pilot.unwrap().want), (TiltState::Quiet, Stick::default()));
}

#[test]
fn the_shrimp_eaten_are_counted_at_the_top_right_from_the_first_and_again_from_none() {
    let mut a = an_aquarium(Motion::Travel, Steering::Forward);
    a.corner = Some((99, 1));
    let row = |a: &mut Aquarium| { let g = a.render(); (0..g.cols).map(|c| g.cells[g.cols + c].ch as char).collect::<String>() };
    // down among the shrimp, then across the reef one way and the other until the camera eats one
    let mut k = 0;
    while a.caught() == 0 && k < 24_000 {
        let (pitch, wheel) = if k < 25 { (75.0, 0.0) } else { (45.0, if (k / 80) % 2 == 0 { 30.0 } else { -30.0 }) };
        a.sense(reading(pitch, wheel, Turn::Up), Turn::Up);
        a.advance(50);
        if a.caught() == 0 { assert!(!row(&mut a).contains("@))<"), "step {}: none eaten, no count", k); }
        k += 1;
    }
    assert_eq!(a.caught(), 1, "a shrimp eaten in {} s", k / 20);
    let shown = row(&mut a);
    assert!(shown[..99].ends_with(" @))< 1 "), "the count at the top right: {:?}", shown);
    // off: no count; on again: from none
    let mut s = a.settings;
    s.steer = Steering::Off;
    assert!(a.configure(s));
    assert!(!row(&mut a).contains("@))<"), "off, no count");
    s.steer = Steering::Back;
    assert!(a.configure(s));
    assert_eq!(a.caught(), 0, "on again, from none");
}

// 000-APP-0191: the fish keep clear of one another.
use aquarium::apart::{nearest, PUSH};

// The pairs of fish whose bodies overlap, and the least room between two of them (units).
fn overlaps(fish: &[Fish]) -> (usize, F) {
    let bodies: Vec<_> = fish.iter().map(|f| f.body()).collect();
    let (mut n, mut least) = (0, F::MAX);
    for i in 0..bodies.len() {
        for j in i + 1..bodies.len() {
            let room = nearest(&bodies[i], &bodies[j]).0 - bodies[i].r - bodies[j].r;
            least = least.min(room);
            if room < 0 { n += 1; }
        }
    }
    (n, least)
}

// Each fish of `after` that was in `before` turned and moved within its bounds in the step, its place taken back by
// `back` along z where the window moved: at most 0.3 turns a second, and its fastest swim (3 lengths a second at the
// quickest pace) and the two pushes apart.
fn within_bounds(before: &[(u64, V3, F)], after: &[Fish], back: F, what: &str) {
    for f in after {
        let Some(&(_, pos, yaw)) = before.iter().find(|b| b.0 == f.id) else { continue };
        let moved = V3::new(f.pos.x, f.pos.y, f.pos.z + back).sub(pos).len();
        let most = mul(mul(q!(3.0), mul(f.length, q!(1.6))), q!(0.05)) + 2 * PUSH + q!(0.002);
        assert!(moved <= most, "{}: fish {} moved {} in a step, at most {}", what, f.id, moved as f64 / 65536.0, most as f64 / 65536.0);
        assert!(turn_to(yaw, f.yaw).abs() <= mul(q!(0.3), q!(0.05)) + 4, "{}: fish {} turned {} in a step", what, f.id, turn_to(yaw, f.yaw));
    }
}

// A step of `w`, checked: within the bounds, and no two bodies overlapping after it. The least room.
fn step_clear(w: &mut World, what: &str) -> F {
    let before: Vec<(u64, V3, F)> = w.fish.iter().map(|f| (f.id, f.pos, f.yaw)).collect();
    let origin = w.origin;
    w.step();
    within_bounds(&before, &w.fish, ((w.origin - origin) * SEG as i64) as F, what);
    let (n, least) = overlaps(&w.fish);
    assert_eq!(n, 0, "{}: {} pairs overlap, the least room {}", what, n, least as f64 / 65536.0);
    least
}

#[test]
fn no_two_fish_overlap_at_the_largest_population_in_any_motion() {
    // The most fish (Fish at 5), each motion, several seeds; the camera's fish in fish-eye among them.
    for motion in [Motion::Aquarium, Motion::Travel, Motion::FishEye] {
        for seed in [1u64, 7, 733] {
            let mut w = World::new(seed, motion, 5, 5).unwrap();
            let (mut most, mut least) = (0, F::MAX);
            for k in 0..1500 {
                least = least.min(step_clear(&mut w, &format!("{:?} seed {} step {}", motion, seed, k)));
                most = most.max(w.fish.len());
            }
            assert!(most >= 12, "{:?} seed {}: {} fish at most", motion, seed, most);
            assert!(least >= 0);
        }
    }
}

#[test]
fn no_two_fish_overlap_while_the_model_steers_them() {
    // The intelligence on: the model's wishes are bent away from the bodies near too.
    for seed in [7u32, 733] {
        let s = Settings { intelligence: true, density: 5, seed: Some(seed), ..settings(Motion::Aquarium) };
        let mut a = Aquarium::new(s, seed, 160, 48).unwrap();
        for k in 0..600 {
            let before: Vec<(u64, V3, F)> = a.world().fish.iter().map(|f| (f.id, f.pos, f.yaw)).collect();
            let origin = a.world().origin;
            a.advance(STEP_MS);
            let w = a.world();
            within_bounds(&before, &w.fish, ((w.origin - origin) * SEG as i64) as F, &format!("seed {} step {}", seed, k));
            assert_eq!(overlaps(&w.fish).0, 0, "seed {} step {}", seed, k);
        }
    }
}

#[test]
fn a_dense_school_all_aiming_at_one_place_keeps_clear() {
    // Seven followers whose places beside the leader are all the leader's own: they crowd it and one another.
    for seed in [3u64, 11] {
        let mut w = World::new(seed, Motion::Aquarium, 5, 5).unwrap();
        w.fish.clear();
        // in front of the camera, where the reef keeps its fish
        let at = V3::new(w.eye.at.x, q!(-0.3), w.eye.at.z + q!(4.0));
        w.fish.push(Fish::new(1000, Design::Chromis, q!(0.3), Role::Wander, at, ONE / 4, Rng::new(seed)));
        for k in 1..8u64 {
            let ring = V3::new(mul(q!(0.7), cos(k as F * ONE / 7)), q!(0.1) * (k as F % 3 - 1), mul(q!(0.7), sin(k as F * ONE / 7)));
            w.fish.push(Fish::new(1000 + k, Design::Chromis, q!(0.28), Role::Follow { leader: 1000, offset: V3::default() }, at.add(ring), ONE / 4, Rng::new(seed + k)));
        }
        assert_eq!(overlaps(&w.fish).0, 0, "placed clear");
        let mut least = F::MAX;
        for k in 0..600 { least = least.min(step_clear(&mut w, &format!("seed {} school step {}", seed, k))); }
        // they crowd it, near
        let leader = w.fish.iter().find(|f| f.id == 1000).map(|f| f.pos).unwrap();
        let school: Vec<F> = w.fish.iter().filter(|f| (1001..1008).contains(&f.id)).map(|f| f.pos.sub(leader).len()).collect();
        assert!(school.len() == 7 && school.iter().all(|&d| d < q!(1.5)), "seed {}: the school kept together: {:?}", seed, school.iter().map(|&d| d as f64 / 65536.0).collect::<Vec<_>>());
        assert!(least < q!(0.1), "seed {}: they came close, {}", seed, least as f64 / 65536.0);
    }
}

#[test]
fn hungry_fish_feeding_at_once_keep_clear_and_still_eat() {
    for seed in [5u64, 99] {
        let mut w = World::new(seed, Motion::Aquarium, 5, 5).unwrap();
        for k in 0..2400 {
            if k % 200 == 0 { for f in w.fish.iter_mut() { f.hunger = ONE; } }
            step_clear(&mut w, &format!("seed {} feeding step {}", seed, k));
        }
        assert!(w.eaten >= 3, "seed {}: {} eaten", seed, w.eaten);
    }
}

#[test]
fn two_fish_meeting_head_on_near_the_side_turn_each_to_its_own_side_and_pass() {
    for seed in [2u64, 8, 21] {
        let mut w = World::new(seed, Motion::Aquarium, 1, 5).unwrap();
        w.fish.clear();
        // across the view, a little aside of the camera's line
        let (x, y, z) = (w.eye.at.x + q!(3.0), q!(-0.4), w.eye.at.z + q!(2.0));
        let mut a = Fish::new(2001, Design::Tang, q!(0.55), Role::Wander, V3::new(x, y, z), ONE / 4, Rng::new(seed));
        let mut b = Fish::new(2002, Design::Unicorn, q!(0.6), Role::Wander, V3::new(x, y, z + q!(3.0)), 3 * ONE / 4, Rng::new(seed + 1));
        (a.target, b.target) = (V3::new(x, y, z + q!(6.0)), V3::new(x, y, z - q!(3.0)));
        (a.timer, b.timer, a.cruise, b.cruise) = (q!(60.0), q!(60.0), q!(0.9), q!(0.9));
        w.fish.extend([a, b]);
        let mut sides = (0, 0);
        for k in 0..300 {
            step_clear(&mut w, &format!("seed {} head on step {}", seed, k));
            let (a, b) = (&w.fish[0], &w.fish[1]);
            if (a.pos.z - b.pos.z).abs() < q!(0.3) { sides = (a.pos.x - x, b.pos.x - x); }
            if a.pos.z > b.pos.z + q!(1.0) { break; }
        }
        let (a, b) = (&w.fish[0], &w.fish[1]);
        assert!(a.pos.z > b.pos.z + q!(1.0), "seed {}: they passed ({:?}, {:?})", seed, a.pos, b.pos);
        // both to their own right or both to their left, as their identities choose: on either side of the line
        assert!(sides.0 != 0 && sides.1 != 0 && (sides.0 > 0) != (sides.1 > 0), "seed {}: apart as they met: {:?}", seed, sides);
    }
}

#[test]
fn keeping_clear_gives_the_same_steps_for_the_same_seed() {
    for motion in [Motion::Aquarium, Motion::Travel] {
        let mut a = World::new(733, motion, 5, 5).unwrap();
        let mut b = World::new(733, motion, 5, 5).unwrap();
        for _ in 0..800 { a.step(); b.step(); assert_eq!(a.digest(), b.digest()); }
    }
}

#[test]
fn an_old_reading_never_restarts_the_turn() {
    let mut a = an_aquarium(Motion::Travel, Steering::Forward);
    let sample = reading(60.0, -20.0, Turn::Right);
    for _ in 0..3 {
        a.sense_at(sample, Turn::Right, 1001);
        assert_eq!(a.tilt_state(), TiltState::Quiet);
        assert_eq!(a.world().pilot.unwrap().want, Stick::default());
        a.advance(50);
    }
    a.sense_at(sample, Turn::Right, 1);
    assert_eq!(a.tilt_state(), TiltState::Steering);
    assert_ne!(a.world().pilot.unwrap().want, Stick::default());
}

// 100005-APP-0214: the horizon level with the ground as the phone turns as a wheel, the picture turned against it.
use aquarium::draw::{sample, turned_frame, widest_frame, Frame};
use aquarium::tilt::{Horizon, Level, LEAN_MG};
use aquarium::BUDGET;

#[test]
fn the_roll_from_gravity_for_each_turn_of_the_desk_and_none_lying_flat() {
    for turn in [Turn::Up, Turn::Right, Turn::Down, Turn::Left] {
        for pitch in [0.0, 30.0, 60.0, -40.0] {
            for wheel in [0.0, 10.0, -10.0, 45.0, -90.0, 135.0, 179.0] {
                let r = tilt::roll(reading(pitch, wheel, turn), turn).unwrap_or_else(|| panic!("{:?} {} {}", turn, pitch, wheel));
                assert!(turn_to(degrees(wheel), r).abs() <= q!(0.003), "{:?} pitch {} wheel {}: {}°", turn, pitch, wheel, r as f64 * 360.0 / 65536.0);
            }
        }
        // Nearer than about 15° to lying flat the angle is the sensor's noise: none.
        assert_eq!(tilt::roll(reading(80.0, 30.0, turn), turn), None, "{:?}", turn);
        assert_eq!(tilt::roll(reading(-80.0, 30.0, turn), turn), None, "{:?}", turn);
        assert!(tilt::roll(reading(70.0, 30.0, turn), turn).is_some(), "{:?}: 340 mg across the face", turn);
    }
    assert!((1000.0 * 80f64.to_radians().cos()) < LEAN_MG as f64 && (1000.0 * 70f64.to_radians().cos()) > LEAN_MG as f64);
    assert_eq!((Horizon::default(), Horizon::parse("level"), Horizon::parse("screen"), Horizon::parse("tilt")), (Horizon::Screen, Some(Horizon::Level), Some(Horizon::Screen), None));
}

#[test]
fn the_horizon_eases_the_short_way_round_and_settles() {
    // From 170° to -170°: through 180°, not back through none.
    let mut l = Level { want: degrees(-170.0), now: degrees(170.0) };
    let mut seen = Vec::new();
    for _ in 0..40 { l.ease(50); seen.push(l.now); }
    assert!(seen.iter().all(|&a| a.abs() >= degrees(169.9)), "the short way: {:?}", seen.iter().map(|&a| a as f64 * 360.0 / 65536.0).collect::<Vec<_>>());
    assert_eq!(l.now, l.want, "settled");
    // A step's share: a quarter of the gap a 50 ms step, none at 0 ms, at once within a two-thousandth of a turn.
    let mut l = Level { want: degrees(40.0), now: 0 };
    l.ease(0);
    assert_eq!(l.now, 0);
    l.ease(50);
    assert!(close(l.now, degrees(10.0), 2), "{}", l.now);
    let mut l = Level { want: ONE / 4096, now: 0 };
    l.ease(1);
    assert_eq!(l.now, ONE / 4096);
}

// The screen's grid at `angle` drawn through the turned frame, as `render` does.
fn turned(w: &World, cols: usize, rows: usize, angle: F) -> (Grid, Frame) {
    let frame = turned_frame(cols, rows, angle);
    let mut wide = Grid::new(frame.cols, frame.rows).unwrap();
    w.draw_in(&mut wide, frame, Tint::default(), 100, Detail::Normal);
    let mut screen = Grid::new(cols, rows).unwrap();
    sample(&mut screen, &wide, &frame, angle);
    (screen, frame)
}

// Unturned, the turned path draws each cell inside the screen's edge as the screen's own does: the outline broken at
// the same cells. On the edge the wide picture goes on beyond it, a fish the edge cuts and a beam's dust there.
#[test]
fn unturned_the_turned_path_draws_the_screen_cell_for_cell() {
    for (cols, rows, motion) in [(160, 48, Motion::Travel), (45, 51, Motion::FishEye), (103, 22, Motion::Aquarium), (90, 103, Motion::Showcase)] {
        let mut a = Aquarium::new(settings(motion), 5, cols, rows).unwrap();
        for _ in 0..120 { a.advance(STEP_MS); }
        let mut direct = Grid::new(cols, rows).unwrap();
        a.world().draw(&mut direct, Tint::default(), 100, Detail::Normal);
        let (screen, frame) = turned(a.world(), cols, rows, 0);
        assert!(frame.cols > cols && frame.rows > rows, "{}x{}: a margin all round", cols, rows);
        let inside = |i: usize| (1..cols - 1).contains(&(i % cols)) && (1..rows - 1).contains(&(i / cols));
        let same = |i: usize| (direct.cells[i], direct.depth[i], direct.owner[i]) == (screen.cells[i], screen.depth[i], screen.owner[i]);
        let differ: Vec<_> = (0..cols * rows).filter(|&i| inside(i) && !same(i)).map(|i| (i % cols, i / cols, direct.cells[i].ch as char, screen.cells[i].ch as char)).collect();
        assert!(differ.is_empty(), "{}x{} {:?}: {} cells differ: {:?}", cols, rows, motion, differ.len(), &differ[..differ.len().min(6)]);
        assert!((0..cols * rows).filter(|&i| same(i)).count() * 100 >= cols * rows * 99, "{}x{}: the edge too, nearly all", cols, rows);
    }
}

// Each column's first row of sand: where the picture with its sand differs from the one without.
fn sand_line(a: &mut Aquarium) -> Vec<usize> {
    let with: Vec<u32> = a.render().cells.iter().map(|c| c.bg).collect();
    let mut s = a.settings;
    s.sand = false;
    assert!(a.configure(s));
    let without: Vec<u32> = a.render().cells.iter().map(|c| c.bg).collect();
    s.sand = true;
    assert!(a.configure(s));
    let (cols, rows) = (a.grid().cols, a.grid().rows);
    (0..cols).map(|c| (0..rows).find(|&r| with[r * cols + c] != without[r * cols + c]).unwrap_or(rows)).collect()
}

fn middle(mut v: Vec<usize>) -> f64 { v.sort_unstable(); v[v.len() / 2] as f64 }

#[test]
fn level_the_horizon_stays_with_the_ground_as_the_phone_turns() {
    let (cols, rows) = (160, 48);
    for turn in [Turn::Up, Turn::Right, Turn::Down, Turn::Left] {
        for wheel in [15.0, -15.0, 8.0] {
            let mut a = Aquarium::new(Settings { horizon: Horizon::Level, ..settings(Motion::Aquarium) }, 3, cols, rows).unwrap();
            for _ in 0..40 { a.sense(reading(30.0, wheel, turn), turn); a.advance(STEP_MS); }
            assert_eq!(a.level.now, a.level.want, "{:?} {}: settled", turn, wheel);
            assert!(turn_to(a.level.now, degrees(wheel)).abs() <= q!(0.003), "{:?} {}: {}", turn, wheel, a.level.now);
            assert!(!a.turning());
            // The horizon rises to the right as the phone turns clockwise, by the turn's slope: a row is two columns.
            let line = sand_line(&mut a);
            let (left, right) = (middle(line[10..30].to_vec()), middle(line[130..150].to_vec()));
            let slope = 120.0 * wheel.to_radians().tan() / 2.0;
            assert!(((left - right) - slope).abs() <= 2.5, "{:?} {}°: rows {} on the left and {} on the right, {} expected between", turn, wheel, left, right, slope);
        }
    }
    // Along the screen, or turned with nothing read: flat.
    for (horizon, sensed) in [(Horizon::Screen, true), (Horizon::Level, false)] {
        let mut a = Aquarium::new(Settings { horizon, ..settings(Motion::Aquarium) }, 3, cols, rows).unwrap();
        for _ in 0..40 { if sensed { a.sense(reading(30.0, 15.0, Turn::Up), Turn::Up); } a.advance(STEP_MS); }
        assert_eq!(a.level, Level::default(), "{:?}", horizon);
        let line = sand_line(&mut a);
        assert_eq!(middle(line[10..30].to_vec()), middle(line[130..150].to_vec()), "{:?}: flat", horizon);
    }
}

#[test]
fn the_horizon_holds_lying_flat_goes_back_when_the_sensor_is_quiet_and_turns_while_paused() {
    let mut a = Aquarium::new(Settings { horizon: Horizon::Level, ..settings(Motion::Aquarium) }, 3, 100, 30).unwrap();
    for _ in 0..30 { a.sense(reading(20.0, 25.0, Turn::Up), Turn::Up); a.advance(STEP_MS); }
    let leaning = a.level.now;
    assert!(turn_to(leaning, degrees(25.0)).abs() <= q!(0.003));
    // Laid nearly flat: the last turn held, not the noise.
    for k in 0..30 { a.sense(reading(85.0, if k % 2 == 0 { 120.0 } else { -60.0 }, Turn::Up), Turn::Up); a.advance(STEP_MS); }
    assert_eq!(a.level.now, leaning, "held lying flat");
    // A second with no reading: back along the screen, by degrees.
    for _ in 0..21 { a.advance(STEP_MS); }
    assert!(a.turning() && a.level.want == 0 && a.level.now != 0, "easing back");
    for _ in 0..40 { a.advance(STEP_MS); }
    assert_eq!(a.level, Level::default());
    // Paused, the scene stands but the horizon still turns.
    let mut s = a.settings;
    s.paused = true;
    assert!(a.configure(s));
    let still = a.digest();
    a.sense(reading(20.0, -30.0, Turn::Up), Turn::Up);
    assert_eq!(a.advance(STEP_MS), 0);
    assert!(a.turning() && a.level.now < 0, "turning while paused");
    assert_eq!(a.digest(), still);
}

#[test]
fn the_sensor_is_read_while_the_horizon_is_level_or_the_steering_moves_the_scene() {
    for steer in Steering::ALL {
        for horizon in [Horizon::Screen, Horizon::Level] {
            for paused in [false, true] {
                let a = Aquarium::new(Settings { steer, horizon, paused, ..settings(Motion::Aquarium) }, 3, 100, 30).unwrap();
                let want = horizon == Horizon::Level || (steer != Steering::Off && !paused);
                assert_eq!(a.wants_tilt(), want, "{:?} {:?} paused {}", steer, horizon, paused);
            }
        }
    }
    // The defaults (no steering, the horizon along the screen) read nothing.
    assert!(!Aquarium::new(settings(Motion::Aquarium), 3, 100, 30).unwrap().wants_tilt());
}

#[test]
fn the_turned_frame_fits_the_widest_and_its_memory_the_budget() {
    for (cols, rows) in [(45, 51), (103, 22), (160, 48), (90, 103), (206, 45), (480, 135), (1, 1)] {
        let most = widest_frame(cols, rows);
        for k in 0..256 {
            let f = turned_frame(cols, rows, (k * ONE / 256) - ONE / 2);
            assert!(f.cols <= most.cols && f.rows <= most.rows && f.cols * f.rows <= most.cols * most.rows, "{}x{} at {}/256: {:?} in {:?}", cols, rows, k, (f.cols, f.rows), (most.cols, most.rows));
            assert!(f.cols >= cols && f.rows >= rows);
        }
        assert!(most.cols <= aquarium::draw::MAX_COLS && most.rows <= aquarium::draw::MAX_ROWS);
        // Turned once, the scene holds the wide grid within its budget, and drops it on a new size.
        let Some(mut a) = Aquarium::new(Settings { horizon: Horizon::Level, ..settings(Motion::Aquarium) }, 3, cols, rows) else { continue };
        let flat = a.workspace();
        for _ in 0..30 { a.sense(reading(20.0, 33.0, Turn::Up), Turn::Up); a.advance(STEP_MS); }
        a.render();
        assert!(a.workspace() > flat && a.workspace() <= BUDGET, "{}x{}: {} bytes", cols, rows, a.workspace());
        assert!(a.resize(cols.max(2) - 1, rows));
        assert!(a.workspace() < flat + 16 * 1024, "{}x{}: dropped", cols, rows);
    }
    // Refused, the picture stays along the screen, as a scene whose horizon is the screen's draws it.
    let small = Aquarium::new(settings(Motion::Aquarium), 3, 160, 48).unwrap().workspace() + 1024;
    let (mut b, mut c) = (Aquarium::within(Settings { horizon: Horizon::Level, ..settings(Motion::Aquarium) }, 3, 160, 48, small).unwrap(), Aquarium::new(settings(Motion::Aquarium), 3, 160, 48).unwrap());
    for _ in 0..30 {
        for x in [&mut b, &mut c] { x.sense(reading(20.0, 33.0, Turn::Up), Turn::Up); x.advance(STEP_MS); }
    }
    assert!(b.turning() || b.level.now != 0, "turned, as asked");
    let along = c.render().cells.clone();
    assert!(b.render().cells == along && b.workspace() <= small, "no room to turn: along the screen");
}

#[test]
fn always_swim_crosses_stations_after_a_single_reading_and_rejoins_without_a_jump() {
    for motion in [Motion::Travel, Motion::FishEye] {
        let mut a = an_aquarium(motion, Steering::Forward);
        assert!(a.configure(Settings { fish_cap: Some(0), ..a.settings }));
        assert!(a.settings.always_swim);
        for _ in 0..650 { a.advance(50); }
        assert_eq!(a.world().cam.speed, 0, "no sensor, scheduled stop");
        a.sense(reading(45.0, 0.0, Turn::Up), Turn::Up);
        let start = a.world().cam.abs;
        for k in 0..2300 {
            let before = a.world().cam.abs;
            a.advance(50);
            assert!(a.world().cam.abs > before, "{motion:?} step {k}");
            a.check().unwrap();
        }
        assert!(a.world().cam.abs > start + 2 * LEG);
        assert_eq!(a.tilt_state(), TiltState::Quiet);
        assert!(a.configure(Settings { paused: true, ..a.settings }));
        let here = a.world().cam.abs;
        assert_eq!(a.advance(200), 0);
        assert_eq!(a.world().cam.abs, here);
        assert!(a.configure(Settings { paused: false, always_swim: false, ..a.settings }));
        a.advance(50);
        assert!((0..=ONE as i64 / 20).contains(&(a.world().cam.abs - here)));
        assert!((0..1300).any(|_| { a.advance(50); a.world().cam.speed == 0 }));
        assert!(a.configure(Settings { always_swim: true, ..a.settings }));
        a.advance(50);
        assert!(a.world().cam.speed > 0);
    }
}

#[test]
fn always_swim_keeps_the_piloted_fish_moving_with_a_stationary_phone() {
    for (base, steer) in [(45.0, Steering::Forward), (-45.0, Steering::Back)] {
        let mut a = an_aquarium(Motion::FishEye, steer);
        let id = a.world().follow.unwrap();
        for k in 0..2000 {
            if k < 500 { a.sense(reading(base, 0.0, Turn::Up), Turn::Up); }
            if k == 500 { a.sense(reading(base, 25.0, Turn::Up), Turn::Up); }
            let pos = |a: &Aquarium| {
                let f = the_followed(a.world());
                (f.pos.x, f.pos.y, a.world().origin * SEG as i64 + f.pos.z as i64)
            };
            let before = pos(&a);
            a.advance(50);
            let f = the_followed(a.world());
            assert_eq!(f.id, id);
            assert!(f.speed > 0 && f.rest == 0 && f.stare == 0);
            assert_ne!(pos(&a), before, "step {k}");
            a.check().unwrap();
        }
        assert_eq!(a.tilt_state(), TiltState::Quiet);
    }
}
