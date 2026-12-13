# 000-APP-0188 — Where the aquarium's frame time goes, and the reef's cells that did not change

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-13) · **Blocked by:** — (the board's numbers come from MOB's measurement on the Orange Pi 4 Pro) · **Asked by:** MOB (`requests-APP.md`, "A733 Showcase frame time", 2026-12-13, for [000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md)) · **Roadmap:** track G · **Constitution:** MC-5.5, MC-12.1, MC-12.2, MC-12.3

## Problem

On the Orange Pi 4 Pro (A733) at 3440 × 1440, wm's aquarium in Showcase asked for 20 frames a second drew 10.87 a second over eight minutes, with 52–60 ms a frame on average and the simulation dropping no time ([205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), "Aquarium performance on trial 9"). wm's frame line times a frame from the start of its loop's background work to its end: it does not say which part of that time is the simulation, the scene, the scene's expansion into pixels or the composition, nor what happens between two frames (the wait, the compositor's copy, the rest of the loop). 52–60 ms a frame account for at most 17–19 frames a second; the other 35 ms or so between frames are not named. No cause is established.

Reading the code gives two candidates, neither measured on the board:
- **The expansion.** wm draws every cell that shows the background again at each frame, whether or not it changed: at 3440 × 1440 that is 430 × 90 = 38 700 glyph cells, about 5 million pixels (20 MB) written a frame, one pixel at a time (`mind::gfx::Screen::glyph_cell`).
- **The compositor's copy.** The compositor copies the screen of the task in front while that task waits, and holds it meanwhile (000-KRN-0186): it compares every pixel with its shadow and writes the changed rows to the framebuffer. wm's time held there falls between frames, which the frame line does not time.

## Plan

1. **The phases** (`wm/src/phases.rs`, pure; `wm/src/main.rs`). wm times, with the monotonic clock, each phase of its loop: the simulation (`advance`), the scene (`render`), the expansion (`paint`), the composition (the windows' cells, pixel windows, the pointer and a lent desk shown, the expansion taken out), the information read once a second, the wait (with the time asked), and the rest of the loop as what is left. It logs a frame's share of each over a span, with the cells the expansion drew and those it kept:
   - `[WM] BACKGROUND PHASES: …` with each minute's `[WM] BACKGROUND FRAME` line;
   - in `wm reef`, `[WM] REEF PHASES: …` after each 10-second line and `[WM] REEF RUN PHASES: …` after the sum, so that one short run with the board's settings gives the split.
2. **The cells that did not change.** The expansion keeps a reef's cell whose glyph and colours are the ones it drew there last time. A cell is drawn again when it changed, when it showed something else since (a window, the menu, the pointer, the screen drawn from nothing), under the information, and every cell once a second, so that what another program drew over the reef lasts a second at most. The picture is the same: what is kept is what would be drawn.
3. **The board.** MOB runs the same settings on the same board with the phases (for example `wm reef 120` with trial 9's `data/wm.conf`) and the compositor's minute line (`dmesg -s compositor`: its longest copy and hold). What the split shows decides the next step: a request to KRN if the compositor's copy or `mind::gfx`'s pixel writes dominate, a change in wm if the scene or the simulation does.

## Acceptance criteria

- wm logs the phases of each minute and of each `wm reef` span in the format of `tests/wm_host.rs`'s `a_frames_phases_and_the_cells_kept`; the seven shares make up the time between two frames to within rounding.
- The expansion keeps unchanged reef cells and draws everything again in the cases above; the wm suite's pictures of the aquarium (seed 7, the water and sand off, the palettes, fish-eye, Showcase) pass as before.
- The wm suite runs `wm reef 12` of Showcase at 20 frames a second and finds both phase lines, the shares adding up, and cells drawn or kept.
- MOB's measurement on the A733 with the same settings as trial 9, its phases and the compositor's line recorded here, with the board, clocks and software named. Numbers from QEMU are not numbers of the board (MC-12.1).

## Progress

**2026-12-13: steps 1 and 2 in wm, step 3 waits for MOB's run on the board.**
- **The phases.** `wm/src/phases.rs` (`Phases`, `Spans`, `Drawn`), timed in `wm/src/main.rs`. Every span starts at the end of the first frame. A reef run reads no programs for the menu: each takes the loader about 30 ms, and in QEMU the reading lasted 10 s and showed as "the rest" in a 12-second run.
- **The cells kept.** `paint` draws again only what the rules above ask for.
- **Tests.**
  - Host test: `a_frames_phases_and_the_cells_kept` in `tests/wm_host.rs`.
  - wm suite: `wm reef 12` of Showcase.
  - Reef suite: `--reef-fps`. It prints each minute's phases, each run's, and the compositor's minute lines, and now reads its last minute, which it had left uncollected.
- **QEMU with TCG on i9 (Ubuntu on WSL, 4 vCPUs), 1920 × 1080, 240 × 67 cells, Showcase at 20 frames a second.** These are numbers of QEMU on that host, not of the A733 (MC-12.1). They also vary with the host's load: an earlier run on the same commit, while the host was busy, gave 95 ms between frames, 73 ms of it waiting.

  | Minute | Between frames | Simulation | Scene | Expansion | Composition | Information | Waiting (asked) | Rest | Cells drawn / kept |
  |---|---|---|---|---|---|---|---|---|---|
  | 2 | 49.4 ms | 0.6 | 10.7 | 7.8 | 0.0 | 0.0 | 29.3 (28) | 0.5 | 8863 / 6736 |
  | 3 | 49.8 ms | 0.6 | 14.4 | 7.7 | 0.0 | 0.0 | 26.2 (24) | 0.5 | 8803 / 6796 |
  | 4 | 49.3 ms | 0.6 | 10.8 | 8.1 | 0.0 | 0.1 | 28.9 (27) | 0.6 | 9282 / 6317 |

  20.2 frames a second of the 20 asked. The compositor copied 1213 frames a minute and held wm for each one, its longest copy 28–33 ms and its longest hold 25–29 ms. About 43% of the reef's cells were kept each frame.
- **Tested** at 820d54dd and 8ff7a0ba on i9: the wm suite on x86-64 (20 passed), the tools suite on aarch64 (17 passed), and the reef suite at 6605cea5 (passed). The phases' format and the kept cells are checked; what limits the A733 is not known yet.

## Related

- [000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [000-APP-0180](../issues-done/000-APP-0180-the-aquariums-workload-controls.done) (`wm reef`), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
