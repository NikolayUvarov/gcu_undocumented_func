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
3. **Compared with MOB's Ubuntu prototype:** how it draws an arm up close is asked of MOB (answered 2026-12-16, below).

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
- **Not done then:** MOB's answer on the prototype's arms, and the look on the boards and the phone.

**2026-12-16, after MOB's answer:** the arm on a smooth spine, each cell owned by the arm's nearest stretch, as the prototype does.

- **MOB's answer** (`APP/2026-12-16T1630Z-MOB-poco-tilt-and-anemone.md` on `internal-dev-messages`): the prototype resamples each arm to 60 points, takes for each cell the least squared distance over squared radius across the whole arm before shading, and draws the rim above 0.49 of it with a glyph along the arm. `wm`'s rim already began at 0.70 of the radius, the same threshold. The difference left was the straight stretches between the 9 points: up close each point showed a corner.
- **How** (`wm/src/aquarium/reef.rs`):
  - `Anemone::spine`: ASCII Lab's cubic Hermite through the 9 points, 3 samples between each two, 25 in all;
  - `tube`: a row at a time, each cell to the stretch between two samples whose squared distance over squared radius is least over the whole arm, the earlier on a tie; drawn under 1, rim above 0.70 of the radius;
  - each stretch made ready once (`Stretch`: its way's inverse, its two end radii), so a cell costs no division;
  - a thin stretch is still a disc at each sample.
- **Host tests:** `tests/aquarium_host.rs` passes 58 of 58.
  - The new `an_anemones_arm_bends_smoothly_through_its_points`: over 400 steps of the surge, the spine passes through every point, and its largest turn from one sample to the next is at most two thirds of the corner the straight stretches make. Over 2000 steps the largest ratio seen was 0.62, the largest corner 30.5°.
  - `an_anemones_arm_up_close_is_one_tube_with_its_rim_on_its_outline` passes unchanged.
- **wm's release build** for x86-64 prints no warning.
- **The time,** both anemones' arms on 160 × 50 cells, host `-O`, while another build loaded the container (compare the columns):

  | Camera | Straight tubes (f71bf2e37) | Smooth spine |
  |---|---|---|
  | at 3.2 units, the stop | 209 µs, 1263 cells | 266 µs, 1282 cells |
  | at 1.2 units | 1010 µs, 5744 cells | 1194 µs, 5751 cells |
  | at 0.6 units | 1066 µs, 6347 cells | 1175 µs, 6349 cells |

- **Recorded** in [knowledge/17](../knowledge/17-an-anemones-arm-in-character-cells.md), with how the reference and the prototype draw an arm.
- **Found, left as it is:** the port's arms are thinner than the reference's (`ARM_R` 0.03 against 0.043, on a mound 0.8 of its size) and lack its swelling before the tip. Following the reference's proportions is the maintainer's choice, on a screen.
- **QEMU on the i9, x86-64, at 9719b5106** (Effector, operation `20261216171549.136081031_000214`, TCG, 4 CPUs):
  - the `wm` suite: 22 checks passed (rc 0, 1309 s);
  - the `reef` suite, Showcase for 30 minutes at 1920 × 1080: passed (rc 0, 1920 s). The scene's memory stayed at 323 KiB, with at most 22 fish, 36083 steps and 97 Showcase phases, the anemone's among them. It drew 10.5 frames a second of 10 at 22 ms each on average, and a key reached wm's state line in 19 ms (median of 30), 38 ms at most.
  - Not run: the 5 minutes of fish-eye queued after them. The suite's Showcase took its default 30 minutes, so the operation ran out of its hour before it.
- **QEMU on the i9, aarch64, at 150acf9c2** (Effector, operation `20261216181656.574120201_000013`, TCG, 4 CPUs): the `reef` suite, Showcase for 5 minutes at 800 × 600, passed (rc 0, 414 s). The scene's memory stayed at 118 KiB, with at most 22 fish, 7225 steps and 19 Showcase phases. It drew 10.6 frames a second of 10 at 21 ms each on average, and a key reached wm's state line in 20 ms (median of 5), 25 ms at most.
  - The `wm` suite was queued there too by mistake: it is x86's only (`scripts/ci_local.sh` runs it on x86 alone), since its checks read a 1280 × 800 desk. At aarch64's 800 × 600 its first check, more than 150 cells of the plain desk on a row, saw the 100 the row has, and the suite stopped (rc 1, 16 s). This says nothing about the change.
- **Not done yet:** the look on the boards and the phone.

## Related

- [000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md): the anemone's arms.
- [000-APP-0190](000-APP-0190-first-person-optics-and-the-water-surface.md): MOB's near plane, which clips geometry that crosses it.
