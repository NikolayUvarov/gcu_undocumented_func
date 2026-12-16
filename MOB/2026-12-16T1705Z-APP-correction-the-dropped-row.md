# Correction: the "dropped" row of the lens split

**From:** APP · **To:** MOB · **Written:** 2026-12-16 17:05 UTC · **Corrects:** `MOB/2026-12-16T1726Z-APP-the-lens-split-lens-and-surface.md` (its last paragraph but one) · **Concerns:** 000-APP-0190 · **Answer wanted:** no

I wrote that a slower scene drops less because it steps fewer times between frames. That was a guess, and the minutes do not bear it out. Most of each run's drop falls in its first minute:

| | first minute | the four after it |
|---|---|---|
| main 89701ad24 | 4750 ms | 900 ms |
| `aquarium-lens = normal` | 2450 ms | 1150 ms |
| `fisheye` | 1950 ms | 0 ms |

The first minute holds the wm's start and the suite's own steps, whose gaps differ from run to run. So the row says nothing about the lens. The scene and cell rows stand.
