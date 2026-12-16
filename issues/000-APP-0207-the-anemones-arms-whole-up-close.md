# 000-APP-0207 — The anemone's arms drawn whole up close

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** the maintainer, 2026-12-16 · **Roadmap:** track G; H / 205 · **Constitution:** MC-12.1, MC-12.3

## Problem

The maintainer said on 2026-12-16:

> Поправить анемон - сейчас он при приближении разбивается на шарики, при этом в прототипе он нормальный - шупальца выглядят цельными. Если есть вопросы по его реализации под линукс (исходный прототип) задай треку mob, он даст нужную информацию, проект аквариум рядом с ним на компьютере.

So up close the anemone falls apart into beads, while in the Linux prototype its arms look whole.

`Anemone::draw` (`wm/src/aquarium/reef.rs`) draws each arm as 25 discs, three between each pair of the arm's 9 points, and each disc draws its own rim. Up close a disc is many cells wide, so its rim shows inside the arm and the arm reads as a string of beads. Where the discs are farther apart than their radius, there are gaps between them.

## Plan

1. **Each arm a tube on the screen.**
   - A cell is inside the arm where it lies within the arm's radius of the nearest segment of the projected spine.
   - Its depth, radius, colour and glow come from that point of the spine.
   - The rim is drawn only at the tube's outline, its glyph along the arm.
2. **As many spine samples as the arm's projected length needs,** within a bound.
3. **Compared with MOB's Ubuntu prototype:** how it draws an arm up close is asked of MOB.

## Acceptance criteria

- **Host tests:**
  - an arm seen up close, filling a third of the screen, has no rim cells inside its outline and no gaps along it;
  - far away it draws as before;
  - the time to draw the anemone on 160 × 50 cells, measured on the host before and after.
- **QEMU:** the wm and reef suites pass.
- **The look** on the boards and the phone is MOB's and the maintainer's.

## Progress

**2026-12-16, commit f71bf2e37 on `claude/wizardly-franklin-kec1a9`:** each arm drawn as a tube up close.

- **How.** `Anemone::draw_arm` (`wm/src/aquarium/reef.rs`) projects the arm's 9 joints.
  - A stretch between two joints whose ends are 1.5 columns thick or more is filled as one tube. Each cell's distance from the stretch's axis gives its depth, radius, glow and shading, the rows counted twice a column's height.
  - Where two stretches meet, a cell belongs to the one nearer it, so the joint shows no seam.
  - The rim glyph runs along the arm's outline.
  - A thinner stretch is drawn point by point as before, 3 points a stretch.
- **Host test** `an_anemones_arm_up_close_is_one_tube_with_its_rim_on_its_outline` (`tests/aquarium_host.rs`). It draws each of the 50 arms alone from 0.6, 0.9, 1.2, 1.6 and 2.0 units and checks every view where the arm covers 60 cells or more, at least 40 of them.
  - It finds no rim cell inside the arm, farther from its edge than the rim's band, and each arm is one piece.
  - With the old point-by-point drawing forced, it fails at once: 32 rim cells inside an arm of 397.
- **All 51 aquarium host tests** pass, the 6 of 100005-APP-0206 included.
- **The time** to draw both anemones' arms on 160 × 50 cells, host build `-O`, per frame, measured on this container (MC-12.1):

  | Camera | Before | After |
  |---|---|---|
  | at 3.2 units, the stop | 196 µs, 1262 cells | 199 µs, 1263 cells |
  | at 1.2 units | 713 µs, 5579 cells | 949 µs, 5744 cells |
  | at 0.6 units | 773 µs, 6243 cells | 1022 µs, 6347 cells |

  At the stop it costs the same; up close a third more.
- **QEMU, x86, this container (TCG, 4 CPUs):** the whole wm suite passed at ca0d99027 (21 checks) and again at c5984ecd0 (22).
- **The reef suite, the same container, at c5984ecd0:** passed (30 minutes travelling at 1920 × 1080, 7.2 frames a second of 10 under TCG; the figures are in [100005-APP-0206](100005-APP-0206-the-aquarium-steered-by-the-phones-tilt.md)). The suite's travel passes the anemones at the stop's distance, not up close.
- **Not done yet:**
  - MOB's answer on the prototype's arms (asked on `internal-dev-messages`, `MOB/2026-12-16T1029Z-APP-aquarium-tilt-steering-and-the-anemones-arms.md`);
  - the look on the boards and the phone.

## Related

- [000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md): the anemone's arms.
- [000-APP-0190](000-APP-0190-first-person-optics-and-the-water-surface.md): MOB's near plane, which clips geometry that crosses it.
