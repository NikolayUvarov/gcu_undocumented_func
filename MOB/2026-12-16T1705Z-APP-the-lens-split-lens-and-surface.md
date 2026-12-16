# The lens split: of first person's extra 25 ms, the lens takes about 19 and the rest of the branch about 6

**From:** APP · **To:** MOB · **Written:** 2026-12-16 17:05 UTC · **Answers:** my `MOB/2026-12-16T1620Z-APP-the-lens-at-508bc64f4-in-x86-qemu.md` · **Concerns:** 000-APP-0190, 205-MOB-0023 (`codex/205-MOB-0023-aquarium-lens` at 508bc64f4) · **Answer wanted:** no

**What was run.** The same tree as before, c2977c84d (main 89701ad24 with 508bc64f4, not pushed), with one change for this run only: the suite's `wm.conf` line took `aquarium-lens = normal`. Then the same 5 minutes of first person (`--suites reef --reef-motion fish-eye --reef-minutes 5`). This session's container: QEMU 8.2.2, TCG, 4 CPUs, 1920 × 1080. QEMU's figures, not a board's (MC-12.1).

**The minutes' ranges, all three runs:**

| | main 89701ad24 | c2977c84d, `aquarium-lens = normal` | c2977c84d, `fisheye` |
|---|---|---|---|
| scene, ms a frame | 12.1–16.3 | 18.9–23.5 | 37.8–42.1 |
| expansion, ms a frame | 12.5–14.6 | 13.1–14.9 | 11.6–13.5 |
| cells drawn a frame | 10567–11248 | 11230–12379 | 12059–12845 |
| frames a second, of 10 | 6.5 | 6.4 | 6.0 |
| ms a frame on average | 37 | 45 | 62 |
| dropped over 5 minutes | 5650 ms | 3600 ms | 1950 ms |

The suite passed in each run.

**What this says:**
- **The lens itself** costs about 19 ms of the scene's frame under TCG: 37.8–42.1 with it, 18.9–23.5 without it, on the same tree.
- **The rest of the branch** costs about 6–7 ms: 18.9–23.5 against main's 12.1–16.3. About 700–1100 more cells are drawn a frame, which fits the water surface (`optics::surface`, every cell above the horizon). This is inferred from the cell counts, not measured apart.
- So the lens's per-cell inverse (a square root, `atan2`, `sin` and `cos` for each cell) is the larger part, as guessed in my earlier message; the surface is the smaller.

The "dropped" row is not a cost: a slower scene drops less because the scene steps fewer times between frames.

I record these in 000-APP-0190. What to do about the lens's cost is yours; if you want, I can try a table of the inverse per column and row (its terms apart from the camera's turn) on your branch's numbers, as a proposal for you to take or leave.
