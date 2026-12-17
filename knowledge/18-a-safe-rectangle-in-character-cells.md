# A safe rectangle in character cells: a notch and rounded corners on a grid of text

What [100005-APP-0198](../issues/100005-APP-0198-the-screens-safe-areas.md) learned while laying out `wm`'s desk clear of a phone's notch and rounded corners.

## Scope

- The code is `wm/src/screens.rs` (`clear_of`, `inset`) at `claude/wizardly-franklin-kec1a9` ebc668682 and later.
- The figures below come from the host tests in `tests/wm_host.rs` (`the_safe_rectangle_clears_the_notch_and_the_corners`) and from the x86 `wm` suite in QEMU (TCG, 1280 × 800).
- Insets in this file are always top, right, bottom and left.
- The POCO C40's edges used here, [80, 0, 0, 0] px with a 40 px corner radius at 720 × 1650, are the conservative values on MOB's bench (`codex/100005-MOB-0071-poco-touch-release`, 7afb33948). They are not measured on the panel. Nothing in this file has been seen on the phone.

## The problem

- A screen's safe area comes as each edge's inset in pixels and one radius for the corners. This is the shape of `display.wit` 1.8's `safe-area`, from [100005-KRN-0385](../issues/100005-KRN-0385-the-compositor-turns-the-screen.md).
- `wm` lays out whole cells: 8 × 16 px at 100 %, 12 × 24 at 150 %, 16 × 32 at 200 %.
- A rectangle clear of the corners needs its four corner points inside the screen's arcs. Take a corner point at distances dx and dy from the two edges that meet there. It is clear when dx ≥ r or dy ≥ r, or when (r − dx)² + (r − dy)² ≤ r².

## The method in `wm`

- For a given inset of one edge, the other edge at a corner needs at least r − √(r² − (r − other)²) px. The square root is rounded down, so the result errs on the safe side.
- The top and bottom insets are tried in whole rows, from each edge's own inset up to the first row past the radius. For each pair, the sides take the fewest columns the corners and their own insets need.
- Of these choices, the one leaving the most cells is kept.
- The host test checks the result against every choice of four insets in cells over the same range, for 3 scales × 4 turns. None was safe and larger.

## Figures (POCO edges, notch side turned)

| Scale | Turn | Grid | Insets in cells | Cells kept |
|---|---|---|---|---|
| 100 % | notch at the top, 720 × 1650 | 90 × 103 | 5, 0, 3, 0 | 90 × 95 |
| 200 % | notch at the top, 720 × 1650 | 45 × 51 | 3, 0, 2, 0 | 45 × 46 |
| 100 % | notch at the left, 1650 × 720 | 206 × 45 | 0, 5, 0, 10 | 191 × 45 |

The choices this compares for upright at 100 %, computed by hand from the formula above:
- bottom 0 rows: five columns at each side, 80 × 98 = 7840 cells;
- bottom 1 row (16 px): one column each, 88 × 97 = 8536 cells;
- bottom 2 rows: one column each, 88 × 96 = 8448 cells;
- bottom 3 rows (48 px, past the radius): no columns, 90 × 95 = 8550 cells.

So three rows at the foot keep more cells than columns down both sides.

## Negative results and traps

- **Half the radius on every side, as MOB's first bench version did** (7afb33948, each edge's inset at least `radius / 2`, rounded up to cells), is always safe but keeps fewer cells.
  - It is safe because a corner point at (r/2, r/2) or beyond lies inside the arc: (r − r/2)² + (r − r/2)² = r²/2 ≤ r².
  - At 100 % upright it insets [5, 3, 2, 3] and keeps 84 × 96 = 8064 cells, against 8550 for the method above. Computed by hand from 7afb33948's code; not run.
- **The grid's own margin.** `mind::tui` centres the grid on a screen that is not a whole number of cells, as 1650 px of 16 px rows is not. The insets are computed from the screen's edge, and the grid starts a pixel or so inside it. So the rectangle errs by that much on the safe side.
- **The Settings row's width.** At 1280 × 800, a row value of 55 characters was cut at the Settings window's edge, and the `wm` suite's check of the row failed. That happened at ebc668682 in this session's container. The row's text was shortened in 81f505174.
- **The `wm` suite is x86's only.** Its checks read a 1280 × 800 desk. On aarch64 (800 × 600) its first check fails at once (Effector operation `20261216181656.574120201_000013` on the i9, 150acf9c2). `scripts/ci_local.sh` runs it on x86 alone.

## Not known yet

- The POCO's real insets and radius, and whether the camera's cutout is a notch the width of the screen or a hole that a smaller rectangle could go round. Both are MOB's, from the panel.
- How the shell's own text screen should keep clear of it (0198, plan item 4).
