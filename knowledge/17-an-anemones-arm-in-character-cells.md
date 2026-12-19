# 17 — An anemone's arm drawn in character cells: whole up close, smooth at its points

**Revision:** 2026-12-16, branch `claude/wizardly-franklin-kec1a9`. **Track:** `APP`. **Why:** the maintainer saw `wm`'s anemone fall apart into beads up close, while in the Ubuntu prototype its arms look whole. Task [000-APP-0207](../issues/000-APP-0207-the-anemones-arms-whole-up-close.md) changed how an arm is drawn. This file keeps how the reference and the prototype draw an arm, what `wm` does now, what it costs, and what was tried before. The code is `wm/src/aquarium/reef.rs` (`Anemone::spine`, `draw_arm`, `tube`, `Stretch`).

**Scope.** The figures are from the host (this track's cloud container, x86-64, `rustc -O`), not a board's (MC-12.1). How it looks on the boards and the phone is MOB's and the maintainer's to judge.

## 1. How the reference and the prototype draw an arm

- **ASCII Lab** (`01-clownfish/clownfish.py` at commit `d6e51e28144702ba7134d1c520c45d2c5b6d1557`, MIT, the reference `wm`'s aquarium was adapted from; read in a read-only clone):
  - 50 arms of 14 nodes each, lengths 0.60 to 1.02, `ARM_R = 0.043`, a mound of 1.10 × 0.36 × 0.80 (lines 465–481);
  - the arm is a smooth curve through its nodes, a cubic Hermite with each node's tangent half the difference of its neighbours, sampled 34 times (`at`, lines 587–597);
  - the thickness thins along the arm, swells a little before the tip (a Gaussian of 0.012 at 0.86 of the way) and ends in a rounded cap (line 590).
- **The maintainer's prototype**, as MOB described it on 2026-12-16 (`APP/2026-12-16T1630Z-MOB-poco-tilt-and-anemone.md` on `internal-dev-messages`; MOB read the code, this track did not):
  - the same arms (`upstream/01-clownfish/clownfish.py:465-481`);
  - each arm resampled to 60 points, whatever its distance (`src/live-scene.py:254-267`);
  - for each cell, the minimum of the squared distance over the squared radius across the whole arm is taken before shading (`src/live-raster.c:49-103`);
  - a cell is rim above 0.49 of that ratio, with a glyph along the arm (bar, dash, slash or backslash), so the discs in between draw no outlines inside the arm.

## 2. What `wm` drew, and why it fell apart

- **The port** (000-APP-0171) scaled the anemone down: a mound of 0.88 × 0.29 × 0.64, arms of 9 points, lengths 0.55 to 0.95, `ARM_R = 0.03`, no swelling before the tip. These differences are as found in the code; the reasons for them were not recorded.
- **Beads.** Each arm was 25 discs on straight stretches between its points, three a stretch, each disc with its own rim. Up close a disc is many cells wide, so its rim showed inside the arm, and where discs were farther apart than their radius there were gaps.

## 3. What `wm` does now

- **A smooth spine** (`Anemone::spine`): the reference's cubic Hermite through the 9 points, 3 samples between each two, 25 in all. It passes through every point.
  - With straight stretches, the largest turn at a point was up to 30.5° (2000 steps of the surge, every tenth looked at, 50 arms).
  - Along the spine, the largest turn from one sample to the next was at most 0.62 of the corner it replaces (most 0.4 to 0.6). A corner kept whole at one sample would be all of it.
- **One tube, owned by the nearest stretch** (`tube`): where a stretch between two samples is 1.5 columns thick or more, the arm is drawn a row at a time.
  - Each cell goes to the stretch whose squared distance over its squared radius is least, over the whole arm, the earlier on a tie.
  - The cell is drawn when that ratio is under 1, and is rim above 0.70 of the radius, the same as the prototype's 0.49 of its square.
  - The row's best is kept in a buffer of `MAX_COLS` (512) words on the stack.
- **Thinner,** a disc at each sample of the spine, as before.

## 4. What was tried before, and what it left

- **Tubes per stretch of 9 points, each cell compared with the stretches beside it** (commit f71bf2e37, the first fix of 000-APP-0207): the rim lay only on the outline, and each arm was one piece (`an_anemones_arm_up_close_is_one_tube_with_its_rim_on_its_outline`). Its stretches were straight, so up close the arm showed a corner at each point.
- **Why the comparison had to cover the whole arm** (reasoning, not a measured failure): with three stretches between each two points, a stretch is about as long as the arm is thick. A cell inside one stretch's radius can then be nearest a stretch two away, which a comparison with the neighbours alone would not see. The rim could then be drawn inside the arm.

## 5. What it costs

Both anemones' arms on 160 × 50 cells, per frame, host build `-O`, the second of two interleaved runs while another build loaded the container. Times under load vary by tens of percent; compare the columns, not the absolute values.

| Camera | Straight tubes (f71bf2e37) | Smooth spine, whole-arm owner |
|---|---|---|
| at 3.2 units, the stop | 209 µs, 1263 cells | 266 µs, 1282 cells |
| at 1.2 units | 1010 µs, 5744 cells | 1194 µs, 5751 cells |
| at 0.6 units | 1066 µs, 6347 cells | 1175 µs, 6349 cells |

- The first try of the whole-arm owner took twice the time up close. Most of it was a 128-bit division a cell, and the radius worked out from the arm's profile again at every cell. Each stretch now keeps its way's inverse and its two end radii, and the radius in between is taken straight between them.
- At the stop, the cost is the spine itself: 25 Hermite samples an arm, 50 arms, two anemones.

## 6. Not done

- The port's thinner arms and the missing swelling before the tip (section 2) are left as they are. Whether to follow the reference's proportions is the maintainer's choice, on a screen.
- The look on the boards and the phone.
