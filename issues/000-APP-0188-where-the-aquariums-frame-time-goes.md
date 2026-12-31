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
4. **wm's own share** (added once the board's split came in: the scene and the expansion each take a large part of a frame, and the compositor's hold another):
   - **the scene** draws nothing it would throw away. An anemone's arm, a fish's body and the grid refuse a cell already as near, or off the grid. Such a cell is now refused before its colour is worked out, so every frame stays the same;
   - **the expansion** draws a cell of the 8 × 16 font a row of eight pixels at a time (`wm/src/cellpaint.rs`), the same pixels `mind::gfx`'s `glyph16` writes one by one;
   - **the compositor's hold** is the kernel track's: requested in `requests-KRN.md`, "The front task held while the compositor compares its whole screen".

## Acceptance criteria

- wm logs the phases of each minute and of each `wm reef` span in the format of `tests/wm_host.rs`'s `a_frames_phases_and_the_cells_kept`; the seven shares make up the time between two frames to within rounding.
- The expansion keeps unchanged reef cells and draws everything again in the cases above; the wm suite's pictures of the aquarium (seed 7, the water and sand off, the palettes, fish-eye, Showcase) pass as before.
- The wm suite runs `wm reef 12` of Showcase at 20 frames a second and finds both phase lines, the shares adding up, and cells drawn or kept.
- MOB's measurement on the A733 with the same settings as trial 9, its phases and the compositor's line recorded here, with the board, clocks and software named. Numbers from QEMU are not numbers of the board (MC-12.1).
- Step 4: every frame of the scene the same as before the change, over the same seed and motions (a comparison on the host); the expansion's cells the same pixels as `glyph16`'s (`tests/wm_host.rs`); MOB's measurement repeated with it on the A733.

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
- **The reef suite's pacing** is now judged by the phases (63580146). Its old rule failed at 6d4093b1 on a loaded host: frames drawn in under half their interval had to come at eight in ten of the rate asked, and they came at 10.2 of 20. Each minute must now bring its frames within a quarter of their interval, unless a frame's own work plus the wait beyond what wm asked leave no room. This still catches a next frame timed from a late start. At 6d4093b1: the wm suite on x86-64 passed (20), `wm reef 12` one frame every 49.7 ms with the rest at 0.5 ms; the tools suite on aarch64 passed (17). At 63580146: the reef suite passed, at 3 minutes of Showcase at 20 frames a second on x86-64. That host was loaded: waiting 70 to 72 ms a frame where wm asked for 23 to 27, the compositor's longest hold 124 to 140 ms.

**2026-12-13: the board's split (step 3), from MOB** (`APP/2026-12-13T0859Z-MOB-ryzen-start-and-a733-phases.md` on `internal-dev-messages`; the full series goes to 205-MOB-0023). The board:
- Orange Pi 4 Pro (A733), trial 10, image b32c8bd6d4b2 with 820d54dda;
- trial 9's `data/wm.conf`: one 3440 × 1440 screen, 430 × 90 cells at 100%, Showcase, seed 2026, bright, 100 beams, 20 frames a second asked, the intelligence off.

Over 601 s after the first span, 7068 frames came, 11.76 a second. The frame-weighted means a frame, in ms:

| Simulation | Scene | Expansion | Composition | Information | Waiting (asked) | Rest | Cells drawn / kept |
|---|---|---|---|---|---|---|---|
| 0.69 | 27.59 | 20.87 | 0.0 | 0.0 | 34.68 (2.22) | 0.97 | about 23 500 / 14 300 |

The minutes ranged from 77.8 to 93.3 ms between frames. Over nine minutes the compositor counted, for wm's PID:
- 6345 copies, all whole with the task held, none forced;
- 97 112 busy answers;
- its longest copy 55 ms and its longest hold 40 ms.

Read together:
- **wm's own work** (simulation, scene and expansion) is about 49 ms a frame, the whole of a 20th of a second;
- **the wait** is 32 ms a frame more than wm asked for. That is about the compositor's hold: on one screen wm lends no desk, so the compositor compares all 4.95 million pixels with its shadow while wm is held (000-KRN-0186), whatever changed;
- **the simulation** is not the limit;
- **the cells kept** are about 37% of the 38 700.

The hold is asked of the kernel track (`requests-KRN.md`, 2026-12-13). The scene and the expansion are wm's: step 4.

**2026-12-13: step 4 in wm.**
- **The scene.** `Anemone::draw` takes only the grid's cells inside each arm's disc, and refuses a cell already as near before working out its colour. It tests the disc by squared distance, with the square root only inside it. `Fish::draw` projects a point of the body and asks the grid (`Grid::takes`) before its colour. Refusing a rock's cells early gained nothing measurable, so that is not done.
- **Checked the same, frame by frame.** Every frame's grid (cells, depths, owners) was compared before and after the change: 430 × 90, 320 × 100 and 160 × 48 cells; Showcase, fish-eye, travel and aquarium; both palettes; 1600 frames each, 240 s of the scene. All were identical. This was a scratch comparison on the host, not committed.
- **The scene's cost on the host** (x86-64, a Linux container; not the board's, MC-12.1), Showcase at 430 × 90, seed 2026, 200 s:

  | | Average a frame | Worst 10 s window |
  |---|---|---|
  | Before | 6.0 ms, the anemones 35% of it | 9.8 ms, while the camera is at the anemone |
  | Now | 3.7 ms | 6.1 ms |

  The anemones went from 2.0 to 0.5 ms and the fish from 1.2 to 0.8 ms. The beams with their pools (1.0 to 1.3 ms) and the rocks (0.6 ms) are now the largest parts.
- **A rock's ray start.** The camera's place in a rock's own units is now worked out once a rock, not once a cell (`Cast` in `reef.rs`). Every frame was again identical. On the host the rocks went from 0.64 to 0.57 ms in Showcase and from 1.04 to 0.94 ms in travel, and the scene from 3.66 to 3.51 ms.
- **The expansion.** `wm/src/cellpaint.rs` builds each of a cell's 16 rows as eight pixels and writes them at once, for cells of 8 × 16 wholly on the screen. Any other cell is drawn by `glyph_cell` as before. A host test checks that every glyph of the font gives the same pixels as `glyph16`'s pixel-by-pixel writes, at three places, with nothing written beside the cell, and that a cell over the edge is left alone.
  - On the host, 23 000 cells at 3440 × 1440 take 2.0 ms where they took 2.5. The host writes as fast as its memory takes the pixels. On the A733 the expansion took 21 ms for as many cells, so the writes themselves, one pixel and one test at a time, are the likelier cost there.
  - Drawing a cell row a pixel row at a time across its cells was slower on the host (2.5 ms) and is not used.
  - What it gives on the board is MOB's to measure.
- **Tested** in QEMU (TCG) on i9, 4 vCPUs, at dda179f47: the wm suite on x86-64 (20 passed); the reef suite, 3 minutes of Showcase at 20 frames a second, on x86-64 at 1920 × 1080 and on aarch64 at 800 × 600 (passed); the tools suite on aarch64 (17 passed; sshc and the clipboard skipped for want of the host's sshd and the stub). In the wm suite's `wm reef 12` the scene took 14.9 ms a frame and the expansion 4.3 ms, against 16.8 and 5.0 ms at b7c36c157 before step 4. These are QEMU's numbers on a shared host, not the board's (MC-12.1).

## Related

- [knowledge/14](../knowledge/14-wm-frame-and-input-timing.md): what this task learned, in the knowledge base.
- [000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [000-APP-0180](../issues-done/000-APP-0180-the-aquariums-workload-controls.done) (`wm reef`), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
