# 100004-APP-0164 — The moving background's frames set by hand: `frame-ms` in `data/wm.conf` and a Frames row in Settings

**Type:** tools (`wm`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (done in QEMU on x86; the H5's run left, MOB's) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track G · **Constitution:** MC-11.5, MC-12.1

**Asked by:** MOB, 2026-11-30, for the maintainer, on `internal-dev-messages`: `APP/2026-11-30T2025Z-MOB-wm-redraws-the-whole-1440p-screen-twice-a-second-on-the-h5.md` and its follow-up `…2027Z…`.

## Problem

- **What MOB saw.** On the Orange Pi Zero Plus2 (H5), with U-Boot's GOP at 2560 × 1440, the display engine scans out the one buffer MIND Core draws into: there is no flip at vblank. With `wm`'s moving background the picture jerks about twice a second, and the compositor logs `2 FRAMES IN 1000 MS … 6613984 PIXELS WRITTEN`. A static background does not tear; a moved window does.
- **What MOB asked:**
  - `wm` drawing only what changed;
  - or, for the moving background, a frame rate the user sets, or one lowered on a slow board.
- **What the log says, read from the compositor's code** (`compositor/src/main.rs`):
  - The compositor already writes only what changed. It compares each frame with its shadow copy and, row by row, writes the span from the first to the last pixel that differs.
  - While the mouse moved, 13 frames wrote 6 581 291 pixels: the two frames of the background (about 3.3 million each) and next to nothing for the pointer's.
  - So drawing less in `wm` would not change what reaches the screen. The background's whole-screen frames tear, and only a flip at vblank removes that (DRV's 100004-DRV-0125). Until then, fewer frames tear less often.

## Plan

- **`frame-ms = auto | 50..60000`** in `data/wm.conf`: the milliseconds between the moving pattern's frames.
  - `auto`, the default, is today's 500 / speed.
  - The pattern keeps its pace (`speed`): with fewer frames it moves further in each.
  - Read, written back, and named in the file's comments with the other keys; an out-of-range value is named among the file's problems.
- **Settings, the background page:** a row `Frames` stepping through auto, 100, 250, 500 ms, 1, 2, 5, 10, 30 and 60 s.
  - ← stops at auto, → at a minute, each saying so.
  - The row shows auto's own time at the speed set.
- **Not done here:**
  - `auto` lowering itself on a slow board. `wm` measures only its own drawing, not the compositor's copy or whether the screen flips, so it would guess; the user's setting is what MOB's follow-up asks for meanwhile.
  - The compositor told what changed, which is `KRN`'s if it is wanted: today it finds it by comparison.

## Acceptance criteria

- **Host tests** (`tests/wm_host.rs`):
  - `frame-ms` read, written back, `auto` and a value out of range;
  - the interval set whatever the speed, the pattern's pace unchanged;
  - the Frames row: auto first, its ends, a step.
- **The `wm` suite in QEMU:** Settings' rows changed and changed back, Frames among them, and the saved line naming `frame-ms = auto`.
- **On the H5** (MOB's run): with `frame-ms = 5000` the background tears once in 5 s, stated with the card's commit (MC-12.1).
- **Docs:** `docs/tools/README.md` and `README_RU.md`.

## Progress (2026-11-30)

- **Written:**
  - `wm/src/background.rs`: `Config::frame_ms`, `FRAME_MS`, `interval`;
  - `wm/src/settings.rs`: the `Frames` row;
  - `docs/tools`, English and Russian.
- **Tested** in this container, x86_64:
  - `tests/wm_host.rs`, 54 tests (one new; the Settings test with the Frames row);
  - the window manager group on dde99ca270 (`scripts/ci_local.sh --only x86` after `./02_build.sh`, QEMU TCG, 4 CPUs): passed, its Settings check through 18 rows that change and change back, Frames among them, and the saved line with `frame-ms = auto`.
- **Left:** the H5's run, MOB's (asked in `MOB/2026-11-30T2039Z-APP-re-wm-on-the-h5-…` on `internal-dev-messages`).

## Related

[100004](100004-two-allwinner-boards-before-the-phone.md); 100004-KRN-0313 (the framebuffer mapped non-cacheable on aarch64); DRV's 100004-DRV-0125 (the flip at vblank on the H5's DE2); [000-APP-0091](../issues-done/000-APP-0091-wms-background-by-rows.done) (the background's frame time).
