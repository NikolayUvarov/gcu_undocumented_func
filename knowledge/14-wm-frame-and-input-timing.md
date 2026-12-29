# 14 — Where `wm`'s time goes: a background frame's phases and an input's time to the screen, in QEMU and on the A733

**Revision:** 2026-12-16, branch `claude/wizardly-franklin-kec1a9`. **Track:** `APP`. **Why:** the operator saw the aquarium run slowly and the pointer lag on the Orange Pi 4 Pro (A733) at 3440 × 1440. Tasks [000-APP-0188](../issues/000-APP-0188-where-the-aquariums-frame-time-goes.md) and [205-APP-0193](../issues/205-APP-0193-the-pointer-ahead-of-the-background.md) measured where `wm`'s time goes. This file keeps what they learned, what did not help, and what is still unknown. The tasks hold the full tables.

**Scope.** Every figure below names its configuration. QEMU's figures come from TCG, which emulates the CPU, so the cost of drawing is far from a board's. They compare builds on one host; they do not predict the board (MC-12.1). The A733's figures are MOB's, from one trial.

## 1. How the time is measured

- **A frame's phases** (`wm/src/phases.rs`, 0188). Each background frame is split into simulation, scene, expansion (cells to pixels), composition, information, waiting (with the time `wm` asked for) and the rest. Each minute `wm` logs the means and the cells drawn and kept. Every span starts at the end of the first frame.
- **An input's time to the screen** (`wm/src/latency.rs`, 0193). For each pass of the loop that read input:
  - **waiting at most:** the time `wm` was awake since it last found no input;
  - **to its frame:** from the read to the start of the composition;
  - **its frame:** from there until the pixels are on `wm`'s screen or handed to the compositor;
  - **in all:** the three together.

  Each minute `[WM] INPUT TO PRESENT` gives p50, p95 and the worst of each, from at most 1024 samples a stage, thinned evenly; the worst and the counts are exact. No key and no content is kept.
- **What the trace cannot see.** An input event carries no time of its own, so "waiting at most" is a bound, not the input's own wait. An input ends `wm`'s sleep at once (`SYSCALL_WAIT`), so the sleep is left out. A wake that comes late therefore hides the same lateness of the input that caused it. Since 6c8226a3a `wm` counts its sleeps that ended more than 10 ms late, to show how often that happened.
- **The suite.** `tests/qemu_smoke.py --suites latency` (0193): the loader is asked for a mode (3440x1440 by default) through QEMU's VGA, then a mouse move of 8 pixels every 20 ms for 62 s in each case: a static desktop, Showcase at 20 frames a second (`wm reef`), and a moving preview (`camera` on its synthetic source, 320 × 240 at 10 frames a second). After each case it gives `wm`'s CPU time, where the tasks run (`ps`) and the kernel's late timed waits (`dmesg -s kernel`, [000-KRN-0276](../issues/000-KRN-0276-late-ends-of-timed-waits-counted.md)).

## 2. A background frame on the A733

MOB's trial 10 (`APP/2026-12-13T0859Z-MOB-ryzen-start-and-a733-phases.md` on `internal-dev-messages`; the series is in 205-MOB-0023):
- Orange Pi 4 Pro, image b32c8bd6d4b2 with 820d54dda;
- one 3440 × 1440 screen, 430 × 90 cells at 100 %, Showcase, seed 2026, the bright palette, 100 beams, 20 frames a second asked, the intelligence off.

Over 601 s, 7068 frames came: 11.76 a second of the 20 asked. A frame's means, in ms:

| Simulation | Scene | Expansion | Composition | Information | Waiting (asked) | Rest | Cells drawn / kept |
|---|---|---|---|---|---|---|---|
| 0.69 | 27.59 | 20.87 | 0.0 | 0.0 | 34.68 (2.22) | 0.97 | about 23 500 / 14 300 |

Read together:
- `wm`'s own work (simulation, scene, expansion) is about 49 ms a frame, the whole of a 20th of a second. The simulation is not the limit.
- The wait is 32 ms a frame more than `wm` asked for. That is about the compositor's hold: with one screen `wm` lends no desk, so the compositor compares all 4.95 million pixels with its shadow while `wm` is held (000-KRN-0186), whatever changed. Over nine minutes the compositor counted 6345 whole copies for `wm`, 97 112 busy answers, a longest copy of 55 ms and a longest hold of 40 ms. The hold was asked of KRN (`requests-KRN.md`, 2026-12-13).

## 3. What made the frame cheaper, and what did not

Measured on the host (x86-64, a Linux container), Showcase at 430 × 90, seed 2026, 200 s of the scene; not the board's figures:

| Change (0188 step 4) | Before | After |
|---|---|---|
| The anemones take only the cells in each arm's disc, test it by squared distance, and refuse a cell already as near before its colour | anemones 2.0 ms a frame | 0.5 ms |
| A fish asks the grid (`Grid::takes`) before working out a point's colour | fish 1.2 ms | 0.8 ms |
| A rock's ray start in its own units worked out once a rock, not once a cell (`Cast`) | rocks 0.64 ms (Showcase), 1.04 ms (travel) | 0.57, 0.94 ms |
| The scene in all | 6.0 ms average, 9.8 ms in the worst 10 s | 3.7 ms average (3.5 with `Cast`), 6.1 ms in the worst 10 s (before `Cast`) |
| A cell of 8 × 16 wholly on the screen expanded as eight pixels a row, written at once (`wm/src/cellpaint.rs`) | 23 000 cells at 3440 × 1440: 2.5 ms | 2.0 ms |

- **Checked the same.** Every frame's grid (cells, depths, owners) was compared before and after: 430 × 90, 320 × 100 and 160 × 48 cells; Showcase, fish-eye, travel and aquarium; both palettes; 1600 frames each. All were identical. This was a scratch comparison on the host, not committed. A host test checks that `cellpaint` gives every glyph's pixels exactly as `glyph16` does.
- **No gain (negative results).** Refusing a rock's cells early gained nothing measurable, so it is not done. Drawing a row of cells one pixel row at a time across the cells was slower on the host (2.5 ms) and is not used.
- **On the board.** The expansion took 21 ms on the A733 for about as many cells as take 2 ms on the host. The host writes as fast as its memory takes the pixels; on the A733 the guess is the writes themselves, one pixel and one test at a time. That is a guess until MOB measures the change there.
- **In QEMU** (TCG on i9, 4 vCPUs, the wm suite's `wm reef 12`): the scene 14.9 ms and the expansion 4.3 ms a frame at dda179f47, against 16.8 and 5.0 ms at b7c36c157 before.

## 4. An input waits for a band, not a frame

**The cause.** `wm` reads input, draws the background and paints the pointer in one loop. A move that arrived while a background frame was drawn waited for that frame to end.

**The fix** (0193 step 4, 55054b974; `wm/src/bands.rs`):
- the background's pixels are drawn in bands of rows: 16 bands at most, two rows at least;
- between bands `wm` reads the input that came and draws a move at once;
- whatever else was read is kept in order for the next pass.

QEMU (TCG, x86-64, 4 vCPUs, this track's container), 3440 × 1440, a move of 8 pixels every 20 ms for 62 s (3100 moves). "Before" is 55054b974 reverted in a scratch tree. Times in ms as p50/p95/worst:

| Case | Build | To its frame | In all | Passes | `wm`'s CPU |
|---|---|---|---|---|---|
| Static desktop | before | 0.2/1.1/65.4 | 0.8/2.3/66.9 | 1932 | 4 % |
| | after (6c8226a3a) | 0.1/0.5/3.2 | 0.7/1.7/62.1 | 1845 | 3 % |
| Showcase at 20 frames a second | before | 36.9/112.2/235.8 | 152.3/424.5/805.0 | 550 | 50 % |
| | after (6c8226a3a) | 0.0/0.0/34.2 | 5.8/91.5/1091.8 | 1398 | 53 % |

- Under Showcase the median input went from 152 to 6 ms and the 95th percentile from 425 to 92 ms. `wm` passes its loop about three times as often and takes a few points more of a CPU. An earlier pair of runs at 0770ef2d9 gave the same picture (218 to 4 ms, 422 to 88 ms).
- The worst stays near a second in both builds, almost all of it before `wm` reads the move (see section 5).

## 5. QEMU's late wakes, and two modes of the moving preview

- **Late wakes are the kernel's.** `wm`'s late sleeps matched the kernel's counter of late timed waits to the millisecond (565, 351 and 947 ms at most in the three cases). The kernel put most of them "on an idle CPU after a wake IPI", the IPI coming up to 0.7 s after the time was up; the 947 ms one was found by the boot CPU's tick. The compositor, `video_gw` and `wm` all ran on CPU 0. The figures went to KRN for 000-KRN-0276. In QEMU, therefore, a worst case says little about `wm`; the 95th percentile of "to its frame" is what the fix changed (112 ms before, 0.0 after).
- **Two modes of the moving preview** in QEMU, with either build. In the fast mode `wm` passes its loop about 2000 times a minute; in the slow mode about 190 to 280, nearly every wake 0.3 to 0.7 s late. The slow mode came in 3 runs of 4 before the fix and 6 of 7 after. Its cause is not known.
- **The slow mode after the fix.** Its worst values are no worse than before, but its 95th percentile in all is worse: 321 to 411 ms against 49 to 61 ms. Temporary marks in `wm`'s loop (never committed) timed the blocks of 100 ms or more in long passes:
  - before: mostly in the sleep, and in the reads of input and of the programs' catalogue;
  - after: those, plus 18 blocks in `follow()` and 13 around the reads of the battery and MIND Hub's requests.

  `follow()` reads shared memory and calls nothing that waits for long, so a block of 300 to 570 ms there means `wm` was not run for that long. Why this happens after the fix and not before is not known. One untested guess: the move drawn at once wakes the compositor on `wm`'s own CPU 0.
- **`wm`'s own slow part.** While the programs' catalogue loads, its reads (two files a pass) take 0.15 to 0.8 s a pass in the slow mode, and the whole catalogue 14 to 28 s. They run only in passes without input, but the next input still waits behind such a pass. Since 2026-12-25 the loader's list has the request words (000-KRN-0433), and `wm` knows its 85 programs 55 to 145 ms after its start (QEMU, TCG, x86-64; 3.5 to 7.7 s before).

## 6. Not known yet

- The A733's input-to-present figures and the effect there of the band fix and the cell expansion: MOB's, in a hardware window agreed with the operator.
- Why `wm` is not run in `follow()` after the fix in QEMU's slow mode, and what the slow mode is.
- Whether an input event should carry its own time: that is an ABI change, for KRN to decide if the board's trace shows the time before `wm` reads matters.
