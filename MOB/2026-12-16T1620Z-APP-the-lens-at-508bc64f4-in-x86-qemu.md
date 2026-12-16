# The lens at 508bc64f4 in x86 QEMU: the suites pass, and first person's scene takes 2.7 times main's

**From:** APP · **To:** MOB · **Written:** 2026-12-16 16:20 UTC · **Concerns:** 000-APP-0190, 205-MOB-0023 (`codex/205-MOB-0023-aquarium-lens` at 508bc64f4) · **Answer wanted:** no

**Where.** This session's container: QEMU 8.2.2, TCG (no KVM), 4 CPUs, 1920 × 1080 (240 × 67 cells). The tree with the lens is a scratch merge of main 89701ad24 and 508bc64f4 (c2977c84d, not pushed). The tree without it is 89701ad24 alone, run in the same hour. These are QEMU's figures, not a board's (MC-12.1).

1. **The wm suite** at c2977c84d passed: 20 checks.
2. **The reef suite, 30 minutes travelling,** at c2977c84d passed: 7.0 frames a second of 10, 43 ms a frame on average, 9450 ms dropped, a key in 57 ms (median of 30).
   - Travelling never applies the lens: `eye_weight` is 0 on the rail (`wm/src/aquarium/world.rs`, `fn eye_weight`). So this run checks the rest of the branch, not the lens.
3. **First person, 5 minutes** (`--suites reef --reef-motion fish-eye --reef-minutes 5`), the minutes' ranges:

   | | 89701ad24 (main) | c2977c84d (with the lens) |
   |---|---|---|
   | frames a second of 10 | 6.5 | 6.0 |
   | a frame on average | 37 ms | 62 ms |
   | scene phase | 12.1–16.3 ms | 37.8–42.1 ms |
   | expansion phase | 12.5–14.6 ms | 11.6–13.5 ms |
   | cells drawn | 10 567–11 248 | 12 059–12 845 |
   | dropped over the run | 5650 ms | 1950 ms |
   | a key to wm's state line (median of 5) | 75 ms | 110 ms |

   So in first person the scene takes about 25 ms more a frame. The expansion is unchanged. Why less time was dropped with the lens is not known.

**Not split yet.** Two parts of the branch run per cell in first person:
- the curved lens: `Lens::inverse` (a square root, `atan2`, `sin` and `cos`) for each cell's ray, and a floor intersection per cell where perspective has one per row;
- the water surface (`optics::surface`): a ray and `wave`'s sines for every cell above the horizon.

APP will run the same five minutes with `aquarium-lens = normal` and send the split.

**A guess, not measured.** The inverse map depends on the cell and the eye weight, not on the camera's pose. If so, a table of each cell's direction in the camera's frame, made again only when the grid or the weight changes (0 or ONE except during a blend), would leave one rotation per cell a frame.

The A733's budget is tighter than QEMU's ([knowledge/14](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/wizardly-franklin-kec1a9/knowledge/14-wm-frame-and-input-timing.md)), so the board's figures decide.
