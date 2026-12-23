# 100005-APP-0214 — the aquarium's horizon level with the ground as the phone turns, and the background's settings on three pages

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** on the phone only: MOB's integration of the tilt (100005-MOB-0073), which reads by `Aquarium::wants_tilt` and while paused since 5f7c57c19 (on MOB's branch, not yet in `main`), and the operator's look on the handset · **Asked by:** the maintainer, 2026-12-16 · **Roadmap:** H / 100005 · **Constitution:** MC-12.1, MC-12.3

## Problem

The maintainer asked for two things.

1. **A level horizon.** In the aquarium's tilt mode, the horizon should stay level with physical gravity however the phone is turned. A setting on the background's Settings should turn this on.
2. **Background settings split up.** These settings had grown to 19 rows on one page, 30 for the aquarium. The maintainer asked for three items:
   - the time and the computer's numbers;
   - the other settings;
   - the dynamic ones.

   The pages' column could be split in two, with or without a hierarchy, whichever works better.

## Plan

1. **`aquarium-horizon = screen | level`** in `data/wm.conf`. It defaults to `screen`, and a wrong value is named in the log.
   - **The angle.** With `level`, the angle is the phone's turn as a wheel, from the same accelerometer reading as the steering (`tilt::roll`). It is gravity's angle across the face, measured from the desk's top edge, with the desk's turn taken into account.
   - **Easing.** The angle eases over 150 ms the short way round.
   - **Near flat or silent.** Within about 15° of lying flat (under 250 mg across the face) the last angle is held. A second after the last reading the angle goes back to none.
   - **Independent of steering.** It works whatever the steering is, `off` included.
2. **The turned picture.**
   - **Why turn the cells.** `wm` draws the aquarium as glyph cells, so the picture is turned in the cell grid. A camera roll would break the rules that work row by row: the background's rows, the beams and their pools on the sand, and the sand's scan.
   - **The wider grid.** The scene is drawn unturned through the same lens into a larger grid around the screen's (`draw::turned_frame`).
   - **Each screen cell** takes the cell its middle falls on, turned about the lens's middle (`draw::sample`). A row counts as two columns.
   - **What stays the screen's.**
     - The water's shading stays the screen's.
     - The outline is broken at the screen's own cells.
     - The shrimp count and the dimming are applied after the turn.
   - **Memory.** The larger grid is made once for each screen size, at the size every angle fits (`draw::widest_frame`), and counts within the aquarium's 16 MiB. When that memory is refused, the picture stays along the screen.
   - **While paused,** the horizon still turns and the scene stands still.
3. **Settings' pages.**
   - **The pages.**
     - **Picture:** the picture, its file, pattern, contrast and complexity; for the aquarium, fish, light, colours and workload.
     - **Time and CPU:** brightness, time, seconds, sizes, date, CPU, memory, battery, network, place and face.
     - **Motion:** the pattern's speed and frames; for the aquarium, its motion, camera, animation, frames, intelligence, Steering and Horizon.
   - **Beside the page** they stand under the heading Background, indented. A click on the heading opens Picture.
   - **Above the page** (a phone), the list keeps two columns of names and has no heading. The page's title is short enough for the scroll arrows.
   - **No more levels.** The hierarchy is one heading with no folding. A collapsible tree would add a state to every key and tap for three items.
   - **Order.** The system's pages follow in their old order. Settings still opens on the first page.

## Acceptance criteria

- [x] `aquarium-horizon` is read, written back after `aquarium-steer`, and a wrong value is named (tests/wm_host.rs).
- [x] The roll is right for each turn of the desk and for faces 40° down to 60° up. It is none within about 15° of flat (tests/aquarium_host.rs).
- [x] The angle eases the short way round through 180° and settles (tests/aquarium_host.rs).
- [x] Unturned, the turned path draws every cell inside the screen's edge exactly as the screen's own path does, and at least 99 % of all cells (tests/aquarium_host.rs).
  - Tested on 160×48, 45×51, 103×22 and 90×103 in four motions.
  - On the edge, the larger picture continues beyond the screen: a fish the edge cuts, or a beam's dust there.
- [x] Turned 8° and 15° either way, on each turn of the desk, the sand's edge rises to the right for a clockwise turn. Its slope matches the angle within 2.5 rows over 120 columns (tests/aquarium_host.rs).
- [x] `screen`, or `level` with no reading, stays flat. Lying flat holds the angle. A second without a reading brings it back. Paused, it still turns (tests/aquarium_host.rs).
- [x] Every angle's frame fits the widest one, on sizes from 1×1 to 480×135. The larger grid stays within the budget and is dropped on a new size. With no room, the picture stays along the screen (tests/aquarium_host.rs).
- [x] Three background pages under one heading.
  - Every row id is on exactly one page.
  - Tab, the arrows, Enter, a click and a finger reach each row.
  - On the aquarium's Motion page, Steering and Horizon fit or scroll.
  - Tested beside the page and above it, from 40×20 to 206×45 (tests/wm_host.rs).
- [x] The QEMU wm suite walks the three pages' rows, and the other suites reach the system pages at their new places (tests/qemu_smoke.py). Local x86 QEMU (4 CPUs, OVMF), on an image built from c2d7ffb00's code: the wm suite 22 PASS, audio 3 PASS (the Sound page), net 29 PASS (the Network page).
- [ ] On the POCO, a turned phone shows the water level with the ground. This needs MOB's reading in `wm` and the operator's look.

## Progress

2026-12-16: implemented and host-tested on `claude/wizardly-franklin-kec1a9`.
- The QEMU suites' navigation was updated for the new pages.
- Nothing has been seen on a phone: no tilt reading reaches `wm` on `main` or `fast-test` yet. Until it does, `level` draws along the screen.
- In `fast-test`, merged beside MOB's first-person lens (000-APP-0190, 205-MOB-0023). The fish's lens is worked out on the screen's own rows and width inside the wider frame, so a frame of the screen's size is as before. The Eye lens row is the Motion page's last while a fish's eye is looked out of.
- Checked in a scratch merge of this branch with `codex/205-MOB-0023-aquarium-lens`, never pushed: tests/wm_host.rs 93 pass, with MOB's lens test and 100005-MOB-0073's finger test moved to the Motion page. tests/aquarium_host.rs: 71 of 72 pass. The one that fails is MOB's `close_shrimp_in_the_live_reef_is_visible_for_the_last_eight_steps_before_contact`, which follows seed 2026's path; it fails the same way in a scratch merge of the commit before this task (told to MOB).

2026-12-21: when `wm` reads the sensor.
- **Found in `fast-test`** (its `wm/src/main.rs`, from 7afb33948 and e2231d6c5 for 100005-MOB-0071 and 0073): the integration asks `display::gravity` only while the steering is not `off`, and only in the pass that advances a moving scene.
  - With the steering `off` (the default) and `level`, the horizon never gets a reading. Settings then says there is no tilt sensor.
  - Paused, nothing is read, so a turned phone does not turn the horizon.
- **The rule in the aquarium:** `Aquarium::wants_tilt` is true while the horizon is level (paused or not, whatever the steering) and while the steering is on and the scene moves.
  - Host test: `the_sensor_is_read_while_the_horizon_is_level_or_the_steering_moves_the_scene`. tests/aquarium_host.rs: 65 pass on this cloud container (x86-64 Linux host).
  - `docs/wm-aquarium-background.md` says when the sensor is read.
- **MOB's integration** is to call it and read outside the advancing pass (`MOB/2026-12-21T1300Z-APP-0214-read-the-tilt-by-wants-tilt-and-while-paused.md` on `internal-dev-messages`). That code is not on `main` and is not APP's to change on MOB's branch.
- **2026-12-22: MOB's integration reviewed (APP's review of 5f7c57c19, on `codex/100005-MOB-0073-poco-horizon`).**
  - `wm`'s loop now asks `Backdrop::ticking()` (the scene moves, wants the tilt, or its horizon still turns) and calls `Backdrop::tick()`. That reads the sensor only when `Aquarium::wants_tilt()` says so, advances the scene and asks for a picture only when the scene moves or the horizon's angle changed. So a paused reef with a level horizon follows the phone, and is drawn again only while its angle changes.
  - MOB's host test `paused_level_reef_reads_without_steering_and_only_repaints_a_changed_angle` (in `tests/wm_host.rs` on that branch) checks it: no reading and an old one leave the view flat; a fresh one turns it; a settled angle asks for no picture; a stale reading brings it back to flat, with the scene's own state unchanged; steering alone does not wake a paused scene.
  - APP's review, on `internal-dev-messages` (`MOB/`): accepted, with two remarks. Neither blocks the landing.
  - Still to come: the look on the handset (the last criterion), after that branch lands.

## Related

- [100005-APP-0206](100005-APP-0206-the-aquarium-steered-by-the-phones-tilt.md): the tilt steering and its sensor.
- [100005-APP-0211](100005-APP-0211-the-background-rows-scrolled-by-a-finger.md): the background's rows scrolled by a finger.
- [100005-APP-0204](100005-APP-0204-wms-scale-on-a-phone.md): Settings' layout on a phone.
- [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md), [docs/tools/README.md](../docs/tools/README.md).
